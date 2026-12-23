//! The raw geors routes, answered in-process.
//!
//! Same paths, same parameters, same GeoJSON: these mirror the geors server's
//! own handlers (`crates/geors-api/src/lib.rs` and `params.rs`) and call the
//! same library functions, so a client that speaks to geors needs no change
//! beyond the port. The one difference is the error body: geors answers
//! `{"error": "..."}`, this service answers
//! `{"error": {"code", "message"}}` on every route it serves.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, RawQuery, State};
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Json};
use geors::geojson::{FeatureCollection, collection};
use serde::Serialize;
use tracing::debug;

use crate::error::ApiError;
use crate::nar::MAX_DISTANCE_M;
use crate::params::{self, ContainsParams, LookupParams, PointParams, SearchParams};
use crate::state::AppState;

type GeoJson = Result<Json<FeatureCollection>, ApiError>;

/// `GET /search` and `GET /api` (the Photon-compatible alias).
pub async fn search(
    State(state): State<Arc<AppState>>,
    RawQuery(raw): RawQuery,
    params: Result<Query<SearchParams>, QueryRejection>,
) -> GeoJson {
    let Query(params) = params?;
    let out = params.output()?;
    let search = params.into_search(params::osm_tags(raw.as_deref())?)?;
    let started = Instant::now();
    let collection = state
        .query(move |geocoder| Ok(collection(&geocoder.search(&search)?, &out)))
        .await?;
    debug!(
        elapsed = ?started.elapsed(),
        results = collection.features.len(),
        "search"
    );
    Ok(Json(collection))
}

/// `GET /reverse`: what is at this point.
///
/// geors' own GeoJSON, with one foreign member added: `address_point`, the
/// civic address from the Statistics Canada register within fifty metres of
/// the query coordinate, or `null`. A GeoJSON consumer ignores what it does not
/// know, so the raw contract stays backwards compatible.
pub async fn reverse(
    State(state): State<Arc<AppState>>,
    RawQuery(raw): RawQuery,
    params: Result<Query<PointParams>, QueryRejection>,
) -> GeoJson {
    let Query(params) = params?;
    let out = params.output()?;
    let (lat, lon) = (params.lat, params.lon);
    let request = params.into_reverse(params::osm_tags(raw.as_deref())?)?;
    let mut coll = state
        .query(move |geocoder| Ok(collection(&geocoder.reverse(&request)?, &out)))
        .await?;
    let point = match (lat, lon) {
        (Some(lat), Some(lon)) => state
            .address_index()
            .and_then(|index| index.nearest(lat, lon, MAX_DISTANCE_M)),
        _ => None,
    };
    let value = serde_json::to_value(point).unwrap_or(serde_json::Value::Null);
    coll.foreign_members
        .get_or_insert_with(serde_json::Map::new)
        .insert("address_point".into(), value);
    Ok(Json(coll))
}

/// `GET /nearest`: the exact k nearest, no text.
pub async fn nearest(
    State(state): State<Arc<AppState>>,
    RawQuery(raw): RawQuery,
    params: Result<Query<PointParams>, QueryRejection>,
) -> GeoJson {
    let Query(params) = params?;
    let out = params.output()?;
    let request = params.into_nearest(params::osm_tags(raw.as_deref())?)?;
    Ok(Json(
        state
            .query(move |geocoder| Ok(collection(&geocoder.nearest(&request)?, &out)))
            .await?,
    ))
}

/// `GET /lookup`: places by OSM id or Nominatim `place_id`.
pub async fn lookup(
    State(state): State<Arc<AppState>>,
    params: Result<Query<LookupParams>, QueryRejection>,
) -> GeoJson {
    let Query(params) = params?;
    let out = params.output()?;
    let (ids, countries) = params.into_ids()?;
    Ok(Json(
        state
            .query(move |geocoder| Ok(collection(&geocoder.lookup(&ids, &countries)?, &out)))
            .await?,
    ))
}

/// `GET /contains`: administrative areas containing a point.
pub async fn contains(
    State(state): State<Arc<AppState>>,
    params: Result<Query<ContainsParams>, QueryRejection>,
) -> GeoJson {
    let Query(params) = params?;
    let out = params.output()?;
    let request = params.into_contains()?;
    Ok(Json(
        state
            .query(move |geocoder| Ok(collection(&geocoder.contains(&request)?, &out)))
            .await?,
    ))
}

#[derive(Serialize)]
pub struct PartitionStatus {
    partition: String,
    country_code: String,
    country_name: Option<String>,
    places: u32,
    layers: BTreeMap<String, u32>,
    bbox: [f64; 4],
    source: String,
    created_unix: u64,
}

#[derive(Serialize)]
pub struct StatusBody {
    /// `ok`, or `no_data` before the index has been opened.
    status: &'static str,
    version: &'static str,
    generation: Option<String>,
    loaded_unix: u64,
    partitions: Vec<PartitionStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sources: Option<serde_json::Value>,
}

/// `GET /status`: what is loaded and since when.
///
/// geors cannot start without data; the sidecar can, so this route always
/// answers and says `no_data` until the first partition is opened.
pub async fn status(State(state): State<Arc<AppState>>) -> Json<StatusBody> {
    let status = state.status();
    let partitions = status
        .as_ref()
        .map(|s| {
            s.partitions
                .iter()
                .map(|p| PartitionStatus {
                    partition: p.name.clone(),
                    country_code: p.country_code.clone(),
                    country_name: p.country_name.clone(),
                    places: p.places,
                    layers: p.layers.clone(),
                    bbox: [
                        p.bbox.min_lon,
                        p.bbox.min_lat,
                        p.bbox.max_lon,
                        p.bbox.max_lat,
                    ],
                    source: p.source.clone(),
                    created_unix: p.created_unix,
                })
                .collect()
        })
        .unwrap_or_default();
    let sources = std::fs::read(state.data_dir().join("sources.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|mut v| v.get_mut("sources").map(serde_json::Value::take));
    Json(StatusBody {
        status: if status.is_some() { "ok" } else { "no_data" },
        version: env!("CARGO_PKG_VERSION"),
        generation: status.as_ref().and_then(|s| s.generation.clone()),
        loaded_unix: status.as_ref().map(|s| s.loaded_unix).unwrap_or(0),
        partitions,
        sources,
    })
}

/// `GET /metrics`: Prometheus text, same metric names as geors.
pub async fn metrics(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        state.metrics.render(state.status().as_ref()),
    )
}
