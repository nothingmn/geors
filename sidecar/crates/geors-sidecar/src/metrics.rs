//! Prometheus metrics (`GET /metrics`, text exposition format 0.0.4).
//!
//! The names, buckets and labels are the ones geors' own server exposes, so
//! an existing dashboard keeps working; the `/v1` routes are counted under
//! their own endpoint labels beside the raw ones. Collected with plain
//! atomics — no lock on the request path.

use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Endpoints counted separately; everything else is `other`.
const ENDPOINTS: [&str; 17] = [
    "search",
    "reverse",
    "nearest",
    "lookup",
    "contains",
    "status",
    "v1_categories",
    "v1_nearby",
    "v1_nearest",
    "v1_geocode",
    "v1_reverse",
    "v1_place",
    "v1_regions",
    "v1_within",
    "v1_batch",
    "v1_corridor",
    "other",
];

/// Histogram bucket upper bounds, seconds.
const BUCKETS: [f64; 11] = [
    0.001, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5,
];

#[derive(Default)]
struct Endpoint {
    requests: AtomicU64,
    errors: AtomicU64,
    micros: AtomicU64,
    /// Requests per bucket (not cumulative); the last one is +Inf.
    buckets: [AtomicU64; BUCKETS.len() + 1],
}

#[derive(Default)]
pub struct Metrics {
    endpoints: [Endpoint; ENDPOINTS.len()],
}

/// The endpoint a request path is counted under.
fn endpoint(path: &str) -> &'static str {
    match path {
        "/search" | "/api" => "search",
        "/reverse" => "reverse",
        "/nearest" => "nearest",
        "/lookup" => "lookup",
        "/contains" => "contains",
        "/status" => "status",
        "/v1/categories" => "v1_categories",
        "/v1/nearby" => "v1_nearby",
        "/v1/nearest" => "v1_nearest",
        "/v1/geocode" => "v1_geocode",
        "/v1/reverse" => "v1_reverse",
        "/v1/regions" => "v1_regions",
        "/v1/search/within" => "v1_within",
        "/v1/batch" => "v1_batch",
        "/v1/corridor" => "v1_corridor",
        "" | "/" => "other",
        p if p.starts_with("/v1/place/") => "v1_place",
        _ => "other",
    }
}

fn index(name: &str) -> usize {
    ENDPOINTS
        .iter()
        .position(|e| *e == name)
        .unwrap_or(ENDPOINTS.len() - 1)
}

impl Metrics {
    pub fn record(&self, path: &str, status: u16, elapsed: Duration) {
        let e = &self.endpoints[index(endpoint(path))];
        e.requests.fetch_add(1, Ordering::Relaxed);
        if status >= 400 {
            e.errors.fetch_add(1, Ordering::Relaxed);
        }
        e.micros
            .fetch_add(elapsed.as_micros() as u64, Ordering::Relaxed);
        let secs = elapsed.as_secs_f64();
        let bucket = BUCKETS
            .iter()
            .position(|&le| secs <= le)
            .unwrap_or(BUCKETS.len());
        e.buckets[bucket].fetch_add(1, Ordering::Relaxed);
    }

