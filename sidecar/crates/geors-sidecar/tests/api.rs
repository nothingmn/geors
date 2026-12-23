//! The HTTP surface end to end, on a small synthetic partition.
//!
//! Every route is exercised through the real router and the real engine: the
//! data is written with `geors_index::write_partition_from_places` (the same
//! helper geors' own integration tests use), so these tests prove the
//! composed routes against actual index behaviour rather than a mock. The
//! clock is pinned, because `open_now` depends on the time of day.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Utc};
use geors::{AdminUnit, Geocoder, GeocoderConfig, Layer, LonLat, OsmType, Place};
use geors_sidecar::nar::{AddressEntry, AddressIndex, build_index};
use geors_sidecar::{AppState, Clock, Config, FixedClock, router};
use http_body_util::BodyExt;
use serde_json::Value;
use tempfile::TempDir;
use tower::ServiceExt;

/// The fixture's reference point: downtown Vancouver.
const LAT: f64 = 49.2827;
const LON: f64 = -123.1207;

struct Api {
    app: Router,
    _data: TempDir,
}

fn admins() -> Vec<AdminUnit> {
    let unit = |layer: Layer, name: &str| AdminUnit {
        layer,
        name: name.into(),
        names: Default::default(),
    };
    vec![
        unit(Layer::Country, "Canada"),
        unit(Layer::State, "British Columbia"),
        unit(Layer::County, "Greater Vancouver"),
        unit(Layer::City, "Vancouver"),
    ]
}

fn place(
    id: i64,
    key: &str,
    value: &str,
    name: &str,
    lat: f64,
    lon: f64,
    hours: Option<&str>,
) -> Place {
    Place {
        osm_type: OsmType::Node,
        osm_id: id,
        osm_key: key.into(),
        osm_value: value.into(),
        layer: Layer::Poi,
        name: Some(name.into()),
        parents: vec![0, 1, 2, 3],
        country_code: Some("CA".into()),
        center: LonLat::new(lon, lat),
        importance: Layer::Poi.base_importance(),
        opening_hours: hours.map(String::from),
        phone: (id == 1).then(|| "+1 604 555 0100".to_string()),
        website: (id == 1).then(|| "https://example.invalid".to_string()),
        ..Place::default()
    }
}

/// Seven places around the reference point:
/// - 1: pharmacy, open Mo-Fr 09:00-17:00
/// - 2: pharmacy, 24/7          (~110 m north)
/// - 3: cafe                    (~150 m south-east)
/// - 4: supermarket             (~330 m north-west)
/// - 5: pharmacy 2.5 km away
/// - 6: pharmacy, open only in the evening (closed at the pinned clock)
/// - 7: cafe with unreadable hours
fn places() -> Vec<Place> {
    vec![
        place(
            1,
            "amenity",
            "pharmacy",
            "Example Pharmacy",
            LAT,
            LON,
            Some("Mo-Fr 09:00-17:00"),
        ),
        place(
            2,
            "amenity",
            "pharmacy",
            "Night Pharmacy",
            49.2837,
            -123.1217,
            Some("24/7"),
        ),
        place(
            3,
            "amenity",
            "cafe",
            "Coffee Bar",
            49.2820,
            -123.1190,
            Some("Mo-Su 07:00-19:00"),
        ),
        place(4, "shop", "supermarket", "Grocer", 49.2845, -123.1245, None),
        place(
            5,
            "amenity",
            "pharmacy",
            "Far Pharmacy",
            49.3000,
            -123.1400,
            Some("24/7"),
        ),
        place(
            6,
            "amenity",
            "pharmacy",
            "Evening Pharmacy",
            49.2825,
            -123.1195,
            Some("Mo-Fr 18:00-22:00"),
        ),
        place(
            7,
            "amenity",
            "cafe",
            "Sunrise Cafe",
            49.2810,
            -123.1180,
            Some("sunrise-sunset"),
        ),
    ]
}

fn data_dir() -> TempDir {
    let dir = TempDir::new().unwrap();
    geors_index::write_partition_from_places(
        dir.path(),
        "ca",
        Some("Canada".into()),
        "test",
        &places(),
        admins(),
    )
    .unwrap();
    geors_core::storage::bump_generation(dir.path()).unwrap();
    dir
}

/// `metres` north of the reference point, on the same meridian.
fn north(metres: f64) -> f64 {
    LAT + metres / 111_320.0
}

