//! Compact binary encoding of [`Place`] documents (postcard, varints).
//!
//! Two variants share one layout:
//! - **stored** (`docs.bin`): fields kept in the fixed-size record (centre,
//!   importance, layer) are omitted, `(osm_key, osm_value)` is an index into
//!   the partition's tag table, and the country code is only stored when it
//!   differs from the partition's.
//! - **full** (import spill files): self-contained.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::geom::{BBox, LonLat, from_e7, to_e7};
use crate::layer::Layer;
use crate::model::{OsmType, Place};

#[derive(Serialize, Deserialize)]
struct Core {
    osm_type: u8,
    osm_id: i64,
    name: Option<String>,
    names: Vec<(String, String)>,
    alt_names: Vec<String>,
    housenumber: Option<String>,
    street: Option<String>,
    postcode: Option<String>,
    city: Option<String>,
    parents: Vec<u32>,
    country_code: Option<String>,
    extent: Option<[i32; 4]>,
    merged_ids: Vec<i64>,
    // Contact and detail tags. `default` keeps the struct decodable from a
    // format that can leave fields out; postcard is positional, which is why
    // adding these needs the `FORMAT_VERSION` bump.
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    website: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    opening_hours: Option<String>,
    #[serde(default)]
    brand: Option<String>,
    #[serde(default)]
    brand_wikidata: Option<String>,
    #[serde(default)]
    brand_wikipedia: Option<String>,
    #[serde(default)]
    operator: Option<String>,
    #[serde(default)]
    wikidata: Option<String>,
    #[serde(default)]
    wikipedia: Option<String>,
    #[serde(default)]
    cuisine: Option<String>,
    #[serde(default)]
    wheelchair: Option<String>,
    #[serde(default)]
    takeaway: Option<String>,
    #[serde(default)]
    delivery: Option<String>,
    #[serde(default)]
    drive_through: Option<String>,
    #[serde(default)]
    outdoor_seating: Option<String>,
    #[serde(default)]
    internet_access: Option<String>,
    #[serde(default)]
    air_conditioning: Option<String>,
    #[serde(default)]
    smoking: Option<String>,
    #[serde(default)]
    capacity: Option<String>,
    #[serde(default)]
    rooms: Option<String>,
    #[serde(default)]
    stars: Option<String>,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    website_menu: Option<String>,
    #[serde(default)]
    ref_: Option<String>,
    #[serde(default)]
    check_date: Option<String>,
    #[serde(default)]
    level: Option<String>,
    #[serde(default)]
    addr_unit: Option<String>,
    #[serde(default)]
    payment: BTreeMap<String, String>,
    #[serde(default)]
    diet: BTreeMap<String, String>,
    #[serde(default)]
    dogs: Option<String>,
    #[serde(default)]
    reservation: Option<String>,
    #[serde(default)]
    atm: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    tag: u32,
    core: Core,
}

#[derive(Serialize, Deserialize)]
struct Full {
    osm_key: String,
    osm_value: String,
    layer: u8,
    importance: f32,
    lon: f64,
    lat: f64,
    core: Core,
    nominatim_id: Option<i64>,
}

