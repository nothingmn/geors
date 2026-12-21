//! Shared state: the geocoder, the clock, the query gate and the metrics.
//!
//! The geocoder lives in an [`ArcSwapOption`] because the data directory may
//! be empty when the container starts — `geors import` can still be running.
//! A request that arrives before the index is loaded gets a 503, and the
//! watcher keeps trying, so the sidecar can start before the data exists
//! instead of crash-looping. Once loaded, the same watcher polls
//! `<data>/GENERATION` and swaps in a new import without a restart
//! (`Geocoder::reload_if_changed`), which is the hot reload the engine gives
//! the geors server itself.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use arc_swap::ArcSwapOption;
use chrono::{DateTime, Utc};
use geors::{Geocoder, GeocoderConfig};
use tokio::sync::Semaphore;
use tracing::{error, info, warn};

use crate::config::Config;
use crate::error::ApiError;
use crate::metrics::Metrics;

/// The wall clock, behind a trait so tests can pin it: `open_now` depends on
/// the time of day, and a test that depends on when it runs is not a test.
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// A clock that never moves.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock(pub DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

pub struct AppState {
    pub config: Config,
    pub clock: Arc<dyn Clock>,
    pub metrics: Metrics,
    geocoder: ArcSwapOption<Geocoder>,
    /// One permit per engine call in flight; `/v1/batch` and the corridor
    /// sampler are the callers that can queue.
    queries: Arc<Semaphore>,
    /// The last watcher failure, so a persistent one is logged once.
    last_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(config: Config) -> Arc<Self> {
        Self::with_clock(config, Arc::new(SystemClock))
    }

    pub fn with_clock(config: Config, clock: Arc<dyn Clock>) -> Arc<Self> {
        let permits = config.batch_concurrency.max(1);
        Arc::new(Self {
            config,
            clock,
            metrics: Metrics::default(),
            geocoder: ArcSwapOption::empty(),
            queries: Arc::new(Semaphore::new(permits)),
            last_error: Mutex::new(None),
        })
    }

    /// Hand the state a geocoder that is already open (tests, and the first
    /// successful open).
    pub fn install(&self, geocoder: Geocoder) {
        self.geocoder.store(Some(Arc::new(geocoder)));
    }

    /// The geocoder, or 503 when the index is not loaded yet.
    pub fn geocoder(&self) -> Result<Arc<Geocoder>, ApiError> {
        self.geocoder.load_full().ok_or_else(|| {
            ApiError::busy(format!(
                "no data loaded: '{}' has no partitions yet (run `geors import ... --data {}`)",
                self.config.data_dir.display(),
                self.config.data_dir.display()
            ))
        })
    }

    pub fn is_ready(&self) -> bool {
        self.geocoder.load().is_some()
    }

    pub fn data_dir(&self) -> &PathBuf {
        &self.config.data_dir
    }

    /// What is loaded, for `/status` and `/metrics`.
    pub fn status(&self) -> Option<geors::Status> {
        self.geocoder.load_full().map(|g| g.status())
    }

    /// Run one blocking engine call off the async workers, holding a query
    /// permit for its duration.
    pub async fn query<T, F>(&self, work: F) -> Result<T, ApiError>
    where
        F: FnOnce(&Geocoder) -> Result<T, ApiError> + Send + 'static,
        T: Send + 'static,
    {
        let geocoder = self.geocoder()?;
        let permit = self
            .queries
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| ApiError::busy("the query queue is closed"))?;
        tokio::task::spawn_blocking(move || {
            let out = work(&geocoder);
            drop(permit);
            out
        })
        .await
        .map_err(|e| ApiError::upstream(format!("query worker failed: {e}")))?
    }

    /// Open the data directory if it is not open, or reload it if
    /// `GENERATION` changed. Blocking; the watcher runs it on the blocking
    /// pool.
    pub fn refresh(&self) -> Result<bool, String> {
        if let Some(geocoder) = self.geocoder.load_full() {
            return match geocoder.reload_if_changed() {
                Ok(changed) if changed => {
                    let status = geocoder.status();
                    info!(
                        generation = status.generation.as_deref().unwrap_or("-"),
                        partitions = status.partitions.len(),
                        "reloaded the index"
                    );
                    Ok(true)
                }
                Ok(_) => Ok(false),
                Err(e) => Err(format!(
                    "reload failed, still serving the previous data: {e}"
                )),
            };
        }
        match Geocoder::open(&self.config.data_dir, GeocoderConfig::default()) {
            Ok(geocoder) => {
                let status = geocoder.status();
                info!(
                    data = %self.config.data_dir.display(),
                    generation = status.generation.as_deref().unwrap_or("-"),
                    partitions = status.partitions.len(),
                    "opened the index"
                );
                self.geocoder.store(Some(Arc::new(geocoder)));
                self.note_ok();
                Ok(true)
            }
            Err(e) => Err(format!(
                "cannot open '{}': {e}",
                self.config.data_dir.display()
            )),
        }
    }

    fn note_ok(&self) {
        if self
            .last_error
            .lock()
            .map(|mut e| e.take())
            .unwrap_or(None)
            .is_some()
        {
            info!("data directory is available");
        }
    }

    /// Log a watcher failure once per distinct message.
    fn note_error(&self, message: &str) {
        let mut last = match self.last_error.lock() {
            Ok(last) => last,
            Err(poisoned) => poisoned.into_inner(),
        };
        if last.as_deref() != Some(message) {
            warn!(error = message, "index not available; waiting for data");
            *last = Some(message.to_string());
        }
    }
}

/// Poll `GENERATION` (or the absence of data) and reload when it changes.
pub fn spawn_watcher(state: Arc<AppState>, every: Duration) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let state = state.clone();
            match tokio::task::spawn_blocking(move || {
                let result = state.refresh();
                if let Err(message) = &result {
                    state.note_error(message);
                }
                result
            })
            .await
            {
                Ok(_) => {}
                Err(e) => error!(error = %e, "the reload task panicked"),
            }
        }
    })
}
