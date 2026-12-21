//! `GET /v1/categories`: the plain-language terms this service understands and
//! the OSM tag filters each one expands to.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};

use crate::category::CatalogEntry;
use crate::error::ApiError;
use crate::state::AppState;

use super::query;

#[derive(Debug, Deserialize, Default)]
pub struct CategoryParams {}

#[derive(Debug, Serialize)]
pub struct CategoriesResponse {
    pub count: usize,
    pub categories: Vec<CatalogEntry>,
}

pub async fn run(
    state: &Arc<AppState>,
    _params: CategoryParams,
) -> Result<CategoriesResponse, ApiError> {
    let categories = state.config.categories.catalog();
    Ok(CategoriesResponse {
        count: categories.len(),
        categories,
    })
}

pub async fn handler(
    State(state): State<Arc<AppState>>,
    params: Result<Query<CategoryParams>, QueryRejection>,
) -> Result<Json<CategoriesResponse>, ApiError> {
    let params = query(params)?;
    Ok(Json(run(&state, params).await?))
}
