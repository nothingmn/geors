//! `GET /v1/regions`: which administrative areas contain a point,
//! district → country, most specific first — and the answer `/v1/search/within`
//! uses to know what "British Columbia" means.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::Contains;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::params;
use crate::place::Found;
use crate::state::AppState;

use super::query;

#[derive(Debug, Default, Deserialize)]
pub struct RegionsParams {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct RegionEntry {
    /// `district`, `city`, `county`, `state`, `country`.
    pub layer: String,
    pub name: Option<String>,
    pub country_code: String,
}

#[derive(Debug, Serialize)]
pub struct RegionsResponse {
    pub regions: Vec<RegionEntry>,
}

pub async fn run(state: &Arc<AppState>, input: RegionsParams) -> Result<RegionsResponse, ApiError> {
    let point = params::required_point(input.lat, input.lon)?;
    let request = Contains::at(point);
    let found = state
        .query(move |geocoder| {
            Ok(geocoder
                .contains(&request)?
                .iter()
                .map(|hit| Found::from_hit(hit, None))
                .collect::<Vec<_>>())
        })
        .await?;
    Ok(RegionsResponse {
        regions: found
            .iter()
            .map(|f| RegionEntry {
                layer: f.place.layer.as_str().to_string(),
                name: f.place.name.clone(),
                country_code: f.country_code(),
            })
            .collect(),
    })
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<RegionsParams>, QueryRejection>,
) -> Result<Json<RegionsResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}