/// A register entry `metres` north of the reference point, with the field set
/// a real register record carries: house number, street, city, province, postal
/// code, and no unit.
fn register_entry(metres: f64, housenumber: &str) -> AddressEntry {
    AddressEntry {
        lat: north(metres),
        lon: LON,
        housenumber: Some(housenumber.into()),
        street: Some("Dawson Street".into()),
        unit: None,
        city: Some("Burnaby".into()),
        state: Some("British Columbia".into()),
        postcode: Some("V5H 2A1".into()),
    }
}

/// A built register index, as the sidecar loads one.
fn register(entries: Vec<AddressEntry>) -> AddressIndex {
    AddressIndex::from_bytes(build_index(&entries, "StatsCan NAR 2026-06", "2026-06"))
        .expect("a built register index reads back")
}

/// Eight restaurants at 10–40 m that a `open_now=true` read must look past:
/// four closed at the pinned clock (Monday 13:00 PDT), two with no opening
/// hours, two with hours the evaluator cannot read. All eight are nearer than
/// any open place in the fixtures below, so a truncated read sees only these.
fn closed_head() -> Vec<Place> {
    let hours = [
        Some("Mo-Fr 18:00-22:00"),
        Some("Mo-Fr 18:00-22:00"),
        Some("Mo-Fr 18:00-22:00"),
        Some("Mo-Fr 18:00-22:00"),
        None,
        None,
        Some("sunrise-sunset"),
        Some("sunrise-sunset"),
    ];
    [10.0, 14.0, 18.0, 22.0, 26.0, 30.0, 34.0, 40.0]
        .iter()
        .zip(hours)
        .enumerate()
        .map(|(i, (metres, hours))| {
            place(
                i as i64 + 1,
                "amenity",
                "restaurant",
                &format!("Closed Head {}", i + 1),
                north(*metres),
                LON,
                hours,
            )
        })
        .collect()
}

/// R3's fixture: the eight closed-or-unreadable head places, and **three** open
/// restaurants at 120, 175 and 230 m — all inside the first rung.
fn places_with_a_closed_head() -> Vec<Place> {
    let mut out = closed_head();
    out.extend([120.0, 175.0, 230.0].iter().enumerate().map(|(i, metres)| {
        place(
            11 + i as i64,
            "amenity",
            "restaurant",
            &format!("Open Restaurant {}", i + 1),
            north(*metres),
            LON,
            Some("24/7"),
        )
    }));
    out
}

/// The discriminator's fixture: the same eight head places, and **five** open
/// restaurants at 120, 145, 170, 200 and 230 m — every one inside the first
/// rung, so a correct answer lands at 250 m.
fn places_with_a_closed_head_five_open() -> Vec<Place> {
    let mut out = closed_head();
    out.extend(
        [120.0, 145.0, 170.0, 200.0, 230.0]
            .iter()
            .enumerate()
            .map(|(i, metres)| {
                place(
                    11 + i as i64,
                    "amenity",
                    "restaurant",
                    &format!("Open Restaurant {}", i + 1),
                    north(*metres),
                    LON,
                    Some("24/7"),
                )
            }),
    );
    out
}

/// The eight head places inside 250 m, and three open restaurants at 260, 270
/// and 280 m — the first rung holds none of the open ones, the second holds all
/// three.
fn places_with_a_closed_head_just_past_the_first_rung() -> Vec<Place> {
    let mut out = closed_head();
    out.extend([260.0, 270.0, 280.0].iter().enumerate().map(|(i, metres)| {
        place(
            11 + i as i64,
            "amenity",
            "restaurant",
            &format!("Open Restaurant {}", i + 1),
            north(*metres),
            LON,
            Some("24/7"),
        )
    }));
    out
}

/// The cap-path fixture: 120 closed restaurants packed at 5–50 m, and three open
/// ones at 60–90 m. Run with `open_now_max_candidates: 100`, the three open
/// places sit behind more closed candidates than one read is allowed to see.
fn places_behind_a_hundred_closed_places() -> Vec<Place> {
    let mut out: Vec<Place> = (0..120)
        .map(|i| {
            let metres = 5.0 + (i as f64) * (45.0 / 119.0);
            place(
                i + 1,
                "amenity",
                "restaurant",
                &format!("Closed {i}"),
                north(metres),
                LON,
                Some("Mo-Fr 18:00-22:00"),
            )
        })
        .collect();
    out.extend([60.0, 75.0, 90.0].iter().enumerate().map(|(i, metres)| {
        place(
            201 + i as i64,
            "amenity",
            "restaurant",
            &format!("Open Behind {i}"),
            north(*metres),
            LON,
            Some("24/7"),
        )
    }));
    out
}

fn api() -> Api {
    api_at(data_dir())
}

fn api_at(dir: TempDir) -> Api {
    api_on(dir, Config::default(), None)
}

