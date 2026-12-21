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
            bind: "0.0.0.0:2323".into(),
            watch_secs: 5,
            log: "info".into(),
            categories: Arc::new(CategoryMap::embedded()),
            page_window: 500,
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
            bind: var("GEORS_BIND").unwrap_or(defaults.bind),
            watch_secs: number("GEORS_WATCH_SECS")?.unwrap_or(defaults.watch_secs),
            log: var("GEORS_LOG")
                .or_else(|| var("RUST_LOG"))
                .unwrap_or(defaults.log),
            categories,
            page_window: number("GEORS_PAGE_WINDOW")?.unwrap_or(defaults.page_window),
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
        Ok(())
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
}
