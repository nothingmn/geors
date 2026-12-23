//! `GET /v1/reverse`: the address at a point, plus the named places around it.
//!
//! geors' `/reverse` already returns the address-like places nearest a point;
//! the composed route returns them twice over: the best one as a structured
//! `address`, and all of them as place objects, which is what a client showing
//! "you are at 12 Main St — three cafés within 100 m" needs.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::Reverse;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::nar::{AddressPoint, MAX_DISTANCE_M};
use crate::params;
use crate::place::{ApiAddress, ApiPlace, Found, open_state};
use crate::state::AppState;

use super::query;

pub const DEFAULT_RADIUS_M: f64 = 1_000.0;
pub const MAX_RADIUS_M: f64 = 50_000.0;

#[derive(Debug, Default, Deserialize)]
pub struct ReverseParams {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct ReverseResponse {
    /// The structured address of the nearest result, or `null` when nothing
    /// is within the radius.
    pub address: Option<ApiAddress>,
    /// The civic address from the Statistics Canada National Address Register
    /// within [`crate::nar::MAX_DISTANCE_M`] of the query point, or `null` when
    /// no register point is that close (or no register is loaded).
    ///
    /// It sits beside `address` rather than replacing it: the map record and
    /// the register disagree often, the map record carries what a person would
    /// name (cafés, shops), and the register carries the house number the map
    /// record rarely has.
    pub address_point: Option<AddressPoint>,
    pub places: Vec<ApiPlace>,
}

pub async fn run(state: &Arc<AppState>, input: ReverseParams) -> Result<ReverseResponse, ApiError> {
    let point = params::required_point(input.lat, input.lon)?;
    let radius = params::radius(input.radius, MAX_RADIUS_M)?.unwrap_or(DEFAULT_RADIUS_M);
    let (lat, lon) = (point.lat, point.lon);
    let request = Reverse::at(point)
        .radius_m(radius)
        .limit(state.config.reverse_limit);

    let found = state
        .query(move |geocoder| {
            Ok(geocoder
                .reverse(&request)?
                .iter()
                .map(|hit| Found::from_hit(hit, None))
                .collect::<Vec<_>>())
        })
        .await?;

    let now = state.clock.now();
    let address = found.first().map(ApiAddress::of);
    let address_point = state
        .address_index()
        .and_then(|index| index.nearest(lat, lon, MAX_DISTANCE_M));
    Ok(ReverseResponse {
        address,
        address_point,
        places: found
            .iter()
            .map(|f| ApiPlace::of(f, open_state(f, now)))
            .collect(),
    })
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<ReverseParams>, QueryRejection>,
) -> Result<Json<ReverseResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}
