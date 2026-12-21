//! One place, as `/v1` reports it: plain JSON, fixed field set, `null` where
//! OSM carried no value.
//!
//! The raw geors routes keep returning GeoJSON features (§10 of the API
//! reference); this is the consumer-facing shape the composed routes promise,
//! and it is deliberately flat and complete so that a client can bind one
//! struct and never ask "was the field missing or empty?".

use chrono::{DateTime, NaiveDateTime, Utc};
use geors::{Address, Hit, OsmType, Place};
use serde::{Deserialize, Serialize};

use crate::{hours, regions};

/// A hit from the engine, with the address hierarchy already resolved.
pub struct Found {
    pub place: Place,
    pub address: Address,
    pub distance_m: Option<f64>,
    pub score: f32,
}

impl Found {
    pub fn from_hit(hit: &Hit, lang: Option<&str>) -> Self {
        Self {
            place: hit.place.clone(),
            address: hit.address(lang),
            distance_m: hit.distance_m,
            score: hit.score,
        }
    }

    /// The place's own wall-clock time, from its country and state.
    pub fn local_time(&self, now: DateTime<Utc>) -> Option<NaiveDateTime> {
        let zone = regions::zone(&self.address.country_code, self.address.state.as_deref())?;
        Some(now.with_timezone(&zone).naive_local())
    }

    pub fn country_code(&self) -> String {
        let code = if self.address.country_code.is_empty() {
            self.place.country_code.clone().unwrap_or_default()
        } else {
            self.address.country_code.clone()
        };
        code.to_ascii_lowercase()
    }

    pub fn state(&self) -> Option<&str> {
        self.address.state.as_deref()
    }
}

/// `true` / `false` / `None` per the contract: `None` when the place has no
/// hours, when they cannot be parsed, or when its timezone is unknown.
pub fn open_state(found: &Found, now: DateTime<Utc>) -> Option<bool> {
    let spec = found.place.opening_hours.as_deref()?;
    let local = found.local_time(now)?;
    hours::is_open(spec, local)
}

fn round(value: f64, decimals: i32) -> f64 {
    let f = 10f64.powi(decimals);
    (value * f).round() / f
}

/// The structured address, in the shape `/v1` promises.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiAddress {
    pub housenumber: Option<String>,
    pub street: Option<String>,
    pub unit: Option<String>,
    pub city: Option<String>,
    pub county: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub country_code: String,
}

impl ApiAddress {
    pub fn of(found: &Found) -> Self {
        Self {
            housenumber: found.place.housenumber.clone(),
            street: found.place.street.clone(),
            unit: found.place.addr_unit.clone(),
            city: found
                .address
                .city
                .clone()
                .or_else(|| found.place.city.clone()),
            county: found.address.county.clone(),
            state: found.address.state.clone(),
            postcode: found.place.postcode.clone(),
            country: found.address.country.clone(),
            country_code: found.country_code(),
        }
    }

