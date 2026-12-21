//! `GET /v1/corridor`: what is along a route.
//!
//! The engine answers radius queries, not line queries, so the route is
//! sampled — a point every `width` metres — and each sample is one radius
//! query of that same width. Results are deduplicated by OSM id and sorted by
//! their distance to the line itself, not to the sample that found them, so a
//! place 10 m off the middle of a segment comes before one 150 m off its end.
//!
//! Sampling is capped (`GEORS_CORRIDOR_MAX_SAMPLES`, 120). A route long enough
//! to need more is scanned more coarsely rather than with hundreds of queries;
//! the documented consequence is that a very long corridor is searched with
//! gaps bigger than `width`.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use geors::{Layer, LonLat, OsmType, Search};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::config::{
    DEFAULT_CORRIDOR_LIMIT, DEFAULT_CORRIDOR_WIDTH_M, MAX_CORRIDOR_POINTS, MAX_CORRIDOR_WIDTH_M,
};
use crate::error::ApiError;
use crate::geo;
use crate::params;
use crate::place::{ApiPlace, Found, open_state};
use crate::state::AppState;

use super::query;

/// A corridor is a route, not a data set: past this the answer stops being
/// useful and starts being a denial of service.
pub const MAX_CORRIDOR_LIMIT: usize = 200;
/// Per sample, ask for this many places at most.
const PER_SAMPLE_MIN: usize = 20;
const PER_SAMPLE_MAX: usize = 50;

#[derive(Debug, Default, Deserialize)]
pub struct CorridorParams {
    /// `lat,lon;lat,lon;...`, at most 100 points.
    pub polyline: Option<String>,
    /// Half-width of the corridor, metres: at most 2000, default 200.
    pub width: Option<f64>,
    pub category: Option<String>,
    pub open_now: Option<bool>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct CorridorResponse {
    pub results: Vec<ApiPlace>,
}

/// Parse `lat,lon;lat,lon`.
pub fn parse_polyline(text: &str) -> Result<Vec<LonLat>, ApiError> {
    let mut out = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (lat, lon) = part.split_once(',').ok_or_else(|| {
            ApiError::bad_request(format!(
                "polyline point '{part}' must be 'lat,lon' (e.g. 49.28,-123.12)"
            ))
        })?;
        let lat: f64 = lat.trim().parse().map_err(|_| {
            ApiError::bad_request(format!(
                "polyline point '{part}' has a latitude that is not a number"
            ))
        })?;
        let lon: f64 = lon.trim().parse().map_err(|_| {
            ApiError::bad_request(format!(
                "polyline point '{part}' has a longitude that is not a number"
            ))
        })?;
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err(ApiError::bad_request(format!(
                "polyline point '{part}' is out of range (lat in [-90,90], lon in [-180,180])"
            )));
        }
        out.push(LonLat::new(lon, lat));
    }
    if out.len() < 2 {
        return Err(ApiError::bad_request(
            "'polyline' needs at least 2 points: 'lat,lon;lat,lon'",
        ));
    }
    if out.len() > MAX_CORRIDOR_POINTS {
        return Err(ApiError::bad_request(format!(
            "'polyline' has at most {MAX_CORRIDOR_POINTS} points"
        )));
    }
    Ok(out)
}

