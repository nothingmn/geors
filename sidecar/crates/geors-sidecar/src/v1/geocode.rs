//! `GET /v1/geocode`: a text query to an address, in the flat shape a client
//! wants, with the ranking numbers kept so a caller can tell a confident hit
//! from a guess.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::{LonLat, Search};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::params;
use crate::place::{Found, GeocodeResult};
use crate::state::AppState;

use super::query;

pub const DEFAULT_LIMIT: usize = 1;
pub const MAX_RESULTS: usize = 20;

#[derive(Debug, Default, Deserialize)]
pub struct GeocodeParams {
    pub q: Option<String>,
    /// ISO 3166-1 alpha-2, any case.
    pub country: Option<String>,
    /// Both or neither: biases ranking toward this point without excluding
    /// anything outside it.
    pub near_lat: Option<f64>,
    pub near_lon: Option<f64>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct GeocodeResponse {
    pub results: Vec<GeocodeResult>,
}

pub async fn run(state: &Arc<AppState>, input: GeocodeParams) -> Result<GeocodeResponse, ApiError> {
    let text = match input.q.as_deref().map(str::trim) {
        Some(q) if !q.is_empty() => q.to_string(),
        _ => return Err(ApiError::bad_request("'q' is required")),
    };
    let limit = params::limit(input.limit, DEFAULT_LIMIT, MAX_RESULTS)?;
    let mut search = Search::text(text).limit(limit);
    if let Some(country) = input
        .country
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        search = search.countries([country]);
    }
    match (input.near_lat, input.near_lon) {
        (Some(lat), Some(lon)) => search = search.near(LonLat::new(lon, lat)),
        (None, None) => {}
        _ => {
            return Err(ApiError::bad_request(
                "'near_lat' and 'near_lon' must be given together",
            ));
        }
    }
    let found = state
        .query(move |geocoder| {
            Ok(geocoder
                .search(&search)?
                .iter()
                .map(|hit| Found::from_hit(hit, None))
                .collect::<Vec<_>>())
        })
        .await?;
    Ok(GeocodeResponse {
        results: found.iter().map(GeocodeResult::of).collect(),
    })
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<GeocodeParams>, QueryRejection>,
) -> Result<Json<GeocodeResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}
