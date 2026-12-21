//! `GET /v1/nearest`: the nearest N of a chain or category, at any distance up
//! to a cap.
//!
//! geors' `/nearest` takes no text, and `/search` with text is
//! relevance-ranked, so "the nearest 3 Starbucks" is not a query either route
//! answers. This route walks a radius ladder — 250 m, 500 m, 1 km, ... — and
//! stops at the first radius that yields enough results, reporting which one
//! it used so the caller can tell "3 within 300 m" from "3 within 20 km".
//!
//! With `open_now=true` the route also reads deeper inside a rung: a rung's
//! nearest candidates are often closed, and no radius reaches past them, so the
//! candidate list widens four times at a time from `open_now_min_candidates`
//! until `count` open places are found, the rung holds no more, or
//! `open_now_max_candidates` (clamped to `page_window`) is reached.

use std::collections::HashSet;
use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::{LonLat, Nearest, OsmType, Search};
use serde::{Deserialize, Serialize};

use crate::category::Resolved;
use crate::config::Config;
use crate::error::ApiError;
use crate::params;
use crate::place::{ApiPlace, Found, open_state};
use crate::state::AppState;

use super::query;

pub const DEFAULT_COUNT: usize = 3;
pub const MAX_COUNT: usize = 20;
pub const DEFAULT_MAX_RADIUS_M: f64 = 20_000.0;
pub const ABSOLUTE_MAX_RADIUS_M: f64 = 100_000.0;
/// How many candidates one rung asks for when `open_now` is off: more than the
/// caller wants, because the dedupe between rungs can drop some.
const HEADROOM: usize = 3;
/// How much wider each successive read of one rung is. Four matches the
/// engine's own widening step, so one deepening read is the engine's next size
/// up rather than a size it has never served.
const DEEPEN_FACTOR: usize = 4;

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

/// How many candidates the first read of a rung asks for. Unfiltered, it is
/// today's `count + HEADROOM`: one fetch per rung, and the cost is unchanged.
/// Filtered, it is `count`, raised to `open_now_min_candidates` so a closed head
/// is seen past, and clamped to the cap so the read never asks wider than the
/// page window the route promises never to exceed.
fn first_limit(only_open: bool, count: usize, config: &Config) -> usize {
    if only_open {
        open_now_first_limit(count, config)
    } else {
        count + HEADROOM
    }
}

/// The filtered first read's depth, on its own so the clamp can be tested
/// against a configuration rather than through a live engine.
pub(crate) fn open_now_first_limit(count: usize, config: &Config) -> usize {
    count
        .max(config.open_now_min_candidates)
        .min(config.open_now_cap())
}

/// The limit for the next read of the same rung, or `None` when this rung is
/// done: `count` open places are visible, the engine returned fewer than asked
/// (so this rung holds no more of that kind), or the cap is reached. A closed
/// head widens the read four times at a time, never past `cap`.
pub fn next_limit(
    limit: usize,
    returned: usize,
    visible: usize,
    count: usize,
    cap: usize,
) -> Option<usize> {
    if visible >= count || returned < limit || limit >= cap {
        return None;
    }
    Some(limit.saturating_mul(DEEPEN_FACTOR).min(cap))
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
    let cap = state.config.open_now_cap();
    let mut limit = first_limit(only_open, count, &state.config);
    let mut collected: Vec<Found> = Vec::new();
    // The dedupe's index, kept beside `collected`: membership is a hash lookup
    // rather than a scan, which matters once the head widens to hundreds.
    let mut seen: HashSet<(OsmType, i64)> = HashSet::new();
    let mut radius_used = max_radius;
    'rungs: for radius in ladder(max_radius) {
        // One or more reads of this rung. A filtered read deepens until it has
        // `count` open places, the rung holds no more of that kind, or the cap
        // is reached; the depth carries to the next rung, so a wider radius is
        // not re-read shallowly. An unfiltered read takes exactly one fetch,
        // as it always has.
        loop {
            let found = fetch(state, point, radius, &mode, limit).await?;
            let returned = found.len();
            for item in found {
                if seen.insert((item.place.osm_type, item.place.osm_id)) {
                    collected.push(item);
                }
            }
            radius_used = radius;
            let visible = collected
                .iter()
                .filter(|f| !only_open || open_state(f, now) == Some(true))
                .count();
            if visible >= count {
                break 'rungs;
            }
            if !only_open {
                break;
            }
            match next_limit(limit, returned, visible, count, cap) {
                Some(wider) => limit = wider,
                None => break,
            }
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

    #[test]
    fn the_open_now_read_starts_at_the_configured_minimum() {
        let config = Config::default();
        assert_eq!(first_limit(true, 3, &config), 50, "the shipped minimum");
        assert_eq!(first_limit(true, 20, &config), 50, "count is below it");
        let raised = Config {
            open_now_min_candidates: 100,
            ..Config::default()
        };
        assert_eq!(first_limit(true, 3, &raised), 100, "count is raised to it");
        // And never past the cap the page window allows.
        let narrow = Config {
            page_window: 20,
            ..Config::default()
        };
        assert_eq!(first_limit(true, 3, &narrow), 20, "the window clamps it");
    }

    #[test]
    fn deepening_widens_four_times_on_a_closed_head() {
        // 50 candidates read, none of them open, five wanted: four times wider.
        assert_eq!(next_limit(50, 50, 0, 5, 500), Some(200));
        assert_eq!(
            next_limit(200, 200, 0, 5, 500),
            Some(500),
            "clamped to the cap"
        );
    }

    #[test]
    fn deepening_stops_at_the_cap() {
        assert_eq!(next_limit(200, 200, 0, 5, 200), None);
        assert_eq!(next_limit(500, 500, 0, 5, 500), None);
        // Four times 150 is 600, but the cap is 400: the next read is 400 and
        // that read is the last.
        assert_eq!(next_limit(150, 150, 0, 5, 400), Some(400));
    }

    #[test]
    fn deepening_stops_when_the_rung_holds_no_more_of_that_kind() {
        // The engine returned fewer than asked: there is nothing further out
        // inside this radius to read, so widen the radius instead.
        assert_eq!(next_limit(50, 11, 2, 5, 500), None);
        assert_eq!(next_limit(50, 0, 0, 5, 500), None);
    }

    #[test]
    fn deepening_stops_when_the_count_is_already_visible() {
        assert_eq!(next_limit(50, 50, 5, 5, 500), None);
        assert_eq!(next_limit(50, 50, 6, 5, 500), None);
    }

    #[test]
    fn an_unfiltered_read_keeps_todays_single_fetch() {
        // The depth is unchanged when the filter is off, and `run` breaks out
        // of the rung after that one fetch: the deepening exists to see past a
        // closed head, and an unfiltered read has none.
        let config = Config::default();
        assert_eq!(first_limit(false, 3, &config), 3 + HEADROOM);
        assert_eq!(first_limit(false, 5, &config), 5 + HEADROOM);
        assert_eq!(
            first_limit(
                false,
                3,
                &Config {
                    page_window: 20,
                    ..Config::default()
                }
            ),
            3 + HEADROOM,
            "the window clamp is the filtered path's"
        );
    }
}
