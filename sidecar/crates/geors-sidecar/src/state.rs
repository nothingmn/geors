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
use crate::nar::AddressIndex;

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
    /// The Statistics Canada address register, when an index file is present.
    /// Swapped by the same watcher, on its own stamp, because it changes on a
    /// different schedule from the geors data.
    address: ArcSwapOption<AddressIndex>,
    /// `(len, mtime nanos)` of the register index file as last opened, so an
    /// unchanged file is not re-read every tick.
    address_stamp: Mutex<Option<(u64, u128)>>,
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
            address: ArcSwapOption::empty(),
            address_stamp: Mutex::new(None),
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
        // The register is independent of the geors generation, and its own
        // loading is never a failure of this call.
        self.refresh_address();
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

    /// Open, reload or drop the address-register index. Blocking; called from
    /// `refresh` on the watcher's blocking pool.
    ///
    /// The file is stat-ed every tick and re-read only when its length or
    /// modification time changed, so a register that is being copied into place
    /// is picked up when it stops moving. A missing file unloads what was
    /// loaded — the reverse route then answers without an `address_point`
    /// rather than with a stale one — and a file that cannot be read keeps the
    /// previous index and says so once, because the stamp has moved and the
    /// tick will not retry until the file changes again.
    fn refresh_address(&self) {
        let path = &self.config.address_points;
        let stamp = match std::fs::metadata(path) {
            Ok(meta) => {
                let len = meta.len();
                let nanos = meta
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|since| since.as_nanos())
                    .unwrap_or(0);
                (len, nanos)
            }
            Err(_) => {
                let mut last = match self.address_stamp.lock() {
                    Ok(last) => last,
                    Err(poisoned) => poisoned.into_inner(),
                };
                if last.take().is_none() && self.address.load().is_none() {
                    return;
                }
                if self.address.swap(None).is_some() {
                    info!(
                        address_points = %path.display(),
                        "the address register is gone; reverse answers without it"
                    );
                }
                return;
            }
        };

        {
            let mut last = match self.address_stamp.lock() {
                Ok(last) => last,
                Err(poisoned) => poisoned.into_inner(),
            };
            if last.as_ref() == Some(&stamp) {
                return;
            }
            *last = Some(stamp);
        }

        match AddressIndex::open(path) {
            Ok(index) => {
                info!(
                    address_points = %path.display(),
                    count = index.len(),
                    source = index.source(),
                    edition = index.edition(),
                    "loaded the address register"
                );
                self.address.store(Some(Arc::new(index)));
            }
            Err(e) => warn!(
                address_points = %path.display(),
                error = %e,
                "cannot read the address register; reverse answers without it"
            ),
        }
    }

    /// The address register, when one is loaded.
    pub fn address_index(&self) -> Option<Arc<AddressIndex>> {
        self.address.load_full()
    }

    /// Hand the state a register index that is already built (tests, and the
    /// watcher's first successful open).
    pub fn install_address(&self, index: AddressIndex) {
        self.address.store(Some(Arc::new(index)));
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
