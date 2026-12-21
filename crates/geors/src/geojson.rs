//! Results as GeoJSON (feature `geojson`), in the format of the HTTP API
//! (Photon-compatible properties).
//!
//! ```no_run
//! # use geors::{Geocoder, GeocoderConfig, Search};
//! # let geocoder = Geocoder::open("data", GeocoderConfig::default())?;
//! use geors::geojson::{Output, collection};
//!
//! let hits = geocoder.search(&Search::text("Vaduz"))?;
//! let json = serde_json::to_string(&collection(&hits, &Output::default())).unwrap();
//! # Ok::<(), geors::Error>(())
//! ```

pub use ::geojson::{Feature, FeatureCollection};
use ::geojson::{Geometry, GeometryValue, JsonObject, JsonValue, Position};
use serde_json::json;

use crate::{Hit, LonLat, Shape};

/// Output options.
#[derive(Debug, Clone, Default)]
pub struct Output {
    /// Language for names and the address (`"de"`); falls back to the
    /// default name.
    pub lang: Option<String>,
    /// Lines and polygons instead of the centre point (which then moves to
    /// the `center` property).
    pub full_geometry: bool,
}

fn round(v: f64, decimals: i32) -> f64 {
    let f = 10f64.powi(decimals);
    (v * f).round() / f
}

fn pos(p: &LonLat) -> Position {
    Position::from([round(p.lon, 7), round(p.lat, 7)])
}

fn put(props: &mut JsonObject, key: &str, value: Option<impl Into<JsonValue>>) {
    if let Some(v) = value {
        props.insert(key.to_string(), v.into());
    }
}

fn geometry(shape: Shape) -> Geometry {
    let line = |l: &[LonLat]| l.iter().map(pos).collect::<Vec<_>>();
    let poly = |rings: &[Vec<LonLat>]| rings.iter().map(|r| line(r)).collect::<Vec<_>>();
    Geometry::new(match shape {
        Shape::Point(p) => GeometryValue::new_point(pos(&p)),
        Shape::Lines(lines) if lines.len() == 1 => GeometryValue::new_line_string(line(&lines[0])),
        Shape::Lines(lines) => GeometryValue::new_multi_line_string(lines.iter().map(|l| line(l))),
        Shape::Polygons(polys) if polys.len() == 1 => GeometryValue::new_polygon(poly(&polys[0])),
        Shape::Polygons(polys) => GeometryValue::new_multi_polygon(polys.iter().map(|p| poly(p))),
    })
}

/// One result as a GeoJSON feature.
pub fn feature(hit: &Hit, out: &Output) -> Feature {
    let lang = out.lang.as_deref();
    let p = &hit.place;
    let addr = hit.address(lang);
    let mut props = JsonObject::new();
    put(&mut props, "name", p.localized_name(lang));
    put(&mut props, "housenumber", p.housenumber.as_deref());
    put(&mut props, "street", p.street.as_deref());
    put(&mut props, "postcode", p.postcode.as_deref());
    put(&mut props, "district", addr.district);
    put(&mut props, "city", addr.city);
    put(&mut props, "county", addr.county);
    put(&mut props, "state", addr.state);
    put(&mut props, "country", addr.country);
    props.insert("countrycode".into(), addr.country_code.into());
    props.insert("type".into(), p.layer.as_str().into());
    props.insert("osm_type".into(), p.osm_type.as_str().into());
    props.insert("osm_id".into(), p.osm_id.into());
    props.insert("osm_key".into(), p.osm_key.clone().into());
    props.insert("osm_value".into(), p.osm_value.clone().into());
    if let Some(e) = &p.extent {
        // [min_lon, min_lat, max_lon, max_lat]
        props.insert(
            "extent".into(),
            json!([e.min_lon, e.min_lat, e.max_lon, e.max_lat]),
        );
    }
    put(&mut props, "distance", hit.distance_m.map(|d| round(d, 1)));
    props.insert("score".into(), round(hit.score as f64, 4).into());
    props.insert("importance".into(), round(p.importance as f64, 3).into());

    // Contact and detail tags: present only where the source tag exists.
    put(&mut props, "phone", p.phone.as_deref());
    put(&mut props, "website", p.website.as_deref());
    put(&mut props, "email", p.email.as_deref());
    put(&mut props, "opening_hours", p.opening_hours.as_deref());
    put(&mut props, "brand", p.brand.as_deref());
    put(&mut props, "brand_wikidata", p.brand_wikidata.as_deref());
    put(&mut props, "brand_wikipedia", p.brand_wikipedia.as_deref());
    put(&mut props, "operator", p.operator.as_deref());
    put(&mut props, "wikidata", p.wikidata.as_deref());
    put(&mut props, "wikipedia", p.wikipedia.as_deref());
    put(&mut props, "cuisine", p.cuisine.as_deref());
    put(&mut props, "wheelchair", p.wheelchair.as_deref());
    put(&mut props, "takeaway", p.takeaway.as_deref());
    put(&mut props, "delivery", p.delivery.as_deref());
    put(&mut props, "drive_through", p.drive_through.as_deref());
    put(&mut props, "outdoor_seating", p.outdoor_seating.as_deref());
    put(&mut props, "internet_access", p.internet_access.as_deref());
    put(
        &mut props,
        "air_conditioning",
        p.air_conditioning.as_deref(),
    );
    put(&mut props, "smoking", p.smoking.as_deref());
    put(&mut props, "capacity", p.capacity.as_deref());
    put(&mut props, "rooms", p.rooms.as_deref());
    put(&mut props, "stars", p.stars.as_deref());
    put(&mut props, "image", p.image.as_deref());
    put(&mut props, "website_menu", p.website_menu.as_deref());
    put(&mut props, "ref", p.ref_.as_deref());
    put(&mut props, "check_date", p.check_date.as_deref());
    put(&mut props, "level", p.level.as_deref());
    put(&mut props, "addr_unit", p.addr_unit.as_deref());
    put(&mut props, "dogs", p.dogs.as_deref());
    put(&mut props, "reservation", p.reservation.as_deref());
    put(&mut props, "atm", p.atm.as_deref());
    // `payment:*` and `diet:*` as objects of suffix -> value.
    if !p.payment.is_empty() {
        props.insert("payment".into(), json!(p.payment));
    }
    if !p.diet.is_empty() {
        props.insert("diet".into(), json!(p.diet));
    }

    let geometry = if out.full_geometry {
        props.insert(
            "center".into(),
            json!([round(p.center.lon, 7), round(p.center.lat, 7)]),
        );
        geometry(hit.shape())
    } else {
        geometry(Shape::Point(p.center))
    };
    Feature {
        geometry: Some(geometry),
        properties: Some(props),
        ..Default::default()
    }
}

/// Results as a feature collection.
pub fn collection(hits: &[Hit], out: &Output) -> FeatureCollection {
    FeatureCollection {
        features: hits.iter().map(|h| feature(h, out)).collect(),
        ..Default::default()
    }
}
