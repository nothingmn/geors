//! `GET /v1/nearby`: "all drug stores within 500 m of here", nearest first,
//! pageable past the engine's limit.
//!
//! The engine answers a radius query natively; what it cannot do is page, so
//! each request draws a window of candidates (500 by default), applies the
//! open-now filter, drops everything the cursor has already seen, and returns
//! the next `limit`.
//!
//! With no `category`, the answer is "what is around me": points of interest
//! only, since unnamed houses and street segments are not what the question
//! means.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::{Layer, Search};
use serde::{Deserialize, Serialize};

use crate::config::{DEFAULT_LIMIT, DEFAULT_NEARBY_RADIUS_M, MAX_LIMIT, MAX_NEARBY_RADIUS_M};
use crate::cursor::{Cursor, PageOptions, SortBy, paginate};
use crate::error::ApiError;
use crate::params;
use crate::place::{ApiPlace, Found, open_state};
use crate::state::AppState;

use super::query;

#[derive(Debug, Default, Deserialize)]
pub struct NearbyParams {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// Metres; at most 5000. Defaults to 1000, or to the radius the page
    /// cursor was drawn from.
    pub radius: Option<f64>,
    /// A plain-language term ("drug store"), or an `osm_tag` filter
    /// ("amenity:pharmacy"). Omitted: points of interest.
    pub category: Option<String>,
    /// `true` keeps only places evaluated as open.
    pub open_now: Option<bool>,
    pub limit: Option<usize>,
    /// `next_cursor` from the previous page.
    pub page: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct NearbyResponse {
    pub results: Vec<ApiPlace>,
    pub next_cursor: Option<String>,
    pub total_returned: usize,
}

pub async fn run(
    state: &Arc<AppState>,
    params_in: NearbyParams,
) -> Result<NearbyResponse, ApiError> {
    let point = params::required_point(params_in.lat, params_in.lon)?;
    let cursor = params_in.page.as_deref().map(Cursor::decode).transpose()?;
    let radius = match params_in.radius {
        Some(value) => {
            params::radius(Some(value), MAX_NEARBY_RADIUS_M)?.unwrap_or(DEFAULT_NEARBY_RADIUS_M)
        }
        None => cursor
            .and_then(|c| c.radius)
            .unwrap_or(DEFAULT_NEARBY_RADIUS_M),
    };
    let limit = params::limit(params_in.limit, DEFAULT_LIMIT, MAX_LIMIT)?;
    let only_open = params_in.open_now.unwrap_or(false);
    let category = match params_in.category.as_deref().map(str::trim) {
        Some(term) if !term.is_empty() => Some(
            state
                .config
                .categories
                .resolve(term)
                .map_err(ApiError::bad_request)?,
        ),
        _ => None,
    };

    let window = state.config.page_window.max(limit);
    let mut search = Search::around(point).radius_m(radius).limit(window);
    search = match &category {
        Some(resolved) => search.tags(resolved.filter.clone()),
        None => search.layers([Layer::Poi]),
    };

    let found = state
        .query(move |geocoder| {
            Ok(geocoder
                .search(&search)?
                .iter()
                .map(|hit| Found::from_hit(hit, None))
                .collect::<Vec<_>>())
        })
        .await?;
    let window_full = found.len() >= window;

    let now = state.clock.now();
    let mut found = found;
    if only_open {
        found.retain(|f| open_state(f, now) == Some(true));
    }
    let page = paginate(
        found,
        SortBy::Distance,
        &PageOptions { limit, cursor },
        window_full,
        Some(radius),
    );
    Ok(NearbyResponse {
        total_returned: page.results.len(),
        results: page
            .results
            .iter()
            .map(|f| ApiPlace::of(f, open_state(f, now)))
            .collect(),
        next_cursor: page.next_cursor,
    })
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<NearbyParams>, QueryRejection>,
) -> Result<Json<NearbyResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}
