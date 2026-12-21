//! `GET /v1/nearest`: the nearest N of a chain or category, at any distance up
//! to a cap.
//!
//! geors' `/nearest` takes no text, and `/search` with text is
//! relevance-ranked, so "the nearest 3 Starbucks" is not a query either route
//! answers. This route walks a radius ladder — 250 m, 500 m, 1 km, ... — and
//! stops at the first radius that yields enough results, reporting which one
//! it used so the caller can tell "3 within 300 m" from "3 within 20 km".

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::{LonLat, Nearest, Search};
use serde::{Deserialize, Serialize};

use crate::category::Resolved;
use crate::error::ApiError;
use crate::params;
use crate::place::{ApiPlace, Found, open_state};
use crate::state::AppState;

use super::query;

pub const DEFAULT_COUNT: usize = 3;
pub const MAX_COUNT: usize = 20;
pub const DEFAULT_MAX_RADIUS_M: f64 = 20_000.0;
pub const ABSOLUTE_MAX_RADIUS_M: f64 = 100_000.0;
/// How many results one rung asks for: more than the caller wants, because
/// the open-now filter and the dedupe between rungs can drop some.
const HEADROOM: usize = 3;

#[derive(Debug, Default, Deserialize)]
pub struct NearestParams {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// A brand ("Starbucks") or a category term ("pharmacy").
    pub of: Option<String>,
    /// `brand`, `category` or `any` (default): a term the category map knows
    /// is treated as a category, anything else as search text.
    pub kind: Option<String>,
    pub count: Option<usize>,
    pub max_radius: Option<f64>,
    pub open_now: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct NearestResponse {
    pub results: Vec<ApiPlace>,
    pub radius_used_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Brand,
    Category,
    Any,
}

enum Mode {
    Category(Resolved),
    Text(String),
}

/// The radii tried, ascending, ending at `max_radius`.
pub fn ladder(max_radius: f64) -> Vec<f64> {
    const RUNGS: [f64; 8] = [
        250.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0, 50_000.0,
    ];
    let mut out: Vec<f64> = RUNGS.iter().copied().filter(|r| *r < max_radius).collect();
    out.push(max_radius);
    out
}

pub async fn run(state: &Arc<AppState>, input: NearestParams) -> Result<NearestResponse, ApiError> {
    let point = params::required_point(input.lat, input.lon)?;
    let of = match input.of.as_deref().map(str::trim) {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => {
            return Err(ApiError::bad_request(
                "'of' is required: a brand, a category term, or an osm_tag filter",
            ));
        }
    };
    let kind = match input.kind.as_deref().map(str::trim) {
        None | Some("") | Some("any") => Kind::Any,
        Some("brand") => Kind::Brand,
        Some("category") => Kind::Category,
        Some(other) => {
            return Err(ApiError::bad_request(format!(
                "invalid 'kind' '{other}' (expected brand, category or any)"
            )));
        }
    };
    let count = params::limit(input.count, DEFAULT_COUNT, MAX_COUNT)?;
    let max_radius = match input.max_radius {
        Some(value) => {
            params::radius(Some(value), ABSOLUTE_MAX_RADIUS_M)?.unwrap_or(DEFAULT_MAX_RADIUS_M)
        }
        None => DEFAULT_MAX_RADIUS_M,
    };
    if max_radius > ABSOLUTE_MAX_RADIUS_M {
        return Err(ApiError::bad_request(format!(
            "'max_radius' must be at most {ABSOLUTE_MAX_RADIUS_M} metres"
        )));
    }
    let only_open = input.open_now.unwrap_or(false);
    let categories = &state.config.categories;
    let mode = match kind {
        Kind::Category => Mode::Category(categories.resolve(&of).map_err(ApiError::bad_request)?),
        Kind::Brand => Mode::Text(of.clone()),
        Kind::Any => match categories.resolve(&of) {
            Ok(resolved) => Mode::Category(resolved),
            Err(_) => Mode::Text(of.clone()),
        },
    };

    let now = state.clock.now();
    let wanted = count + HEADROOM;
    let mut collected: Vec<Found> = Vec::new();
    let mut radius_used = max_radius;
    for radius in ladder(max_radius) {
        let found = fetch(state, point, radius, &mode, wanted).await?;
        for item in found {
            let known = collected.iter().any(|f| {
                f.place.osm_type == item.place.osm_type && f.place.osm_id == item.place.osm_id
            });
            if !known {
                collected.push(item);
            }
        }
        radius_used = radius;
        let visible = collected
            .iter()
            .filter(|f| !only_open || open_state(f, now) == Some(true))
            .count();
        if visible >= count {
            break;
        }
    }

    collected.sort_by(|a, b| {
        let (x, y) = (
            a.distance_m.unwrap_or(f64::INFINITY),
            b.distance_m.unwrap_or(f64::INFINITY),
        );
        x.total_cmp(&y)
            .then_with(|| a.place.osm_type.as_str().cmp(b.place.osm_type.as_str()))
            .then_with(|| a.place.osm_id.cmp(&b.place.osm_id))
    });
    let results: Vec<ApiPlace> = collected
        .iter()
        .filter(|f| !only_open || open_state(f, now) == Some(true))
        .take(count)
        .map(|f| ApiPlace::of(f, open_state(f, now)))
        .collect();
    Ok(NearestResponse {
        results,
        radius_used_m: radius_used,
    })
}

async fn fetch(
    state: &Arc<AppState>,
    point: LonLat,
    radius: f64,
    mode: &Mode,
    want: usize,
) -> Result<Vec<Found>, ApiError> {
    match mode {
        Mode::Category(resolved) => {
            let request = Nearest::to(point)
                .max_distance_m(radius)
                .tags(resolved.filter.clone())
                .limit(want);
            state
                .query(move |geocoder| {
                    Ok(geocoder
                        .nearest(&request)?
                        .iter()
                        .map(|hit| Found::from_hit(hit, None))
                        .collect::<Vec<_>>())
                })
                .await
        }
        Mode::Text(text) => {
            let request = Search::text(text.clone())
                .near(point)
                .radius_m(radius)
                .autocomplete(false)
                .limit(want);
            state
                .query(move |geocoder| {
                    Ok(geocoder
                        .search(&request)?
                        .iter()
                        .map(|hit| Found::from_hit(hit, None))
                        .collect::<Vec<_>>())
                })
                .await
        }
    }
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<NearestParams>, QueryRejection>,
) -> Result<Json<NearestResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_ascends_and_ends_at_the_cap() {
        let l = ladder(20_000.0);
        assert_eq!(l.last(), Some(&20_000.0));
        assert_eq!(l.first(), Some(&250.0));
        assert!(l.windows(2).all(|w| w[0] < w[1]), "{l:?}");
        // A tiny cap gives one rung, not eight.
        assert_eq!(ladder(100.0), vec![100.0]);
        // A cap between rungs does not invent a bigger one.
        let l = ladder(1_500.0);
        assert_eq!(l.last(), Some(&1_500.0));
        assert!(l.iter().all(|r| *r <= 1_500.0));
    }
}