/// The same router as `api_at`, over a caller's fixture and with an optional
/// address register. `config` sets every knob; the fixture is written into a
/// fresh temporary directory, whose path replaces `config.data_dir`, and the
/// clock is the same pinned Monday 13:00 (PDT) that makes `open_now`
/// hour-proof.
fn api_with(places: Vec<Place>, config: Config, address: Option<AddressIndex>) -> Api {
    let dir = TempDir::new().unwrap();
    geors_index::write_partition_from_places(
        dir.path(),
        "ca",
        Some("Canada".into()),
        "test",
        &places,
        admins(),
    )
    .unwrap();
    geors_core::storage::bump_generation(dir.path()).unwrap();
    api_on(dir, config, address)
}

fn api_with_places(places: Vec<Place>, config: Config) -> Api {
    api_with(places, config, None)
}

/// One router over an already-written data directory.
fn api_on(dir: TempDir, config: Config, address: Option<AddressIndex>) -> Api {
    let config = Config {
        data_dir: dir.path().to_path_buf(),
        ..config
    };
    let clock: Arc<dyn Clock> = Arc::new(FixedClock(
        "2026-06-15T20:00:00Z".parse::<DateTime<Utc>>().unwrap(),
    ));
    let state = AppState::with_clock(config, clock);
    let geocoder = Geocoder::open(dir.path(), GeocoderConfig::default()).unwrap();
    state.install(geocoder);
    if let Some(index) = address {
        state.install_address(index);
    }
    Api {
        app: router(state),
        _data: dir,
    }
}

async fn send(api: &Api, request: Request<Body>) -> (StatusCode, Value) {
    let response = api.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    (status, value)
}

async fn get(api: &Api, path: &str) -> (StatusCode, Value) {
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    send(api, request).await
}

async fn post(api: &Api, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    send(api, request).await
}

fn s(value: &str) -> String {
    value.replace(' ', "%20")
}

