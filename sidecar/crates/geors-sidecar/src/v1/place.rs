//! `GET /v1/place/{osm_type}/{osm_id}`: one place, by id, with its whole
//! contact card — what a client shows after the user taps a search result.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use geors::PlaceRef;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::place::{ApiPlace, Found, open_state, osm_type_arg};
use crate::state::AppState;

use super::query;

#[derive(Debug, Default, Deserialize)]
pub struct PlaceParams {
    /// `N`, `W` or `R` (or `node`, `way`, `relation`), any case.
    pub osm_type: Option<String>,
    pub osm_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct PlaceResponse {
    pub place: ApiPlace,
}

pub async fn run(
    state: &Arc<AppState>,
    osm_type: &str,
    osm_id: i64,
) -> Result<PlaceResponse, ApiError> {
    let kind = osm_type_arg(osm_type).ok_or_else(|| {
        ApiError::bad_request(format!(
            "invalid osm_type '{osm_type}' (expected N, W or R)"
        ))
    })?;
    let reference: PlaceRef = format!("{}{osm_id}", kind.as_str())
        .parse()
        .map_err(|_| ApiError::bad_request(format!("invalid osm_id '{osm_id}'")))?;
    let found = state
        .query(move |geocoder| {
            Ok(geocoder
                .lookup(&[reference], &[] as &[&str])?
                .first()
                .map(|hit| Found::from_hit(hit, None)))
        })
        .await?
        .ok_or_else(|| {
            ApiError::not_found(format!(
                "no place {}{osm_id} in the loaded data",
                kind.as_str()
            ))
        })?;
    let now = state.clock.now();
    Ok(PlaceResponse {
        place: ApiPlace::of(&found, open_state(&found, now)),
    })
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    Path((osm_type, osm_id)): Path<(String, i64)>,
    query_params: Result<Query<PlaceParams>, QueryRejection>,
) -> Result<Json<PlaceResponse>, ApiError> {
    // The path carries both values; `?osm_id=` and friends are accepted for
    // symmetry with `/v1/batch` and ignored when the path has them.
    let _ = query(query_params)?;
    Ok(Json(run(&state, &osm_type, osm_id).await?))
}
