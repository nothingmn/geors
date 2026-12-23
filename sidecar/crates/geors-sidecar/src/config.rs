//! Startup configuration from the environment. Every value has a default, so
//! the image runs with nothing set but `GEORS_DATA`.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use crate::category::CategoryMap;

/// `/v1` limits, fixed by the contract unless noted.
pub const MAX_LIMIT: usize = 100;
pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_NEARBY_RADIUS_M: f64 = 5_000.0;
pub const DEFAULT_NEARBY_RADIUS_M: f64 = 1_000.0;
pub const MAX_BATCH: usize = 50;
pub const MAX_CORRIDOR_POINTS: usize = 100;
pub const MAX_CORRIDOR_WIDTH_M: f64 = 2_000.0;
pub const DEFAULT_CORRIDOR_WIDTH_M: f64 = 200.0;
pub const DEFAULT_CORRIDOR_LIMIT: usize = 50;

#[derive(Debug, Clone)]
pub struct Config {
    /// The geors data directory, opened read-only.
    pub data_dir: PathBuf,
    /// The Statistics Canada address-register index (`GEORS_ADDRESS_POINTS`).
    ///
    /// Not under `data_dir`: the geors data directory belongs to the imports
    /// and is replaced wholesale by a new generation, while the register index
    /// is built once per register edition and swapped on its own. Absent, the
    /// sidecar answers `/v1/reverse` without an `address_point`; it is never a
    /// startup failure.
    pub address_points: PathBuf,
    /// `host:port`.
    pub bind: String,
    /// How often `<data>/GENERATION` is checked for a new import.
    pub watch_secs: u64,
    /// `tracing` filter (`info`, `geors=debug`, ...).
    pub log: String,
    pub categories: Arc<CategoryMap>,
    /// How many candidates one page is drawn from. geors has no `offset`, so
    /// a page is "the window, minus what the cursor has already seen".
    pub page_window: usize,
    /// The first candidate depth an `open_now=true` `/v1/nearest` read asks
    /// for. Above it the read deepens; below it a closed head is never seen
    /// past.
    pub open_now_min_candidates: usize,
    /// The widest candidate depth an `open_now=true` `/v1/nearest` read may
    /// reach. Refused only when zero or below the minimum; the page window is
    /// applied at use, by `open_now_cap`.
    pub open_now_max_candidates: usize,
    /// How many places `/v1/reverse` returns beside the address.
    pub reverse_limit: usize,
    /// At most this many `/v1/batch` items per request.
    pub batch_max: usize,
    /// At most this many engine calls in flight at once.
    pub batch_concurrency: usize,
    /// How many points a corridor is sampled at.
    pub corridor_max_samples: usize,
    pub corridor_concurrency: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("/data"),
            address_points: PathBuf::from("/data/address_points/address_points.bin"),
            bind: "0.0.0.0:2323".into(),
            watch_secs: 5,
            log: "info".into(),
            categories: Arc::new(CategoryMap::embedded()),
            page_window: 500,
            open_now_min_candidates: 50,
            open_now_max_candidates: 500,
            reverse_limit: 10,
            batch_max: MAX_BATCH,
            batch_concurrency: 8,
            corridor_max_samples: 120,
            corridor_concurrency: 4,
        }
    }
}

