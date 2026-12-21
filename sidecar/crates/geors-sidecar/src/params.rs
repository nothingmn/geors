//! Query-string parameters, parsed once here and turned into library requests.
//!
//! The raw geors routes keep geors' own HTTP policy exactly (default limit 10,
//! maximum 50, reverse radius 1000 m, any radius up to 500 km) so that they
//! answer what the geors server answers. `/v1` applies the tighter policy in
//! `config.rs`.
//!
//! Domain rules — coordinates in range, a radius needs a point, area-only
//! layers for `/contains` — live in the `geors` request builders, which report
//! them as `InvalidRequest` and become 400s.

use geors::geojson::Output;
use geors::{BBox, Contains, Layer, LonLat, Nearest, PlaceRef, Reverse, Search, TagFilter};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::ApiError;

/// geors' own HTTP policy, unchanged.
pub const RAW_DEFAULT_LIMIT: usize = 10;
pub const RAW_MAX_LIMIT: usize = 50;
pub const RAW_REVERSE_RADIUS_M: f64 = 1_000.0;
pub const RAW_MAX_RADIUS_M: f64 = 500_000.0;

// ------------------------------------------------------------- shared bits

/// `lat` and `lon` together, or neither. Range checks happen in the library.
pub fn point(lat: Option<f64>, lon: Option<f64>) -> Result<Option<LonLat>, ApiError> {
    match (lat, lon) {
        (None, None) => Ok(None),
        (Some(lat), Some(lon)) => Ok(Some(LonLat::new(lon, lat))),
        _ => Err(ApiError::bad_request(
            "'lat' and 'lon' must be given together",
        )),
    }
}

pub fn required_point(lat: Option<f64>, lon: Option<f64>) -> Result<LonLat, ApiError> {
    point(lat, lon)?.ok_or_else(|| ApiError::bad_request("'lat' and 'lon' are required"))
}

/// A limit between 1 and `max`.
pub fn limit(value: Option<usize>, default: usize, max: usize) -> Result<usize, ApiError> {
    match value.unwrap_or(default) {
        0 => Err(ApiError::bad_request("'limit' must be at least 1")),
        n if n > max => Err(ApiError::bad_request(format!(
            "'limit' must be at most {max}"
        ))),
        n => Ok(n),
    }
}

/// A positive radius, at most `max` metres.
pub fn radius(value: Option<f64>, max: f64) -> Result<Option<f64>, ApiError> {
    match value {
        Some(r) if !r.is_finite() || r <= 0.0 => Err(ApiError::bad_request(
            "'radius' must be a positive number of metres",
        )),
        Some(r) if r > max => Err(ApiError::bad_request(format!(
            "'radius' must be at most {max} metres"
        ))),
        r => Ok(r),
    }
}