#[tokio::test]
async fn categories_are_listed() {
    let api = api();
    let (status, body) = get(&api, "/v1/categories").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let count = body["count"].as_u64().unwrap();
    assert!(count > 50, "{count}");
    let pharmacy = body["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["term"] == "pharmacy")
        .expect("pharmacy in the catalog");
    assert!(
        pharmacy["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t == "amenity:pharmacy")
    );
    assert!(
        pharmacy["aliases"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "drug store"),
        "{pharmacy}"
    );
}

#[tokio::test]
async fn nearby_returns_the_category_nearest_first() {
    let api = api();
    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&radius=1000&category=pharmacy"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(body["total_returned"], results.len());
    assert_eq!(body["next_cursor"], Value::Null);
    // Three pharmacies inside 1 km; the 2.5 km one is outside the radius.
    let ids: Vec<i64> = results
        .iter()
        .map(|p| p["osm_id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(!ids.contains(&5), "{ids:?}");
    assert!(!ids.contains(&3), "cafes are not pharmacies: {ids:?}");
    assert_eq!(ids[0], 1, "the reference place is nearest");
    let distances: Vec<f64> = results
        .iter()
        .map(|p| p["distance_m"].as_f64().unwrap())
        .collect();
    assert!(distances.windows(2).all(|w| w[0] <= w[1]), "{distances:?}");
    for place in results {
        assert_eq!(place["category"], "amenity:pharmacy");
        assert_eq!(place["osm_type"], "N");
        assert_eq!(place["address"]["city"], "Vancouver");
        assert_eq!(place["address"]["state"], "British Columbia");
        assert_eq!(place["address"]["country_code"], "ca");
    }
}

#[tokio::test]
async fn nearby_pages_past_the_engine_limit() {
    let api = api();
    let mut seen: Vec<i64> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..10 {
        let mut path =
            format!("/v1/nearby?lat={LAT}&lon={LON}&radius=1000&category=pharmacy&limit=1");
        if let Some(cursor) = &cursor {
            path.push_str(&format!("&page={cursor}"));
        }
        let (status, body) = get(&api, &path).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let results = body["results"].as_array().unwrap();
        assert!(results.len() <= 1);
        if results.is_empty() {
            assert_eq!(body["next_cursor"], Value::Null);
            break;
        }
        let id = results[0]["osm_id"].as_i64().unwrap();
        assert!(!seen.contains(&id), "page repeated {id}");
        seen.push(id);
        cursor = match &body["next_cursor"] {
            Value::String(c) => Some(c.clone()),
            _ => None,
        };
        if cursor.is_none() {
            break;
        }
    }
    seen.sort();
    assert_eq!(seen, vec![1, 2, 6], "every pharmacy exactly once");
}

#[tokio::test]
async fn nearby_without_a_category_lists_points_of_interest() {
    let api = api();
    let (status, body) = get(&api, &format!("/v1/nearby?lat={LAT}&lon={LON}&radius=1000")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 6, "six points of interest within 1 km");
    assert!(results.iter().any(|p| p["category"] == "shop:supermarket"));
}

#[tokio::test]
async fn nearby_open_now_filters_the_closed_ones() {
    let api = api();
    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&radius=1000&category=pharmacy"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let all = body["results"].as_array().unwrap().len();

    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&radius=1000&category=pharmacy&open_now=true"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert!(results.len() < all, "the closed pharmacy is gone");
    for place in results {
        assert_eq!(place["open_now"], true, "{place}");
        assert_ne!(place["osm_id"], 6, "Evening Pharmacy opens at 18:00");
    }
}

#[tokio::test]
async fn nearby_rejects_bad_requests_with_codes() {
    let api = api();
    let (status, body) = get(&api, &format!("/v1/nearby?lon={LON}&category=pharmacy")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert!(body["error"]["message"].as_str().unwrap().contains("lat"));

    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&radius=6000&category=pharmacy"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&category=flux%20capacitor"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown category")
    );

    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&category=pharmacy&page=notacursor"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cursor")
    );

    // A raw osm_tag is accepted where a term is not required to exist.
    let (status, body) = get(
        &api,
        &format!("/v1/nearby?lat={LAT}&lon={LON}&category=amenity:cafe"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["results"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn nearest_expands_until_it_finds_enough() {
    let api = api();
    let (status, body) = get(
        &api,
        &format!("/v1/nearest?lat={LAT}&lon={LON}&of=pharmacy&count=2"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{body}");
    assert_eq!(results[0]["osm_id"], 1);
    assert_eq!(results[0]["category"], "amenity:pharmacy");
    let radius = body["radius_used_m"].as_f64().unwrap();
    assert!((250.0..=20_000.0).contains(&radius), "{radius}");

    // A brand is text: no category match, and no result near this point.
    let (status, body) = get(
        &api,
        &format!("/v1/nearest?lat={LAT}&lon={LON}&of=Starbucks&kind=brand&count=3&max_radius=1000"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["results"].as_array().unwrap().len(), 0);
    assert_eq!(body["radius_used_m"], 1000.0);

    let (status, _) = get(
        &api,
        &format!("/v1/nearest?lat={LAT}&lon={LON}&of=x&kind=spaceship"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = get(&api, &format!("/v1/nearest?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"]["message"].as_str().unwrap().contains("'of'"));
}

/// The primary acceptance: three open places behind eight closed ones inside
/// the first rung are reached at that rung, and asking for more than the whole
/// fixture holds is a short answer at `max_radius`, not a wrong one.
#[tokio::test]
async fn nearest_reaches_count_open_places_past_a_closed_head() {
    let api = api_with_places(places_with_a_closed_head(), Config::default());

    let (status, body) = get(
        &api,
        &format!(
            "/v1/nearest?lat={LAT}&lon={LON}&of=restaurant&kind=category&count=3&open_now=true"
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{body}");
    assert!(
        results.iter().all(|r| r["open_now"] == Value::Bool(true)),
        "every result is open: {body}"
    );
    let radius = body["radius_used_m"].as_f64().unwrap();
    assert!(
        radius <= 500.0,
        "three open places lie inside the first rung: {radius}"
    );

    // Five asked for, three exist: a short answer, at `max_radius`, and still
    // nothing closed in it.
    let (status, body) = get(
        &api,
        &format!(
            "/v1/nearest?lat={LAT}&lon={LON}&of=restaurant&kind=category&count=5&open_now=true"
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "the fixture holds three open: {body}");
    assert_eq!(body["radius_used_m"], 20_000.0, "{body}");
    assert!(
        results.iter().all(|r| r["open_now"] == Value::Bool(true)),
        "a short answer is not a wrong one: {body}"
    );
}

/// The discriminator, measured rather than argued: five open places inside the
/// first rung behind eight closed ones. A read that stops at `count + headroom`
/// candidates never sees them; a deepening read finds all five at 250 m.
#[tokio::test]
async fn nearest_returns_count_past_a_head_of_eight_closed_places() {
    let api = api_with_places(places_with_a_closed_head_five_open(), Config::default());
    let (status, body) = get(
        &api,
        &format!(
            "/v1/nearest?lat={LAT}&lon={LON}&of=restaurant&kind=category&count=5&open_now=true&max_radius=5000"
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 5, "{body}");
    assert_eq!(
        body["radius_used_m"], 250.0,
        "all five open places are inside the first rung: {body}"
    );
    assert!(
        results.iter().all(|r| r["open_now"] == Value::Bool(true)),
        "every result is open: {body}"
    );
}

/// The depth does not cost a rung: when the first rung holds no open place of
/// this kind, the answer comes from the second one, not from `max_radius`.
#[tokio::test]
async fn nearest_climbs_one_rung_past_a_closed_head() {
    let api = api_with_places(
        places_with_a_closed_head_just_past_the_first_rung(),
        Config::default(),
    );
    let (status, body) = get(
        &api,
        &format!(
            "/v1/nearest?lat={LAT}&lon={LON}&of=restaurant&kind=category&count=3&open_now=true"
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{body}");
    assert_eq!(
        body["radius_used_m"], 500.0,
        "the open places start at 260 m: {body}"
    );
    assert!(
        results.iter().all(|r| r["open_now"] == Value::Bool(true)),
        "every result is open: {body}"
    );
}

/// The one behaviour the replacement requirement text promises and nothing else
/// tests: when the cap stops the read before `count` open places are reached,
/// the answer is **short**, not wrong — no closed place is returned and the
/// radius says the whole ladder was walked.
#[tokio::test]
async fn nearest_reports_a_short_answer_when_the_candidate_cap_is_reached() {
    let config = Config {
        open_now_max_candidates: 100,
        ..Config::default()
    };
    let api = api_with_places(places_behind_a_hundred_closed_places(), config);
    let (status, body) = get(
        &api,
        &format!(
            "/v1/nearest?lat={LAT}&lon={LON}&of=restaurant&kind=category&count=3&open_now=true"
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert!(
        results.len() < 3,
        "the three open places sit behind 120 closed ones and a 100-candidate cap: {body}"
    );
    assert!(
        results.iter().all(|r| r["open_now"] == Value::Bool(true)),
        "a short answer must not carry a closed place: {body}"
    );
    assert_eq!(
        body["radius_used_m"], 20_000.0,
        "the cap stopped the depth at every rung, so the ladder ran out: {body}"
    );
}

#[tokio::test]
async fn geocode_returns_a_formatted_address() {
    let api = api();
    let (status, body) = get(&api, &format!("/v1/geocode?q={}", s("Example Pharmacy"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 1, "limit defaults to 1: {body}");
    let hit = &results[0];
    assert_eq!(hit["osm_id"], 1);
    assert_eq!(hit["osm_type"], "N");
    assert_eq!(hit["type"], "poi");
    assert_eq!(hit["city"], "Vancouver");
    assert_eq!(hit["state"], "British Columbia");
    assert_eq!(hit["country_code"], "ca");
    assert!(
        hit["formatted_address"]
            .as_str()
            .unwrap()
            .contains("Vancouver"),
        "{hit}"
    );
    assert!(hit["score"].as_f64().unwrap() > 0.0);
    assert!(hit["importance"].as_f64().unwrap() > 0.0);

    let (status, _) = get(&api, "/v1/geocode?q=cafe&limit=20&country=ca").await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = get(&api, "/v1/geocode?q=cafe&country=zz").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = get(&api, "/v1/geocode").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = get(&api, &format!("/v1/geocode?q=cafe&near_lat={LAT}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reverse_gives_an_address_and_the_places_around_it() {
    let api = api();
    let (status, body) = get(&api, &format!("/v1/reverse?lat={LAT}&lon={LON}&radius=200")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["address"]["city"] == "Vancouver", "{body}");
    assert_eq!(body["address"]["country"], "Canada");
    let places = body["places"].as_array().unwrap();
    assert!(!places.is_empty());
    assert_eq!(places[0]["osm_id"], 1, "the nearest place is the address");
    // Nothing within 5 m of an empty spot in the ocean.
    let (status, body) = get(&api, "/v1/reverse?lat=48.0&lon=-125.0&radius=50").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["address"], Value::Null);
    assert_eq!(body["places"].as_array().unwrap().len(), 0);
    let (status, _) = get(&api, "/v1/reverse?lat=48.0").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reverse_answers_with_the_nearest_address_point() {
    // 6309 Dawson Street 20 m north of the query point, and another register
    // point 200 m away that must not be chosen.
    let index = register(vec![
        register_entry(20.0, "6309"),
        register_entry(200.0, "6400"),
    ]);
    let api = api_with(places(), Config::default(), Some(index));
    let (status, body) = get(&api, &format!("/v1/reverse?lat={LAT}&lon={LON}&radius=200")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let point = &body["address_point"];
    assert_eq!(point["housenumber"], "6309", "{body}");
    assert_eq!(point["street"], "Dawson Street", "{body}");
    assert_eq!(point["unit"], Value::Null, "{body}");
    assert_eq!(point["city"], "Burnaby", "{body}");
    assert_eq!(
        point["county"],
        Value::Null,
        "the register has no county: {body}"
    );
    assert_eq!(point["state"], "British Columbia", "{body}");
    assert_eq!(point["postcode"], "V5H 2A1", "{body}");
    assert_eq!(point["country"], "Canada", "{body}");
    assert_eq!(point["country_code"], "ca", "{body}");
    assert_eq!(point["source"], "StatsCan NAR 2026-06", "{body}");
    let distance = point["distance_m"].as_f64().unwrap();
    assert!((distance - 20.0).abs() <= 0.2, "{distance}");
    let lat = point["lat"].as_f64().unwrap();
    assert!((lat - north(20.0)).abs() < 1e-5, "{lat} vs {}", north(20.0));
    let lon = point["lon"].as_f64().unwrap();
    assert!((lon - LON).abs() < 1e-5, "{lon} vs {LON}");

    // `address` and `places` are unchanged beside it.
    assert_eq!(body["address"]["city"], "Vancouver", "{body}");
    assert_eq!(body["places"][0]["osm_id"], 1, "{body}");
}

/// The absence rule, both ways: a register point inside fifty metres is
/// returned, one at sixty metres is not, and no register at all still answers
/// `null` rather than an error.
#[tokio::test]
async fn reverse_address_point_is_null_when_the_point_is_beyond_fifty_metres() {
    let inside = api_with(
        places(),
        Config::default(),
        Some(register(vec![register_entry(45.0, "6309")])),
    );
    let (status, body) = get(&inside, &format!("/v1/reverse?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["address_point"]["housenumber"], "6309", "{body}");
    let distance = body["address_point"]["distance_m"].as_f64().unwrap();
    assert!((distance - 45.0).abs() < 0.2, "{distance}");

    let beyond = api_with(
        places(),
        Config::default(),
        Some(register(vec![register_entry(60.0, "6309")])),
    );
    let (status, body) = get(&beyond, &format!("/v1/reverse?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["address_point"],
        Value::Null,
        "sixty metres is outside the fifty-metre rule: {body}"
    );
    // The map record still answers.
    assert_eq!(body["address"]["city"], "Vancouver", "{body}");

    let api = api();
    let (status, body) = get(&api, &format!("/v1/reverse?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["address_point"], Value::Null, "{body}");
}

#[tokio::test]
async fn raw_reverse_carries_the_address_point() {
    let registered = api_with(
        places(),
        Config::default(),
        Some(register(vec![register_entry(20.0, "6309")])),
    );
    let (status, body) = get(&registered, &format!("/reverse?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["type"], "FeatureCollection", "{body}");
    assert_eq!(
        body["address_point"]["housenumber"], "6309",
        "the foreign member is beside the features: {body}"
    );
    assert_eq!(body["address_point"]["source"], "StatsCan NAR 2026-06");
    // geors' own features are untouched.
    assert_eq!(body["features"][0]["properties"]["osm_id"], 1, "{body}");
    assert_eq!(body["features"][0]["geometry"]["type"], "Point", "{body}");

    // Without a register the member is still there, and null.
    let api = api();
    let (status, body) = get(&api, &format!("/reverse?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["address_point"], Value::Null, "{body}");
}

#[tokio::test]
async fn place_by_id_and_its_404() {
    let api = api();
    let (status, body) = get(&api, "/v1/place/N/1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let place = &body["place"];
    assert_eq!(place["osm_id"], 1);
    assert_eq!(place["phone"], "+1 604 555 0100");
    assert_eq!(place["website"], "https://example.invalid");
    assert_eq!(place["opening_hours"], "Mo-Fr 09:00-17:00");
    assert_eq!(place["open_now"], true, "Monday 13:00 in Vancouver");
    assert_eq!(place["distance_m"], Value::Null);

    // The word form of the type works too.
    let (status, body) = get(&api, "/v1/place/node/2").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = get(&api, "/v1/place/N/999999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");

    let (status, body) = get(&api, "/v1/place/X/1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("osm_type")
    );
}

#[tokio::test]
async fn regions_answers_even_without_polygons() {
    let api = api();
    let (status, body) = get(&api, &format!("/v1/regions?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["regions"].is_array(), "{body}");
    let (status, _) = get(&api, "/v1/regions?lat=49.0").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn within_applies_the_state_filter() {
    let api = api();
    let (status, body) = get(
        &api,
        &format!("/v1/search/within?category=pharmacy&state=BC&lat={LAT}&lon={LON}&radius=1000"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{body}");
    assert!(results.iter().all(|p| p["category"] == "amenity:pharmacy"));

    // A state that no result is in: filtered out, not an error.
    let (status, body) = get(
        &api,
        &format!(
            "/v1/search/within?category=pharmacy&state=Alberta&lat={LAT}&lon={LON}&radius=1000"
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["results"].as_array().unwrap().len(), 0);

    // Text plus state, spelled out.
    let (status, body) = get(
        &api,
        &format!(
            "/v1/search/within?q={}&state={}&lat={LAT}&lon={LON}&radius=2000",
            s("coffee"),
            s("British Columbia")
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body["results"].as_array().unwrap().is_empty(), "{body}");

    // Box mode: no point, so no distance and importance order.
    let (status, body) = get(
        &api,
        "/v1/search/within?category=cafe&bbox=-123.13,49.27,-123.11,49.29",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{body}");
    assert_eq!(results[0]["distance_m"], Value::Null);

    let (status, _) = get(&api, &format!("/v1/search/within?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "needs q or category");
    let (status, _) = get(&api, "/v1/search/within?q=cafe").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "needs a place or a box");
    let (status, _) = get(&api, "/v1/search/within?q=cafe&radius=100").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "radius needs a point");
}

#[tokio::test]
async fn batch_answers_in_order_with_per_item_errors() {
    let api = api();
    let body = serde_json::json!({
        "requests": [
            {"op": "geocode", "params": {"q": "Example Pharmacy"}},
            {"op": "detail", "params": {"osm_type": "N", "osm_id": 2}},
            {"op": "nearby", "params": {"lat": LAT, "lon": LON, "radius": 500, "category": "cafe", "limit": 5}},
            {"op": "reverse", "params": {"lat": LAT, "lon": LON}},
            {"op": "teleport", "params": {}},
            {"op": "geocode", "params": {"q": ""}}
        ]
    });
    let (status, body) = post(&api, "/v1/batch", body).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 6);

    assert_eq!(results[0]["ok"], true);
    assert_eq!(results[0]["result"]["results"][0]["osm_id"], 1);

    assert_eq!(results[1]["ok"], true);
    assert_eq!(results[1]["result"]["place"]["osm_id"], 2);

    assert_eq!(results[2]["ok"], true);
    assert_eq!(results[2]["result"]["results"].as_array().unwrap().len(), 2);

    assert_eq!(results[3]["ok"], true);
    assert!(
        !results[3]["result"]["places"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    assert_eq!(results[4]["ok"], false);
    assert_eq!(results[4]["error"]["code"], "bad_request");
    assert!(
        results[4]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("teleport")
    );

    assert_eq!(results[5]["ok"], false, "empty q is an error for that item");
}

#[tokio::test]
async fn batch_limits_and_empty_bodies() {
    let api = api();
    let too_many = serde_json::json!({
        "requests": (0..51).map(|_| serde_json::json!({"op": "geocode", "params": {"q": "x"}})).collect::<Vec<_>>()
    });
    let (status, body) = post(&api, "/v1/batch", too_many).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["error"]["message"].as_str().unwrap().contains("50"));

    let (status, _) = post(&api, "/v1/batch", serde_json::json!({"requests": []})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = post(&api, "/v1/batch", serde_json::json!({"nope": 1})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Parameters as strings are accepted, as they are in a query string.
    let (status, body) = post(
        &api,
        "/v1/batch",
        serde_json::json!({"requests": [{"op": "nearby", "params": {"lat": "49.2827", "lon": "-123.1207", "limit": "1"}}]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["results"][0]["ok"], true, "{body}");
}

#[tokio::test]
async fn corridor_sorts_by_distance_to_the_line_and_dedupes() {
    let api = api();
    // A line just south of the cafes, running east.
    let line = "49.2810,-123.1250;49.2810,-123.1150";
    let (status, body) = get(
        &api,
        &format!("/v1/corridor?polyline={line}&width=300&category=cafe"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{body}");
    let ids: Vec<i64> = results
        .iter()
        .map(|p| p["osm_id"].as_i64().unwrap())
        .collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(sorted, vec![3, 7], "each cafe once");
    let distances: Vec<f64> = results
        .iter()
        .map(|p| p["distance_m"].as_f64().unwrap())
        .collect();
    assert!(distances.windows(2).all(|w| w[0] <= w[1]), "{distances:?}");
    assert!(distances[0] < 200.0, "{distances:?}");

    // A line nowhere near them finds nothing.
    let (status, body) = get(
        &api,
        "/v1/corridor?polyline=48.0,-125.0;48.1,-125.0&width=200&category=cafe",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["results"].as_array().unwrap().len(), 0);

    let (status, _) = get(&api, "/v1/corridor?polyline=49.2,-123.1&width=200").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "one point is not a line");
    let (status, _) = get(
        &api,
        "/v1/corridor?polyline=49.2,-123.1;49.3,-123.2&width=5000",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "width above 2000 m");
}

#[tokio::test]
async fn raw_routes_answer_like_geors() {
    let api = api();

    let (status, body) = get(&api, "/status").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ok");
    assert_eq!(body["partitions"][0]["country_code"], "ca");
    assert_eq!(body["partitions"][0]["places"], 7);
    assert!(body["generation"].is_string());

    let (status, body) = get(
        &api,
        &format!("/search?q={}&limit=3", s("Example Pharmacy")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["type"], "FeatureCollection");
    let feature = &body["features"][0];
    assert_eq!(feature["properties"]["name"], "Example Pharmacy");
    assert_eq!(feature["properties"]["osm_type"], "N");
    assert_eq!(feature["properties"]["city"], "Vancouver");
    assert_eq!(feature["geometry"]["type"], "Point");

    // `/api` is the same handler.
    let (status, body) = get(&api, &format!("/api?q={}", s("Example Pharmacy"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["features"][0]["properties"]["osm_id"], 1);

    let (status, body) = get(&api, &format!("/reverse?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["features"][0]["properties"]["osm_id"], 1);

    let (status, body) = get(
        &api,
        &format!("/nearest?lat={LAT}&lon={LON}&limit=3&layers=poi"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["features"].as_array().unwrap().len(), 3);

    let (status, body) = get(&api, "/lookup?osm_ids=N1,N2").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["features"].as_array().unwrap().len(), 2);

    let (status, body) = get(&api, &format!("/contains?lat={LAT}&lon={LON}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["type"], "FeatureCollection");

    // A raw error keeps the sidecar's error shape.
    let (status, body) = get(&api, "/search?limit=abc").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");

    // osm_tag filtering, Photon style.
    let (status, body) = get(
        &api,
        &format!("/search?lat={LAT}&lon={LON}&radius=1000&osm_tag=amenity:pharmacy"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["features"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn metrics_are_prometheus_text() {
    let api = api();
    let (status, body) = get(&api, "/status").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let request = Request::builder()
        .uri("/metrics")
        .body(Body::empty())
        .unwrap();
    let response = api.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap(),
        "text/plain; version=0.0.4; charset=utf-8"
    );
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains("geors_requests_total{endpoint=\"status\"} 1"));
    assert!(text.contains("geors_partitions 1"));
    assert!(text.contains("geors_places{country=\"ca\",partition=\"ca\"} 7"));
    assert!(text.contains("geors_build_info{version="));
}

#[tokio::test]
async fn without_data_the_v1_routes_say_busy() {
    let dir = TempDir::new().unwrap();
    let state = AppState::new(Config::for_tests(dir.path()));
    let app = router(state);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/v1/nearby?lat={LAT}&lon={LON}&category=coffee"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "busy");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no data")
    );

    // `/status` still answers, and says so.
    let response = app
        .oneshot(
            Request::builder()
                .uri("/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["status"], "no_data");
    assert_eq!(body["partitions"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn unknown_paths_404() {
    let api = api();
    let (status, _) = get(&api, "/v1/teleport").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = get(&api, "/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn reload_picks_up_a_new_generation() {
    let dir = data_dir();
    let config = Config::for_tests(dir.path());
    // 2026-06-15T20:00Z is Monday 13:00 in Vancouver (PDT).
    let clock: Arc<dyn Clock> = Arc::new(FixedClock(
        "2026-06-15T20:00:00Z".parse::<DateTime<Utc>>().unwrap(),
    ));
    let state = AppState::with_clock(config, clock);
    state.install(Geocoder::open(dir.path(), GeocoderConfig::default()).unwrap());
    let api = Api {
        app: router(state.clone()),
        _data: dir,
    };

    let (status, body) = get(&api, "/v1/place/N/9").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let mut places = places();
    places.push(place(
        9, "amenity", "cafe", "New Cafe", 49.2830, -123.1200, None,
    ));
    geors_index::write_partition_from_places(
        api._data.path(),
        "ca",
        Some("Canada".into()),
        "test",
        &places,
        admins(),
    )
    .unwrap();
    geors_core::storage::bump_generation(api._data.path()).unwrap();

    assert!(state.refresh().unwrap(), "the generation changed");
    let (status, body) = get(&api, "/v1/place/N/9").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["place"]["name"], "New Cafe");
    // A second poll finds nothing new.
    assert!(!state.refresh().unwrap());
}
