//! `POST /v1/batch`: several composed operations in one round trip, answered in
//! request order, each item either a result or its own error.
//!
//! Bounded concurrency: at most `GEORS_BATCH_CONCURRENCY` (8) engine calls are
//! in flight at once, enforced by the shared permit gate in `AppState`, so a
//! fifty-item batch cannot swamp the index — and a slow item does not fail the
//! batch, it fails itself.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::error::ApiError;
use crate::params;
use crate::state::AppState;

use super::place::PlaceParams;
use super::{geocode, nearby, place, reverse};

#[derive(Debug, Deserialize)]
pub struct BatchBody {
    pub requests: Vec<BatchItem>,
}

#[derive(Debug, Deserialize)]
pub struct BatchItem {
    /// `geocode`, `reverse`, `detail` or `nearby`.
    pub op: String,
    /// The same parameters the matching `GET` route takes, as JSON.
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, serde::Serialize)]
pub struct BatchResponse {
    pub results: Vec<Value>,
}

/// One item's outcome, in the contract's union shape.
fn ok(value: Value) -> Value {
    json!({ "ok": true, "result": value })
}

fn failed(error: &ApiError) -> Value {
    json!({ "ok": false, "error": error.body() })
}

pub async fn run(state: &Arc<AppState>, body: BatchBody) -> Result<BatchResponse, ApiError> {
    if body.requests.is_empty() {
        return Err(ApiError::bad_request("'requests' must not be empty"));
    }
    if body.requests.len() > state.config.batch_max {
        return Err(ApiError::bad_request(format!(
            "at most {} requests per batch",
            state.config.batch_max
        )));
    }
    let mut results: Vec<Option<Value>> = vec![None; body.requests.len()];
    let mut tasks = JoinSet::new();
    for (index, item) in body.requests.into_iter().enumerate() {
        let state = state.clone();
        tasks.spawn(async move { (index, dispatch(&state, item).await) });
    }
    while let Some(joined) = tasks.join_next().await {
        let (index, outcome) =
            joined.map_err(|e| ApiError::upstream(format!("a batch item failed to run: {e}")))?;
        results[index] = Some(match outcome {
            Ok(value) => ok(value),
            Err(error) => failed(&error),
        });
    }
    Ok(BatchResponse {
        results: results
            .into_iter()
            .map(|slot| slot.unwrap_or_else(|| json!({"ok": false, "error": {"code": "upstream_error", "message": "item was never run"}})))
            .collect(),
    })
}

async fn dispatch(state: &Arc<AppState>, item: BatchItem) -> Result<Value, ApiError> {
    let value = match item.op.trim().to_ascii_lowercase().as_str() {
        "geocode" => {
            let params: geocode::GeocodeParams = params::from_json(&item.params)?;
            to_value(geocode::run(state, params).await?)?
        }
        "reverse" => {
            let params: reverse::ReverseParams = params::from_json(&item.params)?;
            to_value(reverse::run(state, params).await?)?
        }
        "nearby" => {
            let params: nearby::NearbyParams = params::from_json(&item.params)?;
            to_value(nearby::run(state, params).await?)?
        }
        "detail" => {
            let params: PlaceParams = params::from_json(&item.params)?;
            let osm_type = params
                .osm_type
                .ok_or_else(|| ApiError::bad_request("'osm_type' is required for 'detail'"))?;
            let osm_id = params
                .osm_id
                .ok_or_else(|| ApiError::bad_request("'osm_id' is required for 'detail'"))?;
            to_value(place::run(state, &osm_type, osm_id).await?)?
        }
        other => {
            return Err(ApiError::bad_request(format!(
                "unknown op '{other}' (expected geocode, reverse, detail or nearby)"
            )));
        }
    };
    Ok(value)
}

fn to_value<T: serde::Serialize>(value: T) -> Result<Value, ApiError> {
    serde_json::to_value(value)
        .map_err(|e| ApiError::upstream(format!("could not serialize a result: {e}")))
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    body: Result<Json<BatchBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<BatchResponse>, ApiError> {
    let Json(body) = body.map_err(|e| ApiError::bad_request(e.body_text()))?;
    Ok(Json(run(&state, body).await?))
}