pub fn comma_list(value: &Option<String>) -> impl Iterator<Item = &str> {
    value
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn layers(value: &Option<String>) -> Result<Vec<Layer>, ApiError> {
    comma_list(value)
        .map(|s| s.parse::<Layer>().map_err(ApiError::bad_request))
        .collect()
}

pub fn countries(value: &Option<String>) -> Vec<&str> {
    comma_list(value).collect()
}

/// `lang` and `geometry` as the geors GeoJSON output options.
pub fn output(lang: &Option<String>, geometry: &Option<String>) -> Result<Output, ApiError> {
    let full_geometry = match geometry.as_deref().map(str::trim) {
        None | Some("") | Some("point") => false,
        Some("full") => true,
        Some(other) => {
            return Err(ApiError::bad_request(format!(
                "invalid geometry '{other}' (expected 'point' or 'full')"
            )));
        }
    };
    Ok(Output {
        lang: lang.clone().filter(|l| !l.trim().is_empty()),
        full_geometry,
    })
}

/// `osm_tag` filters from the raw query string: repeated (Photon style,
/// `osm_tag=amenity:cafe&osm_tag=!amenity:parking`) or comma-separated.
pub fn osm_tags(raw: Option<&str>) -> Result<TagFilter, ApiError> {
    let values: Vec<String> = form_urlencoded::parse(raw.unwrap_or("").as_bytes())
        .filter(|(k, _)| k == "osm_tag")
        .flat_map(|(_, v)| v.split(',').map(str::to_string).collect::<Vec<_>>())
        .collect();
    TagFilter::parse(values.iter().map(String::as_str)).map_err(ApiError::bad_request)
}

/// Parameters carried as a JSON object (`/v1/batch`) into the same shape the
/// query string produces: every scalar becomes a string, so one set of
/// `Deserialize` structs serves both routes and a client may send `5` or
/// `"5"`.
pub fn from_json<T: DeserializeOwned>(value: &Value) -> Result<T, ApiError> {
    let object = value
        .as_object()
        .ok_or_else(|| ApiError::bad_request("'params' must be an object"))?;
    let mut query = form_urlencoded::Serializer::new(String::new());
    for (key, value) in object {
        let text = match value {
            Value::Null => continue,
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Array(items) => items
                .iter()
                .filter_map(|item| match item {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    Value::Bool(b) => Some(b.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(","),
            Value::Object(_) => {
                return Err(ApiError::bad_request(format!(
                    "parameter '{key}' must be a string, a number, a boolean or a list"
                )));
            }
        };
        query.append_pair(key, &text);
    }
    let query = query.finish();
    let parsed = serde_urlencoded::from_str::<T>(&query)
        .map_err(|e| ApiError::bad_request(format!("invalid params: {e}")))?;
    Ok(parsed)
}

// ------------------------------------------------------------- raw requests

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    pub q: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius: Option<f64>,
    pub bbox: Option<String>,
    pub country: Option<String>,
    pub limit: Option<usize>,
    pub layers: Option<String>,
    pub lang: Option<String>,
    pub autocomplete: Option<bool>,
    pub geometry: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PointParams {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius: Option<f64>,
    pub limit: Option<usize>,
    pub layers: Option<String>,
    pub country: Option<String>,
    pub lang: Option<String>,
    pub geometry: Option<String>,
}

/// `/contains`: which administrative areas contain a point.
#[derive(Debug, Deserialize)]
pub struct ContainsParams {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub layers: Option<String>,
    pub country: Option<String>,
    pub lang: Option<String>,
    pub geometry: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LookupParams {
    pub osm_ids: Option<String>,
    pub country: Option<String>,
    pub lang: Option<String>,
    pub geometry: Option<String>,
}

impl SearchParams {
    pub fn output(&self) -> Result<Output, ApiError> {
        output(&self.lang, &self.geometry)
    }

    pub fn into_search(self, tags: TagFilter) -> Result<Search, ApiError> {
        let focus = point(self.lat, self.lon)?;
        let bbox = self
            .bbox
            .as_deref()
            .filter(|b| !b.trim().is_empty())
            .map(BBox::parse)
            .transpose()
            .map_err(ApiError::bad_request)?;
        let query = self.q.as_deref().filter(|q| !q.trim().is_empty());
        let mut search = match (query, focus, bbox) {
            (Some(q), _, _) => Search::text(q),
            (None, Some(p), _) => Search::around(p),
            (None, None, Some(b)) => Search::within(b),
            (None, None, None) => {
                return Err(ApiError::bad_request(
                    "provide a query 'q', a location ('lat'/'lon'), or a 'bbox'",
                ));
            }
        };
        if let Some(p) = focus {
            search = search.near(p);
        }
        if let Some(r) = radius(self.radius, RAW_MAX_RADIUS_M)? {
            if focus.is_none() {
                return Err(ApiError::bad_request("'radius' requires 'lat' and 'lon'"));
            }
            search = search.radius_m(r);
        }
        if let Some(b) = bbox {
            search = search.bbox(b);
        }
        Ok(search
            .countries(countries(&self.country))
            .layers(layers(&self.layers)?)
            .limit(limit(self.limit, RAW_DEFAULT_LIMIT, RAW_MAX_LIMIT)?)
            .autocomplete(self.autocomplete.unwrap_or(true))
            .tags(tags))
    }
}

impl PointParams {
    pub fn output(&self) -> Result<Output, ApiError> {
        output(&self.lang, &self.geometry)
    }

    /// `/reverse`: what is at this point; one result within the radius
    /// unless told otherwise, among address-like layers.
    pub fn into_reverse(self, tags: TagFilter) -> Result<Reverse, ApiError> {
        Ok(Reverse::at(required_point(self.lat, self.lon)?)
            .radius_m(radius(self.radius, RAW_MAX_RADIUS_M)?.unwrap_or(RAW_REVERSE_RADIUS_M))
            .layers(layers(&self.layers)?)
            .countries(countries(&self.country))
            .limit(limit(self.limit, 1, RAW_MAX_LIMIT)?)
            .tags(tags))
    }

    /// `/nearest`: no default radius and no default layer filter.
    pub fn into_nearest(self, tags: TagFilter) -> Result<Nearest, ApiError> {
        let mut nearest = Nearest::to(required_point(self.lat, self.lon)?)
            .layers(layers(&self.layers)?)
            .countries(countries(&self.country))
            .limit(limit(self.limit, 5, RAW_MAX_LIMIT)?)
            .tags(tags);
        if let Some(r) = radius(self.radius, RAW_MAX_RADIUS_M)? {
            nearest = nearest.max_distance_m(r);
        }
        Ok(nearest)
    }
}

impl ContainsParams {
    pub fn output(&self) -> Result<Output, ApiError> {
        output(&self.lang, &self.geometry)
    }

    pub fn into_contains(self) -> Result<Contains, ApiError> {
        Ok(Contains::at(required_point(self.lat, self.lon)?)
            .layers(layers(&self.layers)?)
            .countries(countries(&self.country)))
    }
}

impl LookupParams {
    pub fn output(&self) -> Result<Output, ApiError> {
        output(&self.lang, &self.geometry)
    }

    /// `osm_ids=N123,W456,R789` (OSM ids) and `P123` (Nominatim `place_id`).
    pub fn into_ids(self) -> Result<(Vec<PlaceRef>, Vec<String>), ApiError> {
        let ids: Vec<PlaceRef> = comma_list(&self.osm_ids)
            .map(|s| s.parse().map_err(ApiError::bad_request))
            .collect::<Result<_, _>>()?;
        if ids.is_empty() {
            return Err(ApiError::bad_request(
                "'osm_ids' is required, e.g. osm_ids=N123,W456",
            ));
        }
        if ids.len() > RAW_MAX_LIMIT {
            return Err(ApiError::bad_request(format!(
                "at most {RAW_MAX_LIMIT} ids per request"
            )));
        }
        let countries = countries(&self.country)
            .into_iter()
            .map(String::from)
            .collect();
        Ok((ids, countries))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(q: &str) -> Result<Search, ApiError> {
        let p: SearchParams = serde_urlencoded::from_str(q).unwrap();
        p.into_search(TagFilter::default())
    }

    #[test]
    fn raw_http_policy_matches_geors() {
        assert!(search("q=vaduz").is_ok());
        assert!(search("").is_err());
        assert!(search("q=x&lat=47").is_err());
        assert!(search("q=x&limit=1000").is_err());
        assert!(search("q=x&layers=city,planet").is_err());
        assert!(search("q=x&lat=47.1&lon=9.5&radius=600000").is_err());
        assert!(search("q=x&lat=47.1&lon=9.5&radius=-1").is_err());
        assert!(search("lat=47.1&lon=9.5&radius=500&country=li,AT&layers=house,street").is_ok());
    }

    #[test]
    fn osm_tag_values() {
        let f = osm_tags(Some(
            "q=x&osm_tag=amenity:cafe&osm_tag=!amenity:parking,shop",
        ))
        .unwrap();
        assert!(f.matches("amenity", "cafe") && f.matches("shop", "bakery"));
        assert!(!f.matches("amenity", "parking") && !f.matches("highway", "primary"));
        assert!(osm_tags(Some("q=x")).unwrap().is_empty());
        assert!(osm_tags(Some("osm_tag=%3A")).is_err());
    }

    #[test]
    fn lookup_ids() {
        let parse = |q: &str| {
            let p: LookupParams = serde_urlencoded::from_str(q).unwrap();
            p.into_ids()
        };
        let (ids, _) = parse("osm_ids=N1,w22,R333,P44").unwrap();
        assert_eq!(
            ids,
            vec![
                PlaceRef::Osm(geors::OsmType::Node, 1),
                PlaceRef::Osm(geors::OsmType::Way, 22),
                PlaceRef::Osm(geors::OsmType::Relation, 333),
                PlaceRef::Nominatim(44),
            ]
        );
        assert!(parse("osm_ids=é1").is_err());
        assert!(parse("osm_ids=X1").is_err());
        assert!(parse("osm_ids=Nabc").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn json_params_reach_the_same_parser() {
        #[derive(Debug, Deserialize)]
        struct P {
            lat: Option<f64>,
            limit: Option<usize>,
            open_now: Option<bool>,
            category: Option<String>,
        }
        let p: P = from_json(&serde_json::json!({
            "lat": 49.2, "limit": "5", "open_now": true, "category": "coffee"
        }))
        .unwrap();
        assert_eq!(p.lat, Some(49.2));
        assert_eq!(p.limit, Some(5));
        assert_eq!(p.open_now, Some(true));
        assert_eq!(p.category.as_deref(), Some("coffee"));

        // Nulls are absent, not errors.
        let p: P = from_json(&serde_json::json!({"lat": null, "limit": null})).unwrap();
        assert!(p.lat.is_none());
        assert!(from_json::<P>(&serde_json::json!({"lat": {"a": 1}})).is_err());
        assert!(from_json::<P>(&serde_json::json!("nope")).is_err());
        assert!(from_json::<P>(&serde_json::json!({"limit": "abc"})).is_err());
    }

    #[test]
    fn output_options() {
        assert!(!output(&None, &None).unwrap().full_geometry);
        assert!(output(&None, &Some("full".into())).unwrap().full_geometry);
        assert!(
            output(&Some("de".into()), &Some("point".into()))
                .unwrap()
                .lang
                .is_some()
        );
        assert!(output(&None, &Some("lines".into())).is_err());
    }
}