pub async fn run(
    state: &Arc<AppState>,
    input: CorridorParams,
) -> Result<CorridorResponse, ApiError> {
    let polyline = input
        .polyline
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| ApiError::bad_request("'polyline' is required: 'lat,lon;lat,lon'"))?;
    let path = parse_polyline(polyline)?;
    let width = match input.width {
        Some(value) => {
            params::radius(Some(value), MAX_CORRIDOR_WIDTH_M)?.unwrap_or(DEFAULT_CORRIDOR_WIDTH_M)
        }
        None => DEFAULT_CORRIDOR_WIDTH_M,
    };
    let limit = params::limit(input.limit, DEFAULT_CORRIDOR_LIMIT, MAX_CORRIDOR_LIMIT)?;
    let only_open = input.open_now.unwrap_or(false);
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
    let per_sample = limit.clamp(PER_SAMPLE_MIN, PER_SAMPLE_MAX);
    let samples = geo::sample_path(&path, width, state.config.corridor_max_samples);

    // Keyed by OSM identity, keeping the closest instance of each place.
    let mut best: HashMap<(OsmType, i64), (Found, f64)> = HashMap::new();
    let concurrency = state.config.corridor_concurrency.max(1);
    for chunk in samples.chunks(concurrency) {
        let mut tasks = JoinSet::new();
        for sample in chunk {
            let state = state.clone();
            let category = category.clone();
            let point = *sample;
            tasks.spawn(
                async move { sample_search(&state, point, width, category, per_sample).await },
            );
        }
        while let Some(joined) = tasks.join_next().await {
            let found = joined
                .map_err(|e| ApiError::upstream(format!("a corridor sample failed: {e}")))??;
            let now = state.clock.now();
            for item in found {
                if only_open && open_state(&item, now) != Some(true) {
                    continue;
                }
                let distance = geo::point_to_path_m(item.place.center, &path);
                let key = (item.place.osm_type, item.place.osm_id);
                match best.get_mut(&key) {
                    Some(existing) if existing.1 <= distance => {}
                    Some(existing) => *existing = (item, distance),
                    None => {
                        best.insert(key, (item, distance));
                    }
                }
            }
        }
    }

    let mut items: Vec<(Found, f64)> = best.into_values().collect();
    items.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then_with(|| a.0.place.osm_type.as_str().cmp(b.0.place.osm_type.as_str()))
            .then_with(|| a.0.place.osm_id.cmp(&b.0.place.osm_id))
    });
    let now = state.clock.now();
    let results = items
        .into_iter()
        .take(limit)
        .map(|(mut found, distance)| {
            // The place's distance is its distance to the route.
            found.distance_m = Some(distance);
            ApiPlace::of(&found, open_state(&found, now))
        })
        .collect();
    Ok(CorridorResponse { results })
}

async fn sample_search(
    state: &Arc<AppState>,
    point: LonLat,
    width: f64,
    category: Option<crate::category::Resolved>,
    per_sample: usize,
) -> Result<Vec<Found>, ApiError> {
    let mut search = Search::around(point).radius_m(width).limit(per_sample);
    search = match &category {
        Some(resolved) => search.tags(resolved.filter.clone()),
        None => search.layers([Layer::Poi]),
    };
    state
        .query(move |geocoder| {
            Ok(geocoder
                .search(&search)?
                .iter()
                .map(|hit| Found::from_hit(hit, None))
                .collect::<Vec<_>>())
        })
        .await
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<CorridorParams>, QueryRejection>,
) -> Result<Json<CorridorResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polyline_parsing() {
        let path = parse_polyline("49.28,-123.12 ; 49.25,-122.98;").unwrap();
        assert_eq!(path.len(), 2);
        assert!((path[0].lat - 49.28).abs() < 1e-9);
        assert!((path[0].lon + 123.12).abs() < 1e-9);
        assert!(parse_polyline("49.28").is_err());
        assert!(
            parse_polyline("49.28,-123.12").is_err(),
            "one point is not a line"
        );
        assert!(parse_polyline("49.28,-123.12;x,y").is_err());
        assert!(parse_polyline("91,-123.12;49.2,-123.1").is_err());
        assert!(parse_polyline("49.2,-181;49.2,-123.1").is_err());
        assert!(parse_polyline("").is_err());
        let many = (0..101)
            .map(|i| format!("49.{i},-123.1"))
            .collect::<Vec<_>>()
            .join(";");
        assert!(parse_polyline(&many).is_err(), "over 100 points");
    }

    #[test]
    fn a_degenerate_two_point_line_is_accepted() {
        let path = parse_polyline("49.2,-123.1;49.2,-123.1").unwrap();
        assert_eq!(path.len(), 2);
    }
}