#[derive(Debug, thiserror::Error)]
pub enum DocError {
    #[error("invalid document encoding: {0}")]
    Postcard(#[from] postcard::Error),
    #[error("invalid document: {0}")]
    Invalid(&'static str),
}

fn osm_type_code(t: OsmType) -> u8 {
    match t {
        OsmType::Node => 0,
        OsmType::Way => 1,
        OsmType::Relation => 2,
    }
}

fn osm_type_from(c: u8) -> Result<OsmType, DocError> {
    Ok(match c {
        0 => OsmType::Node,
        1 => OsmType::Way,
        2 => OsmType::Relation,
        _ => return Err(DocError::Invalid("osm type")),
    })
}

fn core_of(p: &Place, implied_cc: Option<&str>) -> Core {
    let cc = p
        .country_code
        .clone()
        .filter(|c| Some(c.as_str()) != implied_cc);
    Core {
        osm_type: osm_type_code(p.osm_type),
        osm_id: p.osm_id,
        name: p.name.clone(),
        names: p
            .names
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        alt_names: p.alt_names.clone(),
        housenumber: p.housenumber.clone(),
        street: p.street.clone(),
        postcode: p.postcode.clone(),
        city: p.city.clone(),
        parents: p.parents.clone(),
        country_code: cc,
        extent: p.extent.map(|e| {
            [
                to_e7(e.min_lon),
                to_e7(e.min_lat),
                to_e7(e.max_lon),
                to_e7(e.max_lat),
            ]
        }),
        merged_ids: p.merged_ids.clone(),
        phone: p.phone.clone(),
        website: p.website.clone(),
        email: p.email.clone(),
        opening_hours: p.opening_hours.clone(),
        brand: p.brand.clone(),
        brand_wikidata: p.brand_wikidata.clone(),
        brand_wikipedia: p.brand_wikipedia.clone(),
        operator: p.operator.clone(),
        wikidata: p.wikidata.clone(),
        wikipedia: p.wikipedia.clone(),
        cuisine: p.cuisine.clone(),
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
        addr_unit: p.addr_unit.clone(),
        payment: p.payment.clone(),
        diet: p.diet.clone(),
        dogs: p.dogs.clone(),
        reservation: p.reservation.clone(),
        atm: p.atm.clone(),
    }
}

/// Values that are not part of the encoded core.
struct Outer {
    osm_key: String,
    osm_value: String,
    layer: Layer,
    importance: f32,
    center: LonLat,
}

fn place_of(c: Core, o: Outer, implied_cc: Option<&str>) -> Result<Place, DocError> {
    Ok(Place {
        osm_type: osm_type_from(c.osm_type)?,
        osm_id: c.osm_id,
        osm_key: o.osm_key,
        osm_value: o.osm_value,
        layer: o.layer,
        name: c.name,
        names: c.names.into_iter().collect::<BTreeMap<_, _>>(),
        alt_names: c.alt_names,
        housenumber: c.housenumber,
        street: c.street,
        postcode: c.postcode,
        city: c.city,
        parents: c.parents,
        country_code: c.country_code.or_else(|| implied_cc.map(str::to_string)),
        center: o.center,
        extent: c
            .extent
            .map(|e| BBox::new(from_e7(e[0]), from_e7(e[1]), from_e7(e[2]), from_e7(e[3]))),
        importance: o.importance,
        lines: Vec::new(),
        polygons: Vec::new(),
        merged_ids: c.merged_ids,
        nominatim_id: None,
        phone: c.phone,
        website: c.website,
        email: c.email,
        opening_hours: c.opening_hours,
        brand: c.brand,
        brand_wikidata: c.brand_wikidata,
        brand_wikipedia: c.brand_wikipedia,
        operator: c.operator,
        wikidata: c.wikidata,
        wikipedia: c.wikipedia,
        cuisine: c.cuisine,
        wheelchair: c.wheelchair,
        takeaway: c.takeaway,
        delivery: c.delivery,
        drive_through: c.drive_through,
        outdoor_seating: c.outdoor_seating,
        internet_access: c.internet_access,
        air_conditioning: c.air_conditioning,
        smoking: c.smoking,
        capacity: c.capacity,
        rooms: c.rooms,
        stars: c.stars,
        image: c.image,
        website_menu: c.website_menu,
        ref_: c.ref_,
        check_date: c.check_date,
        level: c.level,
        addr_unit: c.addr_unit,
        payment: c.payment,
        diet: c.diet,
        dogs: c.dogs,
        reservation: c.reservation,
        atm: c.atm,
    })
}

/// Self-contained encoding (geometry excluded), for spill files.
pub fn encode_full(p: &Place, out: &mut Vec<u8>) -> Result<(), DocError> {
    let full = Full {
        osm_key: p.osm_key.clone(),
        osm_value: p.osm_value.clone(),
        layer: p.layer as u8,
        importance: p.importance,
        lon: p.center.lon,
        lat: p.center.lat,
        core: core_of(p, None),
        nominatim_id: p.nominatim_id,
    };
    let bytes = postcard::to_extend(&full, std::mem::take(out))?;
    *out = bytes;
    Ok(())
}

pub fn decode_full(bytes: &[u8]) -> Result<Place, DocError> {
    let f: Full = postcard::from_bytes(bytes)?;
    let outer = Outer {
        osm_key: f.osm_key,
        osm_value: f.osm_value,
        layer: Layer::from_u8(f.layer).ok_or(DocError::Invalid("layer"))?,
        importance: f.importance,
        center: LonLat::new(f.lon, f.lat),
    };
    let mut place = place_of(f.core, outer, None)?;
    place.nominatim_id = f.nominatim_id;
    Ok(place)
}

/// Interns `(osm_key, osm_value)` pairs while writing a partition.
#[derive(Default)]
pub struct TagTable {
    pub pairs: Vec<(String, String)>,
    index: HashMap<(String, String), u32>,
}

impl TagTable {
    pub fn intern(&mut self, key: &str, value: &str) -> u32 {
        let k = (key.to_string(), value.to_string());
        if let Some(&i) = self.index.get(&k) {
            return i;
        }
        self.pairs.push(k.clone());
        let i = (self.pairs.len() - 1) as u32;
        self.index.insert(k, i);
        i
    }
}

/// Partition encoding for `docs.bin`. `partition_cc` is the uppercase
/// country code that is implied for every document.
pub fn encode_stored(
    p: &Place,
    tags: &mut TagTable,
    partition_cc: &str,
    out: &mut Vec<u8>,
) -> Result<(), DocError> {
    let stored = Stored {
        tag: tags.intern(&p.osm_key, &p.osm_value),
        core: core_of(p, Some(partition_cc)),
    };
    let bytes = postcard::to_extend(&stored, std::mem::take(out))?;
    *out = bytes;
    Ok(())
}

/// Inverse of [`encode_stored`]; the rest comes from the place record.
pub fn decode_stored(
    bytes: &[u8],
    tags: &[(String, String)],
    partition_cc: &str,
    layer: Layer,
    importance: f32,
    center: LonLat,
) -> Result<Place, DocError> {
    let s: Stored = postcard::from_bytes(bytes)?;
    let (k, v) = tags
        .get(s.tag as usize)
        .ok_or(DocError::Invalid("tag index"))?;
    let outer = Outer {
        osm_key: k.clone(),
        osm_value: v.clone(),
        layer,
        importance,
        center,
    };
    place_of(s.core, outer, Some(partition_cc))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        let mut names = BTreeMap::new();
        names.insert("ru".into(), "Вадуц".into());
        Place {
            osm_type: OsmType::Way,
            osm_id: 28_712_148,
            osm_key: "tourism".into(),
            osm_value: "museum".into(),
            layer: Layer::Poi,
            name: Some("Kunstmuseum".into()),
            names,
            alt_names: vec!["KML".into()],
            housenumber: Some("32".into()),
            street: Some("Städtle".into()),
            postcode: Some("9490".into()),
            city: None,
            parents: vec![3, 1],
            country_code: Some("LI".into()),
            center: LonLat::new(9.5221112, 47.1394963),
            extent: Some(BBox::new(9.5217145, 47.1393789, 9.522507, 47.1396136)),
            importance: 0.3,
            lines: Vec::new(),
            polygons: Vec::new(),
            merged_ids: vec![5, 6],
            nominatim_id: None,
            ..Place::default()
        }
    }

    /// Every contact / detail field set, for the round-trip below.
    fn place_with_details() -> Place {
        let mut p = place();
        p.phone = Some("+423 235 03 00".into());
        p.website = Some("https://www.kunstmuseum.li/".into());
        p.email = Some("info@kunstmuseum.li".into());
        p.opening_hours = Some("Tu-Su 10:00-17:00".into());
        p.brand = Some("Kunstmuseum".into());
        p.brand_wikidata = Some("Q677275".into());
        p.brand_wikipedia = Some("en:Kunstmuseum Liechtenstein".into());
        p.operator = Some("Stiftung Kunstmuseum".into());
        p.wikidata = Some("Q677275".into());
        p.wikipedia = Some("de:Kunstmuseum Liechtenstein".into());
        p.cuisine = Some("regional".into());
        p.wheelchair = Some("yes".into());
        p.takeaway = Some("yes".into());
        p.delivery = Some("no".into());
        p.drive_through = Some("no".into());
        p.outdoor_seating = Some("yes".into());
        p.internet_access = Some("wlan".into());
        p.air_conditioning = Some("yes".into());
        p.smoking = Some("no".into());
        p.capacity = Some("120".into());
        p.rooms = Some("3".into());
        p.stars = Some("4".into());
        p.image = Some("https://img.example/kunstmuseum.jpg".into());
        p.website_menu = Some("https://www.kunstmuseum.li/menu".into());
        p.ref_ = Some("LI-1234".into());
        p.check_date = Some("2026-11-02".into());
        p.level = Some("0".into());
        p.addr_unit = Some("Suite 4".into());
        p.payment.insert("cash".into(), "yes".into());
        p.payment.insert("credit_cards".into(), "yes".into());
        p.diet.insert("vegetarian".into(), "only".into());
        p.dogs = Some("leashed".into());
        p.reservation = Some("required".into());
        p.atm = Some("yes".into());
        p
    }

    #[test]
    fn detail_fields_roundtrip() {
        let p = place_with_details();
        // Both encodings carry every detail field.
        let mut buf = Vec::new();
        encode_full(&p, &mut buf).unwrap();
        assert_eq!(decode_full(&buf).unwrap(), p);
        let mut tags = TagTable::default();
        let mut buf = Vec::new();
        encode_stored(&p, &mut tags, "LI", &mut buf).unwrap();
        let back = decode_stored(&buf, &tags.pairs, "LI", p.layer, p.importance, p.center).unwrap();
        assert_eq!(back, p);
        assert_eq!(back.payment.get("cash").map(String::as_str), Some("yes"));
        assert_eq!(
            back.diet.get("vegetarian").map(String::as_str),
            Some("only")
        );
        // The JSON property names are the OSM-facing ones (`ref`, not `ref_`).
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json.get("ref").and_then(|v| v.as_str()), Some("LI-1234"));
        assert!(json.get("ref_").is_none(), "{json}");
        assert_eq!(
            json.get("brand_wikidata").and_then(|v| v.as_str()),
            Some("Q677275")
        );
    }