    /// `12 Main St, Burnaby, British Columbia, V5H, Canada`, skipping what is
    /// missing. Used by `/v1/geocode`, which has no other address line.
    pub fn formatted(&self) -> String {
        let street = match (&self.housenumber, &self.street) {
            (Some(n), Some(s)) => Some(format!("{n} {s}")),
            (None, Some(s)) => Some(s.clone()),
            (Some(n), None) => Some(n.clone()),
            (None, None) => None,
        };
        let parts = [
            street,
            self.city.clone(),
            self.state.clone(),
            self.postcode.clone(),
            self.country.clone(),
        ];
        parts
            .into_iter()
            .flatten()
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The place object every `/v1` route returns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiPlace {
    pub osm_type: String,
    pub osm_id: i64,
    pub name: Option<String>,
    pub category: String,
    pub address: ApiAddress,
    pub lat: f64,
    pub lon: f64,
    pub distance_m: Option<f64>,
    pub phone: Option<String>,
    pub website: Option<String>,
    pub email: Option<String>,
    pub opening_hours: Option<String>,
    pub open_now: Option<bool>,
    pub brand: Option<String>,
    pub brand_wikidata: Option<String>,
    pub brand_wikipedia: Option<String>,
    pub operator: Option<String>,
    pub wheelchair: Option<String>,
    pub takeaway: Option<String>,
    pub delivery: Option<String>,
    pub drive_through: Option<String>,
    pub outdoor_seating: Option<String>,
    pub internet_access: Option<String>,
    pub air_conditioning: Option<String>,
    pub smoking: Option<String>,
    pub capacity: Option<String>,
    pub rooms: Option<String>,
    pub stars: Option<String>,
    pub image: Option<String>,
    pub website_menu: Option<String>,
    #[serde(rename = "ref")]
    pub ref_: Option<String>,
    pub check_date: Option<String>,
    pub level: Option<String>,
    /// `payment:*` tags as `{suffix: value}`, `null` when there are none.
    pub payment: Option<std::collections::BTreeMap<String, String>>,
    /// `diet:*` tags as `{suffix: value}`, `null` when there are none.
    pub diet: Option<std::collections::BTreeMap<String, String>>,
    pub dogs: Option<String>,
    pub reservation: Option<String>,
    pub atm: Option<String>,
    pub cuisine: Option<String>,
    pub wikidata: Option<String>,
    pub wikipedia: Option<String>,
}

impl ApiPlace {
    pub fn of(found: &Found, open_now: Option<bool>) -> Self {
        let p = &found.place;
        Self {
            osm_type: p.osm_type.as_str().to_string(),
            osm_id: p.osm_id,
            name: p.name.clone(),
            category: format!("{}:{}", p.osm_key, p.osm_value),
            address: ApiAddress::of(found),
            lat: p.center.lat,
            lon: p.center.lon,
            distance_m: found.distance_m.map(|d| round(d, 1)),
            phone: p.phone.clone(),
            website: p.website.clone(),
            email: p.email.clone(),
            opening_hours: p.opening_hours.clone(),
            open_now,
            brand: p.brand.clone(),
            brand_wikidata: p.brand_wikidata.clone(),
            brand_wikipedia: p.brand_wikipedia.clone(),
            operator: p.operator.clone(),
            wheelchair: p.wheelchair.clone(),
            takeaway: p.takeaway.clone(),
            delivery: p.delivery.clone(),
            drive_through: p.drive_through.clone(),
            outdoor_seating: p.outdoor_seating.clone(),
            internet_access: p.internet_access.clone(),
            air_conditioning: p.air_conditioning.clone(),
            smoking: p.smoking.clone(),
            capacity: p.capacity.clone(),
            rooms: p.rooms.clone(),
            stars: p.stars.clone(),
            image: p.image.clone(),
            website_menu: p.website_menu.clone(),
            ref_: p.ref_.clone(),
            check_date: p.check_date.clone(),
            level: p.level.clone(),
            payment: (!p.payment.is_empty()).then(|| p.payment.clone()),
            diet: (!p.diet.is_empty()).then(|| p.diet.clone()),
            dogs: p.dogs.clone(),
            reservation: p.reservation.clone(),
            atm: p.atm.clone(),
            cuisine: p.cuisine.clone(),
            wikidata: p.wikidata.clone(),
            wikipedia: p.wikipedia.clone(),
        }
    }
}

/// The `/v1/geocode` result: a place's address lines plus the ranking numbers,
/// without the contact card.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeocodeResult {
    pub formatted_address: String,
    pub housenumber: Option<String>,
    pub street: Option<String>,
    pub city: Option<String>,
    pub county: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub country_code: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub importance: f64,
    pub score: f64,
    pub osm_type: String,
    pub osm_id: i64,
}

impl GeocodeResult {
    pub fn of(found: &Found) -> Self {
        let address = ApiAddress::of(found);
        Self {
            formatted_address: address.formatted(),
            housenumber: address.housenumber,
            street: address.street,
            city: address.city,
            county: address.county,
            state: address.state,
            postcode: address.postcode,
            country: address.country,
            country_code: address.country_code,
            lat: found.place.center.lat,
            lon: found.place.center.lon,
            kind: found.place.layer.as_str().to_string(),
            importance: round(found.place.importance as f64, 3),
            score: round(found.score as f64, 4),
            osm_type: found.place.osm_type.as_str().to_string(),
            osm_id: found.place.osm_id,
        }
    }
}

/// Parse `/v1/place/{osm_type}/{osm_id}`'s type segment.
pub fn osm_type_arg(text: &str) -> Option<OsmType> {
    match text.trim().to_ascii_lowercase().as_str() {
        "n" | "node" => Some(OsmType::Node),
        "w" | "way" => Some(OsmType::Way),
        "r" | "relation" => Some(OsmType::Relation),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use geors::Layer;
    use std::collections::BTreeMap;

    /// A place for tests: `category` is `osm_key:osm_value`, `distance` in
    /// metres, importance taken from the id so ordering is predictable.
    pub fn found(id: i64, category: &str, distance: f64) -> Found {
        let (key, value) = category.split_once(':').unwrap_or(("amenity", category));
        Found {
            place: Place {
                osm_id: id,
                osm_key: key.to_string(),
                osm_value: value.to_string(),
                layer: Layer::Poi,
                name: Some(format!("Place {id}")),
                importance: id as f32,
                center: geors::LonLat::new(-123.0, 49.0),
                ..Place::default()
            },
            address: Address {
                city: Some("Vancouver".into()),
                state: Some("British Columbia".into()),
                country: Some("Canada".into()),
                country_code: "ca".into(),
                ..Address::default()
            },
            distance_m: Some(distance),
            score: 1.0,
        }
    }

    #[test]
    fn plain_place_shape() {
        let mut f = found(42, "amenity:pharmacy", 213.44);
        f.place.housenumber = Some("12".into());
        f.place.street = Some("Main St".into());
        f.place.opening_hours = Some("24/7".into());
        f.place.payment.insert("cash".into(), "yes".into());
        let json = serde_json::to_value(ApiPlace::of(&f, Some(true))).unwrap();
        assert_eq!(json["osm_type"], "N");
        assert_eq!(json["osm_id"], 42);
        assert_eq!(json["category"], "amenity:pharmacy");
        assert_eq!(json["distance_m"], 213.4);
        assert_eq!(json["open_now"], true);
        assert_eq!(json["address"]["street"], "Main St");
        assert_eq!(json["address"]["city"], "Vancouver");
        assert_eq!(json["address"]["state"], "British Columbia");
        assert_eq!(json["address"]["country_code"], "ca");
        assert_eq!(json["address"]["county"], serde_json::Value::Null);
        assert_eq!(json["phone"], serde_json::Value::Null);
        assert_eq!(json["payment"]["cash"], "yes");
        assert_eq!(json["diet"], serde_json::Value::Null);
        assert_eq!(json["ref"], serde_json::Value::Null);
        // The example's optional `status` string is not a field: `open_now`
        // carries the tri-state on its own.
        assert!(json.get("status").is_none());
    }

    #[test]
    fn formatted_address_skips_gaps() {
        let mut f = found(1, "amenity:cafe", 0.0);
        f.place.housenumber = Some("12".into());
        f.place.street = Some("Main St".into());
        f.place.postcode = Some("V5H".into());
        f.address.city = Some("Burnaby".into());
        assert_eq!(
            ApiAddress::of(&f).formatted(),
            "12 Main St, Burnaby, British Columbia, V5H, Canada"
        );
        f.place.housenumber = None;
        f.place.street = None;
        assert_eq!(
            ApiAddress::of(&f).formatted(),
            "Burnaby, British Columbia, V5H, Canada"
        );
        let mut bare = found(2, "amenity:cafe", 0.0);
        bare.address = Address::default();
        bare.place.city = Some("Nowhere".into());
        assert_eq!(ApiAddress::of(&bare).formatted(), "Nowhere");
    }

    #[test]
    fn open_state_is_tri_state() {
        let mut f = found(1, "amenity:pharmacy", 0.0);
        // 2026-06-15T20:00Z is 13:00 in Vancouver (PDT, Monday).
        let now: DateTime<Utc> = "2026-06-15T20:00:00Z".parse().unwrap();
        f.place.opening_hours = Some("Mo-Fr 09:00-17:00".into());
        assert_eq!(open_state(&f, now), Some(true));
        f.place.opening_hours = Some("Mo-Fr 18:00-20:00".into());
        assert_eq!(open_state(&f, now), Some(false));
        f.place.opening_hours = Some("sunrise-sunset".into());
        assert_eq!(open_state(&f, now), None);
        f.place.opening_hours = None;
        assert_eq!(open_state(&f, now), None);
        // Unknown timezone: no guess.
        f.place.opening_hours = Some("24/7".into());
        f.address.country_code = "zz".into();
        f.address.state = Some("Atlantis".into());
        assert_eq!(open_state(&f, now), None);
        // A state name the table knows is trusted even when the country code
        // does not resolve: the name is the stronger signal.
        f.address.state = Some("British Columbia".into());
        assert_eq!(open_state(&f, now), Some(true));
        // The same instant in a different zone flips the answer.
        f.address.country_code = "gb".into();
        f.address.state = None;
        f.place.opening_hours = Some("Mo-Fr 09:00-17:00".into());
        assert_eq!(open_state(&f, now), Some(false), "21:00 in London");
    }

    #[test]
    fn geocode_result_numbers() {
        let f = found(7, "amenity:cafe", 0.0);
        let r = GeocodeResult::of(&f);
        assert_eq!(r.kind, "poi");
        assert_eq!(r.importance, 7.0);
        assert_eq!(r.osm_type, "N");
        assert!(r.formatted_address.contains("Vancouver"));
    }

    #[test]
    fn payment_maps_are_owned_copies() {
        let mut f = found(1, "amenity:cafe", 0.0);
        let mut map = BTreeMap::new();
        map.insert("cash".to_string(), "no".to_string());
        f.place.payment = map;
        assert_eq!(
            ApiPlace::of(&f, None).payment.unwrap().get("cash"),
            Some(&"no".to_string())
        );
    }

    #[test]
    fn osm_type_argument() {
        assert_eq!(osm_type_arg("N"), Some(OsmType::Node));
        assert_eq!(osm_type_arg("w"), Some(OsmType::Way));
        assert_eq!(osm_type_arg("relation"), Some(OsmType::Relation));
        assert_eq!(osm_type_arg("node"), Some(OsmType::Node));
        assert_eq!(osm_type_arg("X"), None);
        assert_eq!(osm_type_arg(""), None);
    }
}
