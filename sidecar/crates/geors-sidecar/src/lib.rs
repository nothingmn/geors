//! geors-sidecar: the geors engine plus a composed API.
//!
//! The engine (`geors`, linked as a library — no HTTP hop, same process, same
//! memory-mapped index) answers text search, reverse geocoding, exact nearest
//! neighbours, lookup by OSM id and area containment. This service puts two
//! surfaces on top of it:
//!
//! - the **raw** geors routes, at geors' own paths and with geors' own
//!   GeoJSON (`/search`, `/api`, `/reverse`, `/nearest`, `/lookup`,
//!   `/contains`, `/status`, `/metrics`), so an existing client needs no
//!   change but the port;
//! - the **composed** `/v1` routes, plain JSON, which add what the engine
//!   does not do: plain-language categories, open-now (with a
//!   country/state → timezone table and an `opening_hours` evaluator),
//!   radius/geofence search, state restriction, paging past the engine's
//!   limit, detail by id, batch and corridor, and the civic address of a point
//!   from the Statistics Canada National Address Register (`nar`).
//!
//! It opens the data directory read-only and picks up a new `GENERATION` on
//! its own; it never writes to `/data`.

pub mod category;
pub mod config;
pub mod cursor;
pub mod error;
pub mod geo;
pub mod hours;
pub mod metrics;
pub mod nar;
pub mod params;
pub mod place;
pub mod raw;
pub mod regions;
pub mod state;
pub mod v1;

pub use config::Config;
pub use error::ApiError;
pub use state::{AppState, Clock, FixedClock, SystemClock, spawn_watcher};

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

/// The whole surface: raw routes, `/v1`, permissive CORS (as geors has) and
/// the metrics middleware.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/search", get(raw::search))
        .route("/api", get(raw::search))
        .route("/reverse", get(raw::reverse))
        .route("/nearest", get(raw::nearest))
        .route("/lookup", get(raw::lookup))
        .route("/contains", get(raw::contains))
        .route("/status", get(raw::status))
        .route("/metrics", get(raw::metrics))
        .merge(v1::router())
        .layer(middleware::from_fn_with_state(state.clone(), track))
        .with_state(state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
}

/// Count every request for `/metrics`, including the ones that 404.
async fn track(State(state): State<Arc<AppState>>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let started = Instant::now();
    let response = next.run(request).await;
    state
        .metrics
        .record(&path, response.status().as_u16(), started.elapsed());
    response
}