    /// The metrics page. `status` is `None` while no data is loaded, which
    /// reports zero partitions rather than failing.
    pub fn render(&self, status: Option<&geors::Status>) -> String {
        let mut out = String::new();
        let load = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let header = |out: &mut String, name: &str, kind: &str, help: &str| {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} {kind}");
        };
        header(
            &mut out,
            "geors_requests_total",
            "counter",
            "HTTP requests by endpoint.",
        );
        for (name, e) in ENDPOINTS.iter().zip(&self.endpoints) {
            let _ = writeln!(
                out,
                "geors_requests_total{{endpoint=\"{name}\"}} {}",
                load(&e.requests)
            );
        }
        header(
            &mut out,
            "geors_request_errors_total",
            "counter",
            "HTTP responses with status 4xx or 5xx by endpoint.",
        );
        for (name, e) in ENDPOINTS.iter().zip(&self.endpoints) {
            let _ = writeln!(
                out,
                "geors_request_errors_total{{endpoint=\"{name}\"}} {}",
                load(&e.errors)
            );
        }
        header(
            &mut out,
            "geors_request_duration_seconds",
            "histogram",
            "Request latency by endpoint.",
        );
        for (name, e) in ENDPOINTS.iter().zip(&self.endpoints) {
            let mut cumulative = 0;
            for (i, le) in BUCKETS
                .iter()
                .map(|b| b.to_string())
                .chain(["+Inf".into()])
                .enumerate()
            {
                cumulative += load(&e.buckets[i]);
                let _ = writeln!(
                    out,
                    "geors_request_duration_seconds_bucket{{endpoint=\"{name}\",le=\"{le}\"}} {cumulative}"
                );
            }
            let _ = writeln!(
                out,
                "geors_request_duration_seconds_sum{{endpoint=\"{name}\"}} {}",
                load(&e.micros) as f64 / 1e6
            );
            let _ = writeln!(
                out,
                "geors_request_duration_seconds_count{{endpoint=\"{name}\"}} {}",
                load(&e.requests)
            );
        }

        header(
            &mut out,
            "geors_partitions",
            "gauge",
            "Loaded country partitions.",
        );
        let partitions = status.map(|s| s.partitions.as_slice()).unwrap_or_default();
        let _ = writeln!(out, "geors_partitions {}", partitions.len());
        header(
            &mut out,
            "geors_places",
            "gauge",
            "Places per loaded partition.",
        );
        for p in partitions {
            let _ = writeln!(
                out,
                "geors_places{{country=\"{}\",partition=\"{}\"}} {}",
                p.country_code, p.name, p.places
            );
        }
        header(
            &mut out,
            "geors_data_loaded_timestamp_seconds",
            "gauge",
            "When the loaded data was opened (Unix time).",
        );
        let _ = writeln!(
            out,
            "geors_data_loaded_timestamp_seconds {}",
            status.map(|s| s.loaded_unix).unwrap_or(0)
        );
        header(
            &mut out,
            "geors_build_info",
            "gauge",
            "Version and loaded data generation (value is always 1).",
        );
        let _ = writeln!(
            out,
            "geors_build_info{{version=\"{}\",generation=\"{}\"}} 1",
            env!("CARGO_PKG_VERSION"),
            status
                .and_then(|s| s.generation.clone())
                .unwrap_or_default()
                .replace(['"', '\\', '\n'], "")
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_by_endpoint_and_bucket() {
        let m = Metrics::default();
        m.record("/api", 200, Duration::from_millis(3));
        m.record("/search", 400, Duration::from_millis(30));
        m.record("/v1/nearby", 200, Duration::from_millis(1));
        m.record("/v1/place/N/1", 404, Duration::from_millis(1));
        m.record("/nope", 404, Duration::from_millis(1));
        let search = &m.endpoints[index("search")];
        assert_eq!(search.requests.load(Ordering::Relaxed), 2);
        assert_eq!(search.errors.load(Ordering::Relaxed), 1);
        assert_eq!(
            m.endpoints[index("v1_nearby")]
                .requests
                .load(Ordering::Relaxed),
            1
        );
        assert_eq!(
            m.endpoints[index("v1_place")]
                .errors
                .load(Ordering::Relaxed),
            1
        );
        assert_eq!(
            m.endpoints[index("other")].requests.load(Ordering::Relaxed),
            1
        );
        let text = m.render(None);
        assert!(text.contains("geors_requests_total{endpoint=\"search\"} 2"));
        assert!(text.contains("geors_partitions 0"));
        assert!(text.contains("geors_build_info{version=\""));
        assert!(text.contains("le=\"+Inf\""));
    }

    #[test]
    fn every_endpoint_has_a_label() {
        for name in ENDPOINTS {
            assert_eq!(
                index(name),
                ENDPOINTS.iter().position(|e| *e == name).unwrap()
            );
        }
        assert_eq!(endpoint("/v1/search/within"), "v1_within");
        assert_eq!(endpoint("/v1/categories"), "v1_categories");
        assert_eq!(endpoint("/v1/place/R/99"), "v1_place");
        assert_eq!(endpoint("/v1/unknown"), "other");
    }
}