    #[test]
    fn absent_details_stay_absent() {
        let p = place();
        let json = serde_json::to_value(&p).unwrap();
        for key in [
            "phone",
            "website",
            "email",
            "opening_hours",
            "brand",
            "brand_wikidata",
            "brand_wikipedia",
            "operator",
            "wikidata",
            "wikipedia",
            "cuisine",
            "wheelchair",
            "takeaway",
            "delivery",
            "drive_through",
            "outdoor_seating",
            "internet_access",
            "air_conditioning",
            "smoking",
            "capacity",
            "rooms",
            "stars",
            "image",
            "website_menu",
            "ref",
            "check_date",
            "level",
            "addr_unit",
            "payment",
            "diet",
            "dogs",
            "reservation",
            "atm",
        ] {
            assert!(
                json.get(key).is_none(),
                "{key} must not be stored when unset"
            );
        }
    }

    #[test]
    fn full_roundtrip() {
        let p = place();
        let mut buf = Vec::new();
        encode_full(&p, &mut buf).unwrap();
        assert_eq!(decode_full(&buf).unwrap(), p);
        // The Nominatim id survives the scratch format.
        let mut p = p;
        p.nominatim_id = Some(42);
        buf.clear();
        encode_full(&p, &mut buf).unwrap();
        assert_eq!(decode_full(&buf).unwrap().nominatim_id, Some(42));
    }

    #[test]
    fn stored_roundtrip_and_size() {
        let p = place();
        let mut tags = TagTable::default();
        let mut buf = Vec::new();
        encode_stored(&p, &mut tags, "LI", &mut buf).unwrap();
        let back = decode_stored(&buf, &tags.pairs, "LI", p.layer, p.importance, p.center).unwrap();
        assert_eq!(back, p);
        let json = serde_json::to_vec(&p).unwrap();
        assert!(
            buf.len() * 3 < json.len(),
            "{} vs {}",
            buf.len(),
            json.len()
        );
        // A foreign country code survives.
        let mut q = p.clone();
        q.country_code = Some("AT".into());
        buf.clear();
        encode_stored(&q, &mut tags, "LI", &mut buf).unwrap();
        let back = decode_stored(&buf, &tags.pairs, "LI", q.layer, q.importance, q.center).unwrap();
        assert_eq!(back.country_code.as_deref(), Some("AT"));
        assert_eq!(tags.pairs.len(), 1);
    }
}