fn var(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn number<T: FromStr>(key: &str) -> Result<Option<T>, String> {
    match var(key) {
        None => Ok(None),
        Some(text) => text
            .trim()
            .parse::<T>()
            .map(Some)
            .map_err(|_| format!("{key}='{text}' is not a number")),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let defaults = Self::default();
        let categories = match var("GEORS_CATEGORIES_FILE") {
            Some(path) => Arc::new(CategoryMap::load(&PathBuf::from(path))?),
            None => defaults.categories.clone(),
        };
        let config = Self {
            data_dir: var("GEORS_DATA")
                .map(PathBuf::from)
                .unwrap_or(defaults.data_dir),
            address_points: var("GEORS_ADDRESS_POINTS")
                .map(PathBuf::from)
                .unwrap_or(defaults.address_points),
            bind: var("GEORS_BIND").unwrap_or(defaults.bind),
            watch_secs: number("GEORS_WATCH_SECS")?.unwrap_or(defaults.watch_secs),
            log: var("GEORS_LOG")
                .or_else(|| var("RUST_LOG"))
                .unwrap_or(defaults.log),
            categories,
            page_window: number("GEORS_PAGE_WINDOW")?.unwrap_or(defaults.page_window),
            open_now_min_candidates: number("GEORS_OPEN_NOW_MIN_CANDIDATES")?
                .unwrap_or(defaults.open_now_min_candidates),
            open_now_max_candidates: number("GEORS_OPEN_NOW_MAX_CANDIDATES")?
                .unwrap_or(defaults.open_now_max_candidates),
            reverse_limit: number("GEORS_REVERSE_LIMIT")?.unwrap_or(defaults.reverse_limit),
            batch_max: number("GEORS_BATCH_MAX")?.unwrap_or(defaults.batch_max),
            batch_concurrency: number("GEORS_BATCH_CONCURRENCY")?
                .unwrap_or(defaults.batch_concurrency),
            corridor_max_samples: number("GEORS_CORRIDOR_MAX_SAMPLES")?
                .unwrap_or(defaults.corridor_max_samples),
            corridor_concurrency: number("GEORS_CORRIDOR_CONCURRENCY")?
                .unwrap_or(defaults.corridor_concurrency),
        };
        config.check()?;
        Ok(config)
    }

    /// Refuse settings that would make the service useless rather than run
    /// with them silently.
    pub fn check(&self) -> Result<(), String> {
        if self.page_window == 0 {
            return Err("GEORS_PAGE_WINDOW must be at least 1".into());
        }
        if self.batch_concurrency == 0 {
            return Err("GEORS_BATCH_CONCURRENCY must be at least 1".into());
        }
        if self.batch_max == 0 || self.batch_max > MAX_BATCH {
            return Err(format!("GEORS_BATCH_MAX must be between 1 and {MAX_BATCH}"));
        }
        if self.corridor_max_samples < 2 {
            return Err("GEORS_CORRIDOR_MAX_SAMPLES must be at least 2".into());
        }
        if self.corridor_concurrency == 0 {
            return Err("GEORS_CORRIDOR_CONCURRENCY must be at least 1".into());
        }
        if self.reverse_limit == 0 {
            return Err("GEORS_REVERSE_LIMIT must be at least 1".into());
        }
        if self.open_now_min_candidates == 0 {
            return Err("GEORS_OPEN_NOW_MIN_CANDIDATES must be at least 1".into());
        }
        if self.open_now_max_candidates == 0 {
            return Err("GEORS_OPEN_NOW_MAX_CANDIDATES must be at least 1".into());
        }
        // The cap is *not* refused against the page window: an operator may
        // set it wide for the day the window moves. The relationship is
        // enforced where it is used, by `open_now_cap`.
        if self.open_now_min_candidates > self.open_now_max_candidates {
            return Err(format!(
                "GEORS_OPEN_NOW_MIN_CANDIDATES={} is greater than GEORS_OPEN_NOW_MAX_CANDIDATES={}",
                self.open_now_min_candidates, self.open_now_max_candidates
            ));
        }
        Ok(())
    }

    /// The candidate cap an `open_now=true` `/v1/nearest` read may reach: the
    /// configured maximum, no wider than the page window the route promises
    /// never to exceed. `main` logs one line at startup when this clamp bites.
    pub fn open_now_cap(&self) -> usize {
        self.open_now_max_candidates.min(self.page_window)
    }

    /// A configuration for tests: no environment, a temporary data directory.
    pub fn for_tests(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_contract() {
        let c = Config::default();
        assert_eq!(c.bind, "0.0.0.0:2323");
        assert_eq!(c.data_dir, PathBuf::from("/data"));
        assert_eq!(
            c.address_points,
            PathBuf::from("/data/address_points/address_points.bin")
        );
        assert_eq!(c.batch_max, 50);
        assert_eq!(c.batch_concurrency, 8);
        assert!(c.check().is_ok());
        assert!(!c.categories.is_empty());
    }

    #[test]
    fn bad_settings_are_named() {
        let page = Config {
            page_window: 0,
            ..Config::default()
        };
        assert!(page.check().unwrap_err().contains("GEORS_PAGE_WINDOW"));
        let batch = Config {
            batch_max: 51,
            ..Config::default()
        };
        assert!(batch.check().unwrap_err().contains("GEORS_BATCH_MAX"));
        let corridor = Config {
            corridor_max_samples: 1,
            ..Config::default()
        };
        assert!(corridor.check().is_err());
    }

    #[test]
    fn the_open_now_candidate_depths_have_their_defaults() {
        let c = Config::default();
        assert_eq!(c.open_now_min_candidates, 50);
        assert_eq!(c.open_now_max_candidates, 500);
        assert_eq!(c.open_now_cap(), 500, "the window does not bite by default");
        assert!(c.check().is_ok());
    }

    #[test]
    fn the_candidate_depths_are_checked_and_named() {
        let inverted = Config {
            open_now_min_candidates: 600,
            open_now_max_candidates: 500,
            ..Config::default()
        };
        let message = inverted.check().unwrap_err();
        assert!(
            message.contains("GEORS_OPEN_NOW_MIN_CANDIDATES")
                && message.contains("GEORS_OPEN_NOW_MAX_CANDIDATES"),
            "{message}"
        );

        for (min, max, named) in [
            (0, 500, "GEORS_OPEN_NOW_MIN_CANDIDATES"),
            (50, 0, "GEORS_OPEN_NOW_MAX_CANDIDATES"),
        ] {
            let config = Config {
                open_now_min_candidates: min,
                open_now_max_candidates: max,
                ..Config::default()
            };
            let message = config.check().unwrap_err();
            assert!(message.contains(named), "{message}");
        }
    }

    /// A cap wider than the window boots — it is not refused — and the cap in
    /// force is the window's.
    #[test]
    fn a_cap_wider_than_the_window_boots_and_the_window_wins() {
        let config = Config {
            page_window: 200,
            ..Config::default()
        };
        assert!(config.check().is_ok());
        assert_eq!(config.open_now_max_candidates, 500);
        assert_eq!(config.open_now_cap(), 200);
    }

    /// The clamp reaches the first fetch, not only the number this test can
    /// read: with a 20-candidate window, `count=3` asks the engine for 20, not
    /// for the 50 the shipped minimum would otherwise read.
    #[test]
    fn a_narrow_window_lowers_the_first_open_now_fetch() {
        let config = Config {
            page_window: 20,
            ..Config::default()
        };
        assert!(config.check().is_ok());
        assert_eq!(
            crate::v1::nearest::open_now_first_limit(3, &config),
            20,
            "the window, not the 50-candidate default"
        );
        // Unclamped, the same request reads the default depth.
        let wide = Config::default();
        assert_eq!(crate::v1::nearest::open_now_first_limit(3, &wide), 50);
    }
}
