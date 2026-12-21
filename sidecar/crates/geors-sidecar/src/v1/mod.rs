//! The composed `/v1` surface: one plain-JSON shape for a consumer, with the
//! seven composed features the wrapper design names (category terms, open-now,
//! radius/geofence, region restriction, paging, detail by id, corridor).
//!
//! Each operation is a `run` function over its parameter struct, and a thin
//! `handler` that parses the query string and calls it. `POST /v1/batch`
//! reaches the same `run` functions with parameters taken from JSON, so the
//! two routes cannot drift apart.

pub mod batch;
pub mod categories;
pub mod corridor;
pub mod geocode;
pub mod nearby;
pub mod nearest;
pub mod place;
pub mod regions;
pub mod reverse;
pub mod within;

use std::sync::Arc;

use axum::Router;
use axum::extract::Query;
use axum::extract::rejection::QueryRejection;
use axum::routing::{get, post};
use serde::de::DeserializeOwned;

use crate::error::ApiError;
use crate::state::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/v1/categories", get(categories::handler))
        .route("/v1/nearby", get(nearby::handler))
        .route("/v1/nearest", get(nearest::handler))
        .route("/v1/geocode", get(geocode::handler))
        .route("/v1/reverse", get(reverse::handler))
        .route("/v1/place/{osm_type}/{osm_id}", get(place::handler))
        .route("/v1/regions", get(regions::handler))
        .route("/v1/search/within", get(within::handler))
        .route("/v1/batch", post(batch::handler))
        .route("/v1/corridor", get(corridor::handler))
}

/// A query string that failed to deserialize is a 400 with our error shape.
pub(crate) fn query<T: DeserializeOwned>(
    params: Result<Query<T>, QueryRejection>,
) -> Result<T, ApiError> {
    Ok(params?.0)
}
