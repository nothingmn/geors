//! `GET /v1/search/within`: the province/state restriction the engine has no
//! filter for, plus the same paging the other list routes have.
//!
//! Two spatial modes: a point and a radius, or a bounding box. Two text modes:
//! free text, or a category term, and both together if the caller wants
//! "pharmacies in Burnaby". The region restriction is a post-filter on each
//! result's `state`, with the spellings resolved through the same table the
//! timezone lookup uses, so `state=BC` and `state=British Columbia` are the
//! same request.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::{BBox, Search};
use serde::{Deserialize, Serialize};

use crate::config::{DEFAULT_LIMIT, MAX_LIMIT};
use crate::cursor::{Cursor, PageOptions, SortBy, paginate};
use crate::error::ApiError;
use crate::params;
use crate::place::{ApiPlace, Found, open_state};
use crate::regions;
use crate::state::AppState;

use super::query;

pub const DEFAULT_RADIUS_M: f64 = 2_000.0;
pub const MAX_RADIUS_M: f64 = 50_000.0;

#[derive(Debug, Default, Deserialize)]
pub struct WithinParams {
    pub q: Option<String>,
    pub category: Option<String>,
    /// A state or province, by name or code (`BC`, `British Columbia`,
    /// `Washington`).
    pub state: Option<String>,
    /// ISO 3166-1 alpha-2, any case: a hard filter inside the engine.
    pub country: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// Defaults to 2000 m when `lat`/`lon` are given.
    pub radius: Option<f64>,
    /// `min_lon,min_lat,max_lon,max_lat`, as geors' `/search` takes it.
    pub bbox: Option<String>,
    pub open_now: Option<bool>,
    pub limit: Option<usize>,
    pub page: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WithinResponse {
    pub results: Vec<ApiPlace>,
    pub next_cursor: Option<String>,
}

pub async fn run(state: &Arc<AppState>, input: WithinParams) -> Result<WithinResponse, ApiError> {
    let text = match input.q.as_deref().map(str::trim) {
        Some(q) if !q.is_empty() => Some(q.to_string()),
        _ => None,
    };
    let category = match input.category.as_deref().map(str::trim) {
        Some(term) if !term.is_empty() => Some(
            state
                .config
                .categories
                .resolve(term)
                .map_err(ApiError::bad_request)?,
        ),
        _ => None,
    };
    if text.is_none() && category.is_none() {
        return Err(ApiError::bad_request("'q' or 'category' is required"));
    }
    let bbox = match input
        .bbox
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
    {
        Some(text) => Some(BBox::parse(text).map_err(ApiError::bad_request)?),
        None => None,
    };
    let point = params::point(input.lat, input.lon)?;
    if point.is_none() && bbox.is_none() {
        return Err(ApiError::bad_request(
            "'lat' and 'lon' (with an optional 'radius') or a 'bbox' is required",
        ));
    }
    let radius = match (point, input.radius) {
        (Some(_), value) => Some(params::radius(value, MAX_RADIUS_M)?.unwrap_or(DEFAULT_RADIUS_M)),
        (None, Some(_)) => {
            return Err(ApiError::bad_request("'radius' requires 'lat' and 'lon'"));
        }
        (None, None) => None,
    };
    let limit = params::limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT)?;
    let cursor = input.page.as_deref().map(Cursor::decode).transpose()?;
    let only_open = input.open_now.unwrap_or(false);

    let window = state.config.page_window.max(limit);
    let mut search = match (&text, point, bbox) {
        (Some(q), _, _) => Search::text(q.clone()),
        (None, Some(p), _) => Search::around(p),
        (None, None, Some(b)) => Search::within(b),
        (None, None, None) => unreachable!("checked above"),
    };
    if let Some(p) = point {
        search = search.near(p);
    }
    if let Some(r) = radius {
        search = search.radius_m(r);
    }
    if let Some(b) = bbox {
        search = search.bbox(b);
    }
    search = search.limit(window);
    if let Some(resolved) = &category {
        search = search.tags(resolved.filter.clone());
    }
    let country = input
        .country
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string);
    if let Some(country) = &country {
        search = search.countries([country.clone()]);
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
    let window_full = found.len() >= window;
    let sort = if point.is_some() {
        SortBy::Distance
    } else {
        SortBy::Importance
    };

    let now = state.clock.now();
    let mut found = found;
    if let Some(wanted) = input
        .state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        found.retain(|f| regions::state_matches(country.as_deref(), wanted, f.state()));
    }
    if only_open {
        found.retain(|f| open_state(f, now) == Some(true));
    }
    let page = paginate(
        found,
        sort,
        &PageOptions { limit, cursor },
        window_full,
        radius,
    );
    Ok(WithinResponse {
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
    params: Result<Query<WithinParams>, QueryRejection>,
) -> Result<Json<WithinResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}
