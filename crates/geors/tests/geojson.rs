//! GeoJSON output: the contact and detail properties are present when the
//! place has them and absent when it does not.
#![cfg(feature = "geojson")]

use geors::geojson::{Output, collection};
use geors::{AdminUnit, Geocoder, GeocoderConfig, Layer, LonLat, OsmType, Place, Search};

fn place(id: i64, name: &str, lon: f64, lat: f64) -> Place {
    Place {
        osm_type: OsmType::Node,
        osm_id: id,
        osm_key: "amenity".into(),
        osm_value: "cafe".into(),
        layer: Layer::Poi,
        name: Some(name.into()),
        parents: vec![0],
        country_code: Some("LI".into()),
        center: LonLat::new(lon, lat),
        importance: Layer::Poi.base_importance(),
        ..Place::default()
    }
}

fn write(dir: &std::path::Path, places: &[Place]) {
    let admins = vec![AdminUnit {
        layer: Layer::Country,
        name: "Liechtenstein".into(),
        names: Default::default(),
    }];
    geors_index::write_partition_from_places(
        dir,
        "li",
        Some("Liechtenstein".into()),
        "test",
        places,
        admins,
    )
    .unwrap();
    geors_core::storage::bump_generation(dir).unwrap();
}

/// Every detail field set on one place, nothing on the other.
fn detailed() -> Place {
    let mut p = place(1, "Kunstcafé", 9.5209, 47.1410);
    p.phone = Some("+423 235 03 00".into());
    p.website = Some("https://example.li/".into());
    p.email = Some("info@example.li".into());
    p.opening_hours = Some("Tu-Su 10:00-17:00".into());
    p.brand = Some("Kunstcafé".into());
    p.brand_wikidata = Some("Q677275".into());
    p.brand_wikipedia = Some("en:Kunstcafe".into());
    p.operator = Some("Stiftung Kunstcafé".into());
    p.wikidata = Some("Q677275".into());
    p.wikipedia = Some("de:Kunstcafé".into());
    p.cuisine = Some("coffee_shop".into());
    p.wheelchair = Some("yes".into());
    p.takeaway = Some("yes".into());
    p.delivery = Some("no".into());
    p.drive_through = Some("no".into());
    p.outdoor_seating = Some("yes".into());
    p.internet_access = Some("wlan".into());
    p.air_conditioning = Some("yes".into());
    p.smoking = Some("no".into());
    p.capacity = Some("40".into());
    p.rooms = Some("2".into());
    p.stars = Some("3".into());
    p.image = Some("https://img.example/kunstcafe.jpg".into());
    p.website_menu = Some("https://example.li/menu".into());
    p.ref_ = Some("LI-1234".into());
    p.check_date = Some("2026-11-02".into());
    p.level = Some("0".into());
    p.addr_unit = Some("Suite 4".into());
    p.dogs = Some("leashed".into());
    p.reservation = Some("recommended".into());
    p.atm = Some("no".into());
    p.payment.insert("cash".into(), "yes".into());
    p.payment.insert("credit_cards".into(), "no".into());
    p.diet.insert("vegetarian".into(), "only".into());
    p
}

const DETAIL_PROPERTIES: &[&str] = &[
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
];

fn properties(dir: &std::path::Path, query: &str) -> serde_json::Map<String, serde_json::Value> {
    let g = Geocoder::open(dir, GeocoderConfig::default()).unwrap();
    let hits = g.search(&Search::text(query)).unwrap();
    assert_eq!(hits.len(), 1, "{query}");
    collection(&hits, &Output::default()).features[0]
        .properties
        .clone()
        .unwrap()
        .into_iter()
        .collect()
}

#[test]
fn detail_properties_are_present_and_absent() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[detailed(), place(2, "Kiosk", 9.5309, 47.1510)],
    );

    let props = properties(dir.path(), "kunstcafe");
    let expect = |key: &str| props.get(key).and_then(|v| v.as_str()).map(str::to_string);
    assert_eq!(expect("phone").as_deref(), Some("+423 235 03 00"));
    assert_eq!(expect("website").as_deref(), Some("https://example.li/"));
    assert_eq!(expect("email").as_deref(), Some("info@example.li"));
    assert_eq!(
        expect("opening_hours").as_deref(),
        Some("Tu-Su 10:00-17:00")
    );
    assert_eq!(expect("brand").as_deref(), Some("Kunstcafé"));
    assert_eq!(expect("brand_wikidata").as_deref(), Some("Q677275"));
    assert_eq!(expect("brand_wikipedia").as_deref(), Some("en:Kunstcafe"));
    assert_eq!(expect("operator").as_deref(), Some("Stiftung Kunstcafé"));
    assert_eq!(expect("wikidata").as_deref(), Some("Q677275"));
    assert_eq!(expect("wikipedia").as_deref(), Some("de:Kunstcafé"));
    assert_eq!(expect("cuisine").as_deref(), Some("coffee_shop"));
    assert_eq!(expect("wheelchair").as_deref(), Some("yes"));
    assert_eq!(expect("takeaway").as_deref(), Some("yes"));
    assert_eq!(expect("delivery").as_deref(), Some("no"));
    assert_eq!(expect("drive_through").as_deref(), Some("no"));
    assert_eq!(expect("outdoor_seating").as_deref(), Some("yes"));
    assert_eq!(expect("internet_access").as_deref(), Some("wlan"));
    assert_eq!(expect("air_conditioning").as_deref(), Some("yes"));
    assert_eq!(expect("smoking").as_deref(), Some("no"));
    assert_eq!(expect("capacity").as_deref(), Some("40"));
    assert_eq!(expect("rooms").as_deref(), Some("2"));
    assert_eq!(expect("stars").as_deref(), Some("3"));
    assert_eq!(
        expect("image").as_deref(),
        Some("https://img.example/kunstcafe.jpg")
    );
    assert_eq!(
        expect("website_menu").as_deref(),
        Some("https://example.li/menu")
    );
    // `ref` under its OSM name, never `ref_`.
    assert_eq!(expect("ref").as_deref(), Some("LI-1234"));
    assert!(!props.contains_key("ref_"));
    assert_eq!(expect("check_date").as_deref(), Some("2026-11-02"));
    assert_eq!(expect("level").as_deref(), Some("0"));
    assert_eq!(expect("addr_unit").as_deref(), Some("Suite 4"));
    assert_eq!(expect("dogs").as_deref(), Some("leashed"));
    assert_eq!(expect("reservation").as_deref(), Some("recommended"));
    assert_eq!(expect("atm").as_deref(), Some("no"));
    // Tag families come out as objects, not as strings.
    let payment = props["payment"].as_object().expect("payment object");
    assert_eq!(payment.get("cash").and_then(|v| v.as_str()), Some("yes"));
    assert_eq!(
        payment.get("credit_cards").and_then(|v| v.as_str()),
        Some("no")
    );
    let diet = props["diet"].as_object().expect("diet object");
    assert_eq!(
        diet.get("vegetarian").and_then(|v| v.as_str()),
        Some("only")
    );
    // The display name is the name, never the brand.
    assert_eq!(expect("name").as_deref(), Some("Kunstcafé"));

    // A place without the tags has none of the properties.
    let bare = properties(dir.path(), "kiosk");
    for key in DETAIL_PROPERTIES {
        assert!(
            !bare.contains_key(*key),
            "{key} must be omitted when the place has no such tag"
        );
    }
}
