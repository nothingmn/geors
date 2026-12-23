# 05 — HTTP API reference, for a program calling it

The contract of the geors HTTP service at `http://10.0.0.242:2322`, written for an agent or
service that calls it programmatically: every route, every parameter, every response property,
the rules behind them, the failure modes, and the recipes that work.

Read in this order: §0 for the facts needed to build a URL, §1 for what is common to all
endpoints, §2 for the route itself, §10–§12 for what comes back and what the numbers mean.

**Provenance.** Everything here was read from the checkout at `/home/robchartier/geo/geors` on
10.0.0.242 (branch `feat/place-details`, commit `ea92c28`), cited as `file:line`. The fork's new
place-detail properties (§10.2) are **implemented at that commit** — in the model, the stored
document, the importer and the GeoJSON builder — so the field list, source keys and JSON types
below are read from the code, not taken from the locked list in
`playbooks/02-requirements-map.md:96-109`. The on-disk format version is **9**, the image
`geors:local` on 10.0.0.242 was built from this checkout (built 2026-12-21 09:34 MST, 71 s after
the commit) and **partitions must be (re)imported by this build**: a partition written by an older
one is refused at load, not read with the new fields missing (§10.2).

One caveat, marked where it appears:

- Worked responses are **composed from the code that builds them**
  (`crates/geors/src/geojson.rs:59-148`), not captured from a live instance: the container is not
  running when this was written (`curl http://127.0.0.1:2322/status` on 10.0.0.242 → `connection
  refused`, 2026-12-21 09:35 MST). Property sets, omission rules and number rounding are exact;
  the concrete values are illustrative.

---

## 0. Operational facts

| Fact | Value |
|---|---|
| Host | **10.0.0.242** (donatello) |
| Port | **2322** |
| Base URL | **`http://10.0.0.242:2322`** |
| Transport | Plain HTTP/1.1 (axum + hyper). No TLS, no HTTP/2 upgrade, no compression layer. |
| Exposure | LAN only. The container publishes `0.0.0.0:2322:2322` on 10.0.0.242 (`/home/robchartier/geo/deploy/docker-compose.yml`); nothing about it is reachable from outside that network. |
| Authentication | **None.** No key, token, header or query parameter is read. |
| Rate limiting | None. |
| CORS | Permissive when `[api] cors = true` — the deployed config sets it true (`/home/robchartier/geo/deploy/geors.toml`), so any origin, method and request header is allowed (`crates/geors-api/src/lib.rs:70-74`). |
| Data coverage | Partitions `ca` and `us` — **whole countries**, one partition per country, imported from `geofabrik:north-america/canada` and `geofabrik:north-america/us` (`playbooks/03-deployment-design.md:75-79`). No sub-national partitions (`ca@alberta`, `us@washington`) in this deployment. |
| Data directory | `/home/robchartier/geo/data` on 10.0.0.242, mounted at `/data` in the container. |
| Deploy directory | `/home/robchartier/geo/deploy` on 10.0.0.242 (compose file, config, `update.sh`, logs). |
| Build | Image `geors:local`, built from `/home/robchartier/geo/geors` at commit `ea92c28`; reported version `0.1.0` (`crates/geors-api/Cargo.toml:3`, surfaced as `/status.version`). |
| On-disk format | **9** (`crates/geors-core/src/storage.rs:31`). A partition written by an earlier build is refused at load, so the data directory must be imported by this build (§10.2). |
| Metrics | `GET /metrics`, Prometheus text exposition format 0.0.4. |
| Health probe | There is no `/health`. Use `GET /status` (§8). |

A second host, 10.0.0.177 (robs-garage-floater), is not part of this service.

**The address register is not part of this service.** The **Statistics Canada National Address
Register** (June 2026 edition) is loaded by the *sidecar* on `:2323`, and it is what puts an
`address_point` on that service's `/reverse` (§17.8). The engine here has no register and returns no
such member: everything in §0–§16 describes it unchanged. The register is published under the
**Statistics Canada Open Licence**, and any surface that shows one of its addresses must carry:

> Adapted from Statistics Canada's National Address Register, 2026-06. This does not constitute an
> endorsement by Statistics Canada of this product.

---

## 1. Transport and conventions

### 1.1 Methods and routes

Every route is registered with `get` only (`crates/geors-api/src/lib.rs:56-75`):

| Method | Path | Purpose | Success body |
|---|---|---|---|
| GET | `/search` | forward geocode, filtered/spatial search | GeoJSON `FeatureCollection` |
| GET | `/api` | **alias of `/search`**, Photon-compatible | GeoJSON `FeatureCollection` |
| GET | `/reverse` | what is at a point | GeoJSON `FeatureCollection` |
| GET | `/nearest` | exact k nearest places, no text query | GeoJSON `FeatureCollection` |
| GET | `/lookup` | places by OSM id / Nominatim `place_id` | GeoJSON `FeatureCollection` |
| GET | `/contains` | administrative areas containing a point | GeoJSON `FeatureCollection` |
| GET | `/status` | partitions, generation, source state | JSON object (not GeoJSON) |
| GET | `/metrics` | Prometheus text | `text/plain; version=0.0.4; charset=utf-8` |

Paths are matched exactly: no trailing slash, no case folding. Any other method on a known path
is answered 405, any unknown path 404, neither with a JSON body (axum defaults; the bodies were
not observed on this instance — `(unverified)`).

`/search` and `/api` are the same handler and share one metrics bucket called `search`
(`crates/geors-api/src/metrics.rs:41`).

### 1.2 Content types

- GeoJSON routes: `Content-Type: application/json` (axum's `Json` responder).
- `/status`: `application/json`.
- `/metrics`: `text/plain; version=0.0.4; charset=utf-8` (`crates/geors-api/src/lib.rs:88-96`).

### 1.3 Query-string rules

- Parameters are `application/x-www-form-urlencoded`, matched case-sensitively, repeated values not
  supported except for `osm_tag` (§11.2).
- **Unknown parameters are silently ignored.** The parameter structs are plain
  `serde::Deserialize` without `deny_unknown_fields` (`crates/geors-api/src/params.rs:13-57`), so
  `?latitude=49.2` or `?qu=coffee` produce a normal response as if the parameter were absent. A
  misspelled parameter is the most likely way to get an unexpected result; check the parameter
  name against §3–§7 before debugging the query.
- A value of the wrong type (`limit=abc`, `lat=49,2`) makes the whole query fail with **400** and
  a body like `{"error": "Failed to deserialize query string: ..."}` — the message is axum's
  rejection text, forwarded verbatim (`crates/geors-api/src/error.rs:29-33`); the exact wording
  was not observed `(unverified)`.
- Booleans are `true` / `false`.
- Coordinates: `lat` in `[-90, 90]`, `lon` in `[-180, 180]`; out of range is a 400, not a clamp
  (`crates/geors/src/request.rs:331-340`).
- `lat` and `lon` must be given **together**; one without the other is a 400
  (`crates/geors-api/src/params.rs:86-94`).
- Empty or whitespace-only values are treated as absent for `q`, `layers`, `country`, `osm_ids`
  (`crates/geors-api/src/params.rs:121-127,152`).

### 1.4 Error body

Every error, on every route, is:

```json
{"error": "message text"}
```

with status **400** for bad input and **500** for internal failures
(`crates/geors-api/src/error.rs:49-52`). There is no error code field, no `type`, no request id.
The two classes are mapped in `crates/geors-api/src/error.rs:35-46`: a `CountryNotLoaded` (a
request naming a country with no partition) is a **400**, an index failure is a **500** whose text
is prefixed `internal error: `.

Practical rule: a 400 means "the request was wrong, fix the query". A 500 means "the loaded data
could not answer" — retry once, then report it; it is not fixed by changing parameters.

### 1.5 GeoJSON envelope

`{"type":"FeatureCollection","features":[...]}` — no `bbox`, no `crs`, no `count`, no metadata of
any kind (`crates/geors/src/geojson.rs:107-112`). A query that matches nothing returns
`{"type":"FeatureCollection","features":[]}` with status **200**. There is no way to distinguish
"no matches" from "wrong filter" except by loosening the filter.

Property keys are serialised in alphabetical order, because `serde_json`'s default map is ordered
by key. Do not depend on it; parse by name.

Coordinates are `[lon, lat]` (GeoJSON order), rounded to 7 decimals — about 1 cm
(`crates/geors/src/geojson.rs:36-38`).

---

## 2. Route summary — which endpoint for which question

| Question | Route | Ordering |
|---|---|---|
| Free-text / address → places | `/search?q=…` | relevance score, descending |
| Free-text, biased to where the caller is | `/search?q=…&lat&lon` | relevance × proximity, descending |
| Everything inside a box or radius, no text | `/search?lat&lon&radius=…` or `?bbox=…` | distance ascending (with `lat`/`lon`), importance descending (bbox only) |
| What is at this coordinate (address-like) | `/reverse?lat&lon` | distance ascending |
| The k nearest places of a category, exactly | `/nearest?lat&lon&layers=poi&osm_tag=…` | distance ascending |
| Fetch specific objects by id | `/lookup?osm_ids=…` | request order |
| Which city/county/state/country contains this point | `/contains?lat&lon` | most specific first |
| Is the service up, and which data is loaded | `/status` | — |
| Numbers for monitoring | `/metrics` | — |

`/nearest` has **no text search**. A chain name ("the nearest Starbucks") is answered
approximately by `/search?q=starbucks&lat&lon&radius=…`; see §11.9.

---

## 3. `GET /search` (alias `GET /api`)

The only endpoint with a text query. Also the only one that works with no text at all.

### 3.1 Parameters

| Param | Type | Required | Default | Validation | Notes |
|---|---|---|---|---|---|
| `q` | string | no — but one of `q`, `lat`+`lon`, `bbox` must be present | — | whitespace-only counts as absent | free text; `autocomplete` applies to the last word |
| `lat` | float | with `lon` | — | `[-90, 90]` | focus point: biases ranking and is the centre for `radius` |
| `lon` | float | with `lat` | — | `[-180, 180]` | |
| `radius` | float (m) | no | — | `> 0`, finite, `<= 500000`; **requires `lat`+`lon`** | hard filter: places within this distance of the focus |
| `bbox` | string | no | — | exactly 4 numbers `min_lon,min_lat,max_lon,max_lat`; each in range; `min <= max` | hard filter |
| `country` | csv | no | all loaded | ISO 3166-1 alpha-2, any case, 2 letters | e.g. `ca`, `ca,us` |
| `layers` | csv | no | all nine | one of `house, poi, street, locality, district, city, county, state, country` (aliases in §11.1) | e.g. `poi,street` |
| `osm_tag` | repeatable csv | no | no filter | `key`, `key:value`, `:value`, optional leading `!` | grammar in §11.2 |
| `limit` | int | no | `10` (`default_limit`) | `1..=50` (`max_limit`) | |
| `lang` | string | no | none | free; unmatched falls back | name language, e.g. `en`, `fr` |
| `autocomplete` | bool | no | `true` | | last word treated as a prefix unless `q` ends with a space |
| `geometry` | string | no | `point` | `point` or `full` | `full` returns lines/polygons and moves the centre to a `center` property |

### 3.2 How the parameters interact

- `q` present → text search. `lat`/`lon` then only bias ranking and act as the `radius` centre
  (`crates/geors-api/src/params.rs:153-165`).
- `q` absent, `lat`+`lon` present → places around the point, **nearest first**, delegating to the
  exact k-NN path with no distance cap unless `radius` is given
  (`crates/geors-index/src/engine.rs:376-390`).
- `q` absent, only `bbox` → places intersecting the box, **most important first**
  (`engine.rs:599-637`).
- `q` absent and no `lat`/`lon`/`bbox` → **400** `provide a query 'q', a location ('lat'/'lon'),
  or a 'bbox'` (`crates/geors-api/src/params.rs:157-161`).
- `bbox` and `radius` together are **intersected**, not unioned: only places inside both pass
  (`engine.rs:363-372`).
- `q` of only punctuation (e.g. `q=(` while typing) has no tokens; with no spatial filter the
  answer is a **200 with an empty collection**, not an error (`engine.rs:370-378`).
- `osm_tag` is applied to the loaded documents, not inside the text index, so a text query with a
  tag filter scores a wider candidate set first (`limit*50`, clamped to `200..=2000`, versus
  `limit*5` clamped to `20..=200` without tags — `engine.rs:394-400`) and then drops non-matching
  hits (`engine.rs:542`). A rare category combined with a common word can therefore return **fewer
  than `limit`** results even though more exist further down the ranking. For an exhaustive
  category query use the no-text form or `/nearest`.

### 3.3 Errors

| Condition | Status | `error` text |
|---|---|---|
| No `q`, no point, no bbox | 400 | `provide a query 'q', a location ('lat'/'lon'), or a 'bbox'` |
| `lat` without `lon` (or reverse) | 400 | `'lat' and 'lon' must be given together` |
| Coordinates out of range | 400 | `coordinates out of range: lat=… must be in [-90, 90], lon=… in [-180, 180]` |
| `radius` without a point | 400 | `'radius' requires 'lat' and 'lon'` |
| `radius <= 0` or not finite | 400 | `a radius must be a positive number of metres` |
| `radius > 500000` | 400 | `'radius' must be at most 500000 metres` |
| `limit=0` | 400 | `'limit' must be at least 1` |
| `limit > 50` | 400 | `'limit' must be at most 50` |
| Unknown layer | 400 | `unknown layer 'planet' (expected one of: house, poi, street, locality, district, city, county, state, country)` |
| Bad country code | 400 | `invalid country code 'DEU' (expected ISO 3166-1 alpha-2, e.g. DE)` |
| Country not loaded | 400 | `country 'fr' is not loaded (loaded: ca, us)` |
| Bad `bbox` | 400 | `bbox '…' must be four numbers: min_lon,min_lat,max_lon,max_lat` (also `must have exactly four values`, `has coordinates out of range`, `has min greater than max`) |
| Bad `geometry` | 400 | `invalid geometry 'foo' (expected 'point' or 'full')` |
| Bad `osm_tag` | 400 | `invalid osm_tag '…' (expected key, key:value or :value, optionally with a leading '!')` |

Sources: `crates/geors-api/src/params.rs:59-119,144-181`, `crates/geors/src/request.rs:331-370`,
`crates/geors-index/src/engine.rs:316-340`, `crates/geors-core/src/geom.rs:184-205`.

### 3.4 Worked example — forward geocode

```sh
curl 'http://10.0.0.242:2322/search?q=510+west+georgia+st+vancouver&limit=2&lang=en'
```

```json
{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1180421, 49.2827912] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "extent": [-123.1181042, 49.2827501, -123.1179801, 49.2828324],
        "housenumber": "510",
        "importance": 0.1,
        "name": "510 West Georgia Street",
        "osm_id": 42971434,
        "osm_key": "addr",
        "osm_type": "N",
        "osm_value": "housenumber",
        "postcode": "V6B 1Z6",
        "score": 41.7328,
        "state": "British Columbia",
        "street": "West Georgia Street",
        "type": "house"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1183412, 49.2826104] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "extent": [-123.1290011, 49.2778103, -123.1084203, 49.2871902],
        "importance": 0.25,
        "name": "West Georgia Street",
        "osm_id": 118665511,
        "osm_key": "highway",
        "osm_type": "W",
        "osm_value": "primary",
        "postcode": "V6B",
        "score": 12.9417,
        "state": "British Columbia",
        "type": "street"
      }
    }
  ]
}
```

Note what is **absent**: no `distance` (no location was given), no `district`, no `countrycode`
fallback needed, no `center` (that appears only with `geometry=full`). `score` is BM25-derived and
comparable only within one response; `importance` is the place's static prior (§11.4).

Concrete `osm_id`/`osm_key`/`osm_value` values in the examples are illustrative — they are
whatever the source OSM object carries.

---

## 4. `GET /reverse` — what is at this point

| Param | Type | Required | Default | Validation | Notes |
|---|---|---|---|---|---|
| `lat` | float | **yes** | — | `[-90, 90]` | |
| `lon` | float | **yes** | — | `[-180, 180]` | |
| `radius` | float (m) | no | **1000** (`reverse_radius_m`) | `> 0`, `<= 500000` | search radius around the point |
| `limit` | int | no | **1** | `1..=50` | |
| `layers` | csv | no | **`house,poi,street,locality`** | as `/search` | an explicitly empty value falls back to the default set, not "all layers" (`crates/geors/src/request.rs:186-193`) |
| `country` | csv | no | all loaded | as `/search` | |
| `osm_tag` | repeatable csv | no | no filter | as `/search` | |
| `lang` | string | no | none | | |
| `geometry` | string | no | `point` | | |

Behaviour: exact best-first k-NN (`crates/geors-index/src/engine.rs:701-803`), results in
**ascending distance**. Distance to a street or river is measured to its **line geometry**, not to
its centre; everything else is measured to its centre point, polygons included
(`crates/geors-index/src/partition.rs:324-334`). `lat`/`lon` are required; a
missing one is `'lat' and 'lon' are required` with 400 (`params.rs:96-98,192`).

`q`, `bbox` and `autocomplete` are not parameters of this route and are **silently ignored** if
sent.

**On the sidecar's `:2323` this route carries one extra member.** The same `/reverse`, answered by
`geors-sidecar`, returns the identical `FeatureCollection` with a **foreign member `address_point`** at
the top level, beside `features` — the civic address from the Statistics Canada register within 50 m
of the coordinate, or `null` when none is (and `null` when no register is loaded):

```json
{
  "type": "FeatureCollection",
  "features": [ { "..." : "unchanged, as §4.1" } ],
  "address_point": {"housenumber": "1918", "street": "Haro Street", "unit": "101",
                    "city": "Vancouver", "county": null, "state": "British Columbia",
                    "postcode": "V6G 1H6", "country": "Canada", "country_code": "ca",
                    "lat": 49.291842, "lon": -123.138762, "distance_m": 21.4,
                    "source": "StatsCan NAR 2026-06"}
}
```

A GeoJSON consumer that does not know the member ignores it, which is why the raw contract stays
backwards compatible; the member's own rules are in §17.8. **The engine on `:2322` is unchanged**: it
has no register and returns no `address_point`, and nothing about the example below changes. The one
other difference on that port is the error body (§17.16).

### 4.1 Worked example

```sh
curl 'http://10.0.0.242:2322/reverse?lat=49.2827&lon=-123.1207&radius=100'
```

```json
{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1206812, 49.2826911] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "distance": 12.4,
        "housenumber": "700",
        "importance": 0.1,
        "name": "700 West Georgia Street",
        "osm_id": 5512390112,
        "osm_key": "addr",
        "osm_type": "N",
        "osm_value": "housenumber",
        "postcode": "V7Y 1A1",
        "score": 0.99999,
        "state": "British Columbia",
        "street": "West Georgia Street",
        "type": "house"
      }
    }
  ]
}
```

`distance` is metres, rounded to one decimal (`crates/geors/src/geojson.rs:86`). `score` on this
route is the proximity factor of the distance, in `[1-location_bias, 1]`
(`engine.rs:791-796`, `crates/geors-rank/src/lib.rs:52-57`) — it is **not** comparable with a
`/search` score.

---

## 5. `GET /nearest` — exact k nearest, no text

| Param | Type | Required | Default | Validation | Notes |
|---|---|---|---|---|---|
| `lat` | float | **yes** | — | `[-90, 90]` | |
| `lon` | float | **yes** | — | `[-180, 180]` | |
| `limit` | int | no | **5** | `1..=50` | |
| `radius` | float (m) | no | **none** (any distance) | `> 0`, `<= 500000` | optional upper cap |
| `layers` | csv | no | **all layers** | as `/search` | unlike `/reverse`, no default subset |
| `country` | csv | no | all loaded | | |
| `osm_tag` | repeatable csv | no | no filter | applied **during** the k-NN walk, so the k returned are the k nearest of that category (`engine.rs:737,772`) | |
| `lang` | string | no | none | | |
| `geometry` | string | no | `point` | | |

There is **no `q`**. This endpoint cannot search by name or brand. Ordering is exact distance,
ascending; `distance` is always present.

### 5.1 Worked example — three cafés nearest a point

```sh
curl 'http://10.0.0.242:2322/nearest?lat=49.2827&lon=-123.1207&layers=poi&osm_tag=amenity:cafe&limit=3'
```

```json
{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1209111, 49.2828402] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "distance": 18.7,
        "importance": 0.2,
        "name": "Caffè Artigiano",
        "osm_id": 1877362233,
        "osm_key": "amenity",
        "osm_type": "N",
        "osm_value": "cafe",
        "postcode": "V7Y 1K8",
        "score": 0.99907,
        "state": "British Columbia",
        "street": "West Georgia Street",
        "type": "poi"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1192004, 49.2831501] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "distance": 42.1,
        "importance": 0.2,
        "name": "Trees Organic Coffee",
        "osm_id": 4412901882,
        "osm_key": "amenity",
        "osm_type": "N",
        "osm_value": "cafe",
        "postcode": "V7Y 1G5",
        "score": 0.98739,
        "state": "British Columbia",
        "street": "Granville Street",
        "type": "poi"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1223301, 49.2819903] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "distance": 96.8,
        "importance": 0.2,
        "name": "Blenz Coffee",
        "osm_id": 9204177001,
        "osm_key": "amenity",
        "osm_type": "N",
        "osm_value": "cafe",
        "postcode": "V6Z 1S4",
        "score": 0.97116,
        "state": "British Columbia",
        "street": "Robson Street",
        "type": "poi"
      }
    }
  ]
}
```

---

## 6. `GET /lookup` — by OSM id

| Param | Type | Required | Default | Validation | Notes |
|---|---|---|---|---|---|
| `osm_ids` | csv | **yes** | — | each `N<digits>`, `W<digits>`, `R<digits>` (case-insensitive) or `P<digits>` (Nominatim `place_id`); at most **50** ids | `N`=node, `W`=way, `R`=relation, `P`=Nominatim place_id |
| `country` | csv | no | all loaded | | narrows which partitions are searched |
| `lang` | string | no | none | | |
| `geometry` | string | no | `point` | | |

Results come back **in request order**; unknown ids are silently **skipped** — the response can
be shorter than the request, and the caller must match features by `osm_type`/`osm_id`, not by
position (`engine.rs:805-871,875-897`). A merged street (segments with one name in one city joined
into one place, `docs/architecture.md:98-103`) is found by the id of **any** of its ways
(`engine.rs:861-863`). `P<id>` works only for data imported from a Nominatim/Photon dump.

There is no `q`, `lat`, `lon`, `radius`, `bbox`, `layers`, `limit` or `osm_tag` on this route; all
are ignored if sent.

### 6.1 Worked example

```sh
curl 'http://10.0.0.242:2322/lookup?osm_ids=N42971434,W118665511,N1'
```

```json
{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1180421, 49.2827912] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "housenumber": "510",
        "importance": 0.1,
        "name": "510 West Georgia Street",
        "osm_id": 42971434,
        "osm_key": "addr",
        "osm_type": "N",
        "osm_value": "housenumber",
        "postcode": "V6B 1Z6",
        "score": 1.0,
        "state": "British Columbia",
        "street": "West Georgia Street",
        "type": "house"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1183412, 49.2826104] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "extent": [-123.1290011, 49.2778103, -123.1084203, 49.2871902],
        "importance": 0.25,
        "name": "West Georgia Street",
        "osm_id": 118665511,
        "osm_key": "highway",
        "osm_type": "W",
        "osm_value": "primary",
        "postcode": "V6B",
        "score": 1.0,
        "state": "British Columbia",
        "type": "street"
      }
    }
  ]
}
```

Two features for three ids: `N1` does not exist in the loaded data and was skipped. `score` is a
constant `1.0` on this route (`engine.rs:832,854`) and `distance` is never present.
On this route `countrycode` fell back to the partition code only if the place had no country of
its own (`engine.rs:150-182`).

---

## 7. `GET /contains` — administrative areas containing a point

| Param | Type | Required | Default | Validation | Notes |
|---|---|---|---|---|---|
| `lat` | float | **yes** | — | `[-90, 90]` | |
| `lon` | float | **yes** | — | `[-180, 180]` | |
| `layers` | csv | no | all area layers | only **area** layers: `locality, district, city, county, state, country` | `house`, `poi`, `street` are rejected |
| `country` | csv | no | all loaded | | |
| `lang` | string | no | none | | |
| `geometry` | string | no | `point` | | |

Result order is **most specific first**: lowest layer first (`locality` < `district` < `city` <
`county` < `state` < `country`, the enum order in `crates/geors-core/src/layer.rs:11-21`), and
within one layer the smallest area first (`engine.rs:696`). Typical answer for a downtown point:
city, county, state, country — locality and district only where the extract has them.

Containment uses the **stored simplified outlines** (~1 m tolerance for small areas, tens of
metres for countries), so a point right on a border can land on either side
(`docs/api.md:117-118`). `distance` is `0.0` on every feature of this route (`engine.rs:689`),
`score` is `0.0`.

Cost: the first `/contains` request for a country builds an in-memory index of that country's
area polygons — seconds for the first call (under 2 s for Germany per `docs/api.md:119-120`),
about a millisecond afterwards. It is built once per partition per process
(`crates/geors-index/src/partition.rs:336-386`).

### 7.1 Worked example

```sh
curl 'http://10.0.0.242:2322/contains?lat=49.2827&lon=-123.1207&lang=en'
```

```json
{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.113952, 49.2608724] },
      "properties": {
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "distance": 0.0,
        "importance": 0.55,
        "name": "Vancouver",
        "osm_id": 1852574,
        "osm_key": "place",
        "osm_type": "R",
        "osm_value": "city",
        "score": 0.0,
        "state": "British Columbia",
        "type": "city"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-122.9331, 49.2452] },
      "properties": {
        "country": "Canada",
        "countrycode": "CA",
        "distance": 0.0,
        "importance": 0.6,
        "name": "Metro Vancouver Regional District",
        "osm_id": 1135139,
        "osm_key": "boundary",
        "osm_type": "R",
        "osm_value": "administrative",
        "score": 0.0,
        "state": "British Columbia",
        "type": "county"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-124.7483, 52.9886] },
      "properties": {
        "country": "Canada",
        "countrycode": "CA",
        "distance": 0.0,
        "importance": 0.8,
        "name": "British Columbia",
        "osm_id": 390867,
        "osm_key": "boundary",
        "osm_type": "R",
        "osm_value": "administrative",
        "score": 0.0,
        "type": "state"
      }
    },
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-110.0, 58.0] },
      "properties": {
        "countrycode": "CA",
        "distance": 0.0,
        "importance": 1.0,
        "name": "Canada",
        "osm_id": 1362146,
        "osm_key": "place",
        "osm_type": "R",
        "osm_value": "country",
        "score": 0.0,
        "type": "country"
      }
    }
  ]
}
```

The geometries above are the areas' **centres** (`geometry=point` default). Add
`geometry=full` to get each boundary as a Polygon/MultiPolygon with the centre moved to a
`center` property — the usual choice when the caller wants to draw the result.

---

## 8. `GET /status` — what is loaded

No parameters. Returns a plain JSON object, not GeoJSON
(`crates/geors-api/src/lib.rs:175-235`).

### 8.1 Schema, field by field

| Field | Type | Meaning |
|---|---|---|
| `status` | string | Always `"ok"`. Present so a probe can check one field; it does not reflect data state. |
| `version` | string | Build version, e.g. `"0.1.0"` — the crate version compiled into the binary (`lib.rs:229`). |
| `generation` | string or absent | The exact contents of `<data>/GENERATION` at the moment the data was **loaded** (`lib.rs:193-194`). Absent if the file did not exist. Format is `"<unix_seconds>.<nanoseconds>"` (`crates/geors-core/src/storage.rs:61-70`). This is the reload marker — see §13. |
| `loaded_unix` | integer | Unix seconds when this process opened the current data (`lib.rs:231`, `crates/geors/src/geocoder.rs:66-75`). Changes on every reload. |
| `partitions` | array | One object per loaded partition, sorted by directory name (`crates/geors-index/src/engine.rs:1011-1028`). Empty array if nothing is loaded — but the process does not start with no partitions at all; `Engine::open` fails with `no partitions found in '…'` (`engine.rs:249-256`). |
| `partitions[].partition` | string | Directory name: the country code (`ca`, `us`), or `<cc>@<source>` for a further part of a country split between sources (`lib.rs:177-181`, `storage.rs:126-134`). |
| `partitions[].country_code` | string | Lowercase ISO code of the partition (`ca`). |
| `partitions[].country_name` | string or absent | Readable country name from the partition metadata, when the import recorded one (`storage.rs:107-108`). |
| `partitions[].places` | integer | Number of places in the partition. |
| `partitions[].layers` | object | Places per layer, e.g. `{"city": 412, "house": 812340, …}`. Keys are the nine layer names; layers with no places may be absent. Sorted by key. |
| `partitions[].bbox` | array of 4 floats | `[min_lon, min_lat, max_lon, max_lat]` — GeoJSON bbox order, **not** Photon's (`lib.rs:213-218`). |
| `partitions[].source` | string | The file the partition was imported from (a path or URL). Changes when a diff update rewrites the base file. |
| `partitions[].created_unix` | integer | Unix seconds of the import that wrote this partition. |
| `sources` | array or absent | The `sources` array of `<data>/sources.json` verbatim (`lib.rs:223-226`). **Omitted entirely** when the file is missing or unreadable. One object per tracked source. |
| `sources[].name` | string | Source name, as used by `geors update --sources`. |
| `sources[].location` | string | URL or absolute path of the extract. |
| `sources[].format` | string | `"pbf"` or `"dump"` (`crates/geors-update/src/source.rs:16-23`). |
| `sources[].countries` / `all_countries` / `default_country` | array / bool / string | Import flags stored with the source; only those that were set are serialised. |
| `sources[].diffs` | bool | Whether replication diffs are applied to a kept base PBF. |
| `sources[].importance` | string or absent | Path of the Wikipedia importance file used for this source. |
| `sources[].state.version` | object or absent | Version last imported: `sequence`, `timestamp`, `md5`, `etag`, `last_modified`, `size`, `mtime` — only the fields the source publishes. |
| `sources[].state.partitions` | array of strings | Partition directories this source wrote. |
| `sources[].state.imported_at` / `checked_at` | integer or absent | Unix seconds of the last import / last upstream check. |
| `sources[].state.last_error` | string or absent | **The field to watch**: the last update error, cleared on the next success (`source.rs:99-115`, `crates/geors-update/src/lib.rs:383`). |
| `sources[].state.base` | string or absent | Local PBF that diffs are applied to. |
| `sources[].state.replication` | object or absent | `{base_url, sequence, timestamp}` of the base file's replication state. |

Note that `/status` reports **loaded** state, not on-disk state: a partition directory rewritten a
second ago still shows its old numbers until the watcher reloads (≤ `watch_interval`, §13).

**What this deployment actually loads, read 2026-12-21 13:2x MST** — not a schema illustration, the
real answer, identical on `:2322` and `:2323`:

| `partition` | `country_name` | `places` | what it is |
|---|---|---|---|
| `ca` | Canada | **40,548,834** | whole Canada, imported from `canada-latest.osm.pbf` |
| `fr` | France | **4,307** | **incidental** — see below |
| `us` | United States | **49,729,495** | whole USA, imported from `us-latest.osm.pbf` |

`generation` at that read: **`1797874200.550951907`**, the same on both ports. Compare that field
first whenever the two services are suspected of disagreeing about the data: equal `generation` and
equal `places` per partition means one index, and any disagreement is then the service, not the data.

**`fr` is not a mistake and is not to be cleaned up.** It is a 4,307-place sliver that came along with
the Canada extract — its own `source` field reads `canada-latest.osm.pbf`, and its bbox
`[-56.5155, 46.7300, -56.1017, 47.1431]` is Saint-Pierre-et-Miquelon, French territory inside the
Canadian extract's bbox. It is genuinely in the index, so a `/contains` or `/reverse` at those
coordinates answers from it. Do not expect `ca@alberta`, `us@washington` or `us@oregon`: those part
extracts were abandoned on 2026-12-21 in favour of whole countries.

### 8.2 Worked example

```sh
curl -s 'http://10.0.0.242:2322/status'
```

```json
{
  "status": "ok",
  "version": "0.1.0",
  "generation": "1797891247.418332091",
  "loaded_unix": 1797891302,
  "partitions": [
    {
      "partition": "ca",
      "country_code": "ca",
      "country_name": "Canada",
      "places": 12874311,
      "layers": {
        "city": 5210,
        "county": 293,
        "district": 1184,
        "house": 8140223,
        "locality": 41120,
        "poi": 4210884,
        "state": 13,
        "street": 471204,
        "country": 1
      },
      "bbox": [-141.0027, 41.6751, -52.6194, 83.1139],
      "source": "/data/.base/geofabrik:north-america-canada.osm.pbf",
      "created_unix": 1797891180
    },
    {
      "partition": "us",
      "country_code": "us",
      "country_name": "United States",
      "places": 31200417,
      "layers": {
        "city": 29443,
        "county": 3143,
        "district": 218,
        "house": 18490221,
        "locality": 61142,
        "poi": 11820442,
        "state": 56,
        "street": 641772,
        "country": 1
      },
      "bbox": [-179.2311, 17.8315, 179.8597, 71.4411],
      "source": "/data/.base/geofabrik:north-america-us.osm.pbf",
      "created_unix": 1797891214
    }
  ],
  "sources": [
    {
      "name": "canada",
      "location": "https://download.geofabrik.de/north-america/canada-latest.osm.pbf",
      "format": "pbf",
      "diffs": true,
      "importance": "/data/.importance/wikimedia-importance.csv.gz",
      "state": {
        "version": {
          "sequence": 4127,
          "timestamp": "2026-12-12T21:21:05Z",
          "md5": "4f1c0a2de5c7b1f0e2a7c39d1b6f8e04"
        },
        "partitions": ["ca"],
        "imported_at": 1797891180,
        "checked_at": 1797891290,
        "base": "/data/.base/canada.osm.pbf",
        "replication": {
          "base_url": "https://download.geofabrik.de/north-america/canada-updates",
          "sequence": 4127,
          "timestamp": 1797876000
        }
      }
    }
  ]
}
```

Counts and sequence numbers above are illustrative; the field set is not.

---

## 9. `GET /metrics` — Prometheus

Text format 0.0.4, one block per metric with `# HELP` and `# TYPE`
(`crates/geors-api/src/metrics.rs:70-184`). Seven endpoint labels exist, fixed at compile time:
`search, reverse, nearest, lookup, contains, status, other` (`metrics.rs:15-17`). `/api` is
counted as `search`; every other path — including `/metrics` itself and 404s — as `other`
(`metrics.rs:39-50`).

| Metric | Type | Labels | Meaning |
|---|---|---|---|
| `geors_requests_total` | counter | `endpoint` | Requests per endpoint, since process start. |
| `geors_request_errors_total` | counter | `endpoint` | Responses with status ≥ 400 per endpoint. |
| `geors_request_duration_seconds` | histogram | `endpoint`, `le` | Request latency; buckets `0.001, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5`, `+Inf` (`metrics.rs:20-22`). Cumulative in the output (`metrics.rs:108-132`). |
| `geors_partitions` | gauge | — | Number of loaded partitions. |
| `geors_places` | gauge | `country`, `partition` | Places per loaded partition; a country split between sources has several partitions, so one `country` can repeat (`metrics.rs:148-155`). |
| `geors_data_loaded_timestamp_seconds` | gauge | — | Unix seconds when the current data was opened; equals `/status.loaded_unix`. |
| `geors_build_info` | gauge | `version`, `generation` | Value always `1`. `generation` is `/status.generation` with `"`, `\` and newlines removed (`metrics.rs:174-182`). |

There are no per-status-code labels, no query-text labels (deliberately: label cardinality), and
no in-flight or queue metrics. Latency is measured in the middleware around the handler, so it
includes index time but excludes connection setup.

### 9.1 Example output (trimmed to two endpoints)

```text
# HELP geors_requests_total HTTP requests by endpoint.
# TYPE geors_requests_total counter
geors_requests_total{endpoint="search"} 18422
geors_requests_total{endpoint="reverse"} 30117
geors_requests_total{endpoint="nearest"} 4402
geors_requests_total{endpoint="lookup"} 55
geors_requests_total{endpoint="contains"} 812
geors_requests_total{endpoint="status"} 1440
geors_requests_total{endpoint="other"} 96
# HELP geors_request_errors_total HTTP responses with status 4xx or 5xx by endpoint.
# TYPE geors_request_errors_total counter
geors_request_errors_total{endpoint="search"} 37
geors_request_errors_total{endpoint="reverse"} 2
geors_request_errors_total{endpoint="nearest"} 0
geors_request_errors_total{endpoint="lookup"} 0
geors_request_errors_total{endpoint="contains"} 0
geors_request_errors_total{endpoint="status"} 0
geors_request_errors_total{endpoint="other"} 4
# HELP geors_request_duration_seconds Request latency by endpoint.
# TYPE geors_request_duration_seconds histogram
geors_request_duration_seconds_bucket{endpoint="search",le="0.001"} 0
geors_request_duration_seconds_bucket{endpoint="search",le="0.0025"} 3
geors_request_duration_seconds_bucket{endpoint="search",le="0.005"} 411
geors_request_duration_seconds_bucket{endpoint="search",le="0.01"} 6120
geors_request_duration_seconds_bucket{endpoint="search",le="0.025"} 14008
geors_request_duration_seconds_bucket{endpoint="search",le="0.05"} 17204
geors_request_duration_seconds_bucket{endpoint="search",le="0.1"} 18110
geors_request_duration_seconds_bucket{endpoint="search",le="0.25"} 18401
geors_request_duration_seconds_bucket{endpoint="search",le="0.5"} 18419
geors_request_duration_seconds_bucket{endpoint="search",le="1.0"} 18420
geors_request_duration_seconds_bucket{endpoint="search",le="2.5"} 18422
geors_request_duration_seconds_bucket{endpoint="search",le="+Inf"} 18422
geors_request_duration_seconds_sum{endpoint="search"} 412.884312
geors_request_duration_seconds_count{endpoint="search"} 18422
# HELP geors_partitions Loaded country partitions.
# TYPE geors_partitions gauge
geors_partitions 2
# HELP geors_places Places per loaded partition.
# TYPE geors_places gauge
geors_places{country="ca",partition="ca"} 12874311
geors_places{country="us",partition="us"} 31200417
# HELP geors_data_loaded_timestamp_seconds When the loaded data was opened (Unix time).
# TYPE geors_data_loaded_timestamp_seconds gauge
geors_data_loaded_timestamp_seconds 1797891302
# HELP geors_build_info Version and loaded data generation (value is always 1).
# TYPE geors_build_info gauge
geors_build_info{version="0.1.0",generation="1797891247.418332091"} 1
```

---

## 10. Feature properties

One builder produces the properties for **every** endpoint (`crates/geors/src/geojson.rs:59-148`),
so the shape is identical across `/search`, `/reverse`, `/nearest`, `/lookup` and `/contains`;
only which optional fields are present differs.

### 10.1 The upstream properties (commit `ea92c28`)

| Property | Type | Always present | Meaning | Source |
|---|---|---|---|---|
| `name` | string | no | Localised name of the place; absent for most houses and for unnamed objects | `geojson.rs:64` |
| `housenumber` | string | no | House number as text (can be `12a`, `12-14`) | `geojson.rs:65` |
| `street` | string | no | Street name of the address | `geojson.rs:66` |
| `postcode` | string | no | Postal code as text | `geojson.rs:67` |
| `district` | string | no | Sub-city unit (district, suburb) from the boundary hierarchy | `geojson.rs:68` |
| `city` | string | no | City / municipality | `geojson.rs:69` |
| `county` | string | no | County / regional district | `geojson.rs:70` |
| `state` | string | no | State / province | `geojson.rs:71` |
| `country` | string | no | Country name; falls back to the partition's country name when the place has no country parent and is not itself a country (`engine.rs:175-181`) | `geojson.rs:72` |
| `countrycode` | string | **yes** | Uppercase ISO 3166-1 alpha-2 (`CA`); falls back to the partition code (`engine.rs:150-158`) | `geojson.rs:73` |
| `type` | string | **yes** | Layer name: `house`, `poi`, `street`, `locality`, `district`, `city`, `county`, `state`, `country` | `geojson.rs:74` |
| `osm_type` | string | **yes** | `N`, `W` or `R` | `geojson.rs:75` |
| `osm_id` | integer | **yes** | OSM id of the object (a merged street reports the id of one of its ways) | `geojson.rs:76` |
| `osm_key` | string | **yes** | OSM key of the classifying tag, e.g. `amenity` | `geojson.rs:77` |
| `osm_value` | string | **yes** | OSM value, e.g. `cafe` | `geojson.rs:78` |
| `extent` | array of 4 floats | no | `[min_lon, min_lat, max_lon, max_lat]` — GeoJSON bbox order, unlike Photon. Present when the object has a known extent | `geojson.rs:79-85` |
| `distance` | number | no | Metres from the query point, one decimal. Present **only when the request had a location** — a `/search` with `q` and no `lat`/`lon`, or with `bbox` only, has none; `/lookup` never has it; `/contains` always has `0.0` | `geojson.rs:86`, `engine.rs:875-897` |
| `score` | number | **yes** | Ranking score, 4 decimals. Meaning differs per endpoint — see §11.4.1 | `geojson.rs:87` |
| `importance` | number | **yes** | Static importance of the place in `[0, 1]`, 3 decimals | `geojson.rs:88` |
| `center` | array of 2 floats | no | `[lon, lat]` of the place centre. Present **only** with `geometry=full` | `geojson.rs:134-147` |

Aliases accepted in `layers` but never emitted in `type`: `housenumber` and `address` → `house`;
`other` and `venue` → `poi` (`crates/geors-core/src/layer.rs:84-106`).

### 10.2 The fork's new place-detail properties — implemented (commit `ea92c28`)

These come from branch `feat/place-details`, not from upstream, and match the locked list in
`playbooks/02-requirements-map.md:96-109`. They are **implemented at `ea92c28`**: the fields are on
`Place` (`crates/geors-core/src/model.rs:102-184`), encoded in the stored document
(`crates/geors-core/src/doc.rs:33-101`), filled from the source tags by the importer
(`crates/geors-ingest/src/lib.rs:242-276`; the keys kept are
`crates/geors-ingest/src/tags.rs:117-155`) and emitted by the one property builder every route
shares (`crates/geors/src/geojson.rs:90-132`).

**The on-disk format version is 9** (`crates/geors-core/src/storage.rs:31`), up from 8, because the
document record layout changed. Consequence for a consumer: **partitions must be (re)imported by
this build before any of these properties can exist.** A partition written by an older build does
not merely omit them — the new binary refuses to load it with the error
`partition 'ca' uses format v8 but this build expects v9; re-run 'geors import'`
(`crates/geors-index/src/partition.rs:170-176`), and a failed reload leaves the previously loaded
data in service (§13). `/status` does **not** report the format version — the ways to tell are
`format_version` in the partition's `meta.json` (`crates/geors-core/src/storage.rs:106-121`), or
simply that the detail properties appear at all.

Rules that hold for all of them:

- Returned on **every** endpoint that returns places, for every layer, wherever the tag exists —
  all five routes go through the same builder (`geojson.rs:59-148`).
- **Omitted when the source has no value** — never emitted as `null`, never as `""`. The builder
  inserts a key only for a field that is set (`put`, `geojson.rs:40-44`) and inserts
  `payment`/`diet` only when the map is not empty (`geojson.rs:126-132`). The importer trims the
  value and takes the first non-empty tag among the source keys (`Tags::first`,
  `tags.rs:199-207`).
- Values are the OSM tag text, passed through verbatim as JSON **strings**: no normalisation, no
  URL rewriting (`image` stays a link to a third-party host), no parsing of `opening_hours`. A
  boolean-looking OSM value stays the string `"yes"`; a numeric one stays the string `"120"` —
  nothing is coerced to a JSON boolean or number.
- `payment` and `diet` are the only non-string properties: objects of suffix → value, both sides
  JSON strings (`model.rs:172-179`, emitted at `geojson.rs:126-132`).
- Each costs a little space in `docs.bin` per place that carries it.

| Property | JSON type | OSM source key(s), first present wins | Meaning | Notes |
|---|---|---|---|---|
| `phone` | string | `phone`, `contact:phone` | telephone number as written | may include country code, spaces, `/` separators |
| `website` | string | `website`, `contact:website` | business URL | may be protocol-relative or lack a scheme |
| `email` | string | `email`, `contact:email` | contact address | |
| `opening_hours` | string | `opening_hours` | OSM `opening_hours` syntax, verbatim | **not parsed**; a caller that needs machine-readable hours must parse it |
| `brand` | string | `brand` | chain/brand name | indexed as a **name**, so it changes matching, ranking **and** prefixes — see §11.3 |
| `brand_wikidata` | string | `brand:wikidata` | brand identity as a Wikidata Q-id | stable chain key, e.g. `Q37158` |
| `brand_wikipedia` | string | `brand:wikipedia` | brand article, `lang:Title` form | |
| `operator` | string | `operator` | operating company | |
| `wikidata` | string | `wikidata` | the place's own Wikidata Q-id | already read for importance; now also returned |
| `wikipedia` | string | `wikipedia` | the place's own article, `lang:Title` | |
| `cuisine` | string | `cuisine` | restaurant type | OSM values are `;`-separated, e.g. `pizza;italian` |
| `wheelchair` | string | `wheelchair` | accessibility | OSM values `yes`, `no`, `limited`, `designated` |
| `takeaway` | string | `takeaway` | takeaway food offered | `yes`/`no`/`only` |
| `delivery` | string | `delivery` | delivery offered | `yes`/`no` |
| `drive_through` | string | `drive_through` | drive-through window | `yes`/`no` |
| `outdoor_seating` | string | `outdoor_seating` | outdoor seating | `yes`/`no`/`sidewalk`/`street` |
| `internet_access` | string | `internet_access` | internet for customers | `wlan`/`no`/`terminal`/`yes` |
| `air_conditioning` | string | `air_conditioning` | air conditioning | `yes`/`no` |
| `smoking` | string | `smoking` | smoking policy | `no`/`outside`/`yes`/`isolated` |
| `capacity` | string | `capacity` | seats / capacity | **string**, even when the OSM value is numeric: the field is `Option<String>` and is emitted with `as_deref()` (`model.rs:148`, `geojson.rs:114`) |
| `rooms` | string | `rooms` | number of rooms (hotels) | as `capacity` (`model.rs:150`, `geojson.rs:115`) |
| `stars` | string | `stars` | hotel star rating | as `capacity` (`model.rs:152`, `geojson.rs:116`) |
| `image` | string | `image` | URL of a representative image | third-party host; nothing is copied locally |
| `website_menu` | string | `website:menu` | menu URL | |
| `ref` | string | `ref` | official reference number | emitted under the key `ref`: the Rust field is `ref_` with `#[serde(rename = "ref")]` (`model.rs:159-160`), and the builder inserts `ref` (`geojson.rs:119`) |
| `check_date` | string | `check_date`, `survey:date` | date the data was last verified | OSM date text, `YYYY-MM-DD` in practice; not normalised |
| `level` | string | `level` | floor / level within a building | **string**: `0`, `1`, `-1`, `2;3` all come back as text (`model.rs:167`, `geojson.rs:121`) |
| `addr_unit` | string | `addr:unit`, `addr:suite` | unit / suite within the building | complements `housenumber` |
| `payment` | object | every `payment:*` key | accepted payment methods | map of method → OSM value, e.g. `{"cash":"yes","credit_cards":"yes","contactless":"yes","debit_cards":"yes"}`; keys are the tag suffix (`cash`, `credit_cards`, `debit_cards`, `contactless`, …), values the tag text, both JSON strings. A key with an empty suffix or empty value is dropped (`tags.rs:209-221`) |
| `diet` | object | every `diet:*` key | dietary options | map of diet → OSM value, e.g. `{"vegan":"yes","vegetarian":"yes","gluten_free":"no"}`; same rule, keys are the suffix (`vegan`, `vegetarian`, `gluten_free`, …) |
| `dogs` | string | `dogs` | dogs allowed | `yes`/`no`/`leashed`/`outside` |
| `reservation` | string | `reservation` | reservations accepted | `yes`/`no`/`required`/`recommended` |
| `atm` | string | `atm` | ATM on the premises | `yes`/`no` |

Type summary, from the builder rather than the tag: **every one of the 31 single-valued properties
is a JSON string** — the OSM tag text, unmodified, including values OSM treats as booleans or
numbers (`yes`, `no`, `120`, `4`, `-1`) and list values (`pizza;italian`, `2;3`). The two
exceptions are `payment` and `diet`, which are objects whose keys and values are strings. No
detail property is ever a JSON number, boolean or array.

Deliberately **not** returned, even where OSM has the tag: `operator:wikidata`, social contact
tags (facebook / instagram / twitter / youtube), `alt_name` / `official_name` / `short_name`
(searchable but not displayed), `description`, `fax`, `socket:*`, `fuel:*`, `toilets`,
`changing_table`, `heritage*`, `self_service`, `indoor_seating`, `organic`, `seasonal`, `access`,
`opening_date`, `start_date`, `beds`, `emergency`, `internet_access:fee`
(`playbooks/02-requirements-map.md:78-94`). They are dropped at ingest rather than hidden on output:
`is_relevant_key` never keeps them (`crates/geors-ingest/src/tags.rs:112-155`, test at
`tags.rs:602-638`), so they cost nothing in the document either.

### 10.3 Worked example — a place with the detail fields populated

```sh
curl 'http://10.0.0.242:2322/lookup?osm_ids=N1877362233'
```

```json
{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "geometry": { "type": "Point", "coordinates": [-123.1209111, 49.2828402] },
      "properties": {
        "addr_unit": "210",
        "air_conditioning": "yes",
        "atm": "no",
        "brand": "Caffè Artigiano",
        "brand_wikidata": "Q5017166",
        "brand_wikipedia": "en:Caffè Artigiano",
        "capacity": "48",
        "check_date": "2026-03-14",
        "city": "Vancouver",
        "country": "Canada",
        "countrycode": "CA",
        "county": "Metro Vancouver Regional District",
        "cuisine": "coffee_shop;bakery",
        "delivery": "yes",
        "diet": { "gluten_free": "limited", "vegan": "yes", "vegetarian": "yes" },
        "dogs": "leashed",
        "drive_through": "no",
        "email": "georgia@caffeartigiano.com",
        "extent": [-123.1209362, 49.2828211, -123.1208861, 49.2828593],
        "housenumber": "763",
        "image": "https://upload.wikimedia.org/wikipedia/commons/9/9c/Artigiano.jpg",
        "importance": 0.2,
        "internet_access": "wlan",
        "level": "0",
        "name": "Caffè Artigiano",
        "opening_hours": "Mo-Fr 06:00-19:00; Sa-Su 07:00-18:00",
        "operator": "Artigiano Coffee Roasters Ltd",
        "osm_id": 1877362233,
        "osm_key": "amenity",
        "osm_type": "N",
        "osm_value": "cafe",
        "outdoor_seating": "yes",
        "payment": {
          "cash": "yes",
          "cheques": "no",
          "contactless": "yes",
          "credit_cards": "yes",
          "debit_cards": "yes"
        },
        "phone": "+1 604-801-6663",
        "postcode": "V7Y 1K8",
        "ref": "CA-0042",
        "reservation": "no",
        "rooms": "0",
        "score": 1.0,
        "smoking": "no",
        "stars": "0",
        "state": "British Columbia",
        "street": "West Georgia Street",
        "takeaway": "yes",
        "type": "poi",
        "website": "https://caffeartigiano.com/locations/georgia",
        "website_menu": "https://caffeartigiano.com/menu",
        "wheelchair": "yes",
        "wikidata": "Q5017166",
        "wikipedia": "en:Caffè Artigiano"
      }
    }
  ]
}
```

This deliberately populates every field to show the full shape; **no real OSM object carries all
of them.** `rooms` and `stars` are hotel tags, `drive_through` is a fast-food tag, and a café
normally has neither. Expect a handful of these on a typical business, not thirty.

---

## 11. Semantics an agent has to know

### 11.1 Layers

Nine ordered layers, the enum order used for area specificity and importance
(`crates/geors-core/src/layer.rs:11-21`):

`house` (0) < `poi` (1) < `street` (2) < `locality` (3) < `district` (4) < `city` (5) <
`county` (6) < `state` (7) < `country` (8)

- `house` — an address point: `addr:housenumber` on a node/way, or a point interpolated along an
  `addr:interpolation` line (`docs/architecture.md:68-80`). Carries `housenumber`, `street`,
  `postcode`.
- `poi` — a named thing that is not an address: amenities, shops, tourism, leisure, offices,
  named buildings.
- `street` — a named highway, with line geometry.
- `locality` — a named place that is not an administrative area: hamlet, suburb, neighbourhood.
- `district` … `country` — administrative areas from boundaries (or, where a boundary is missing,
  from the nearest `place=*` node).

`locality` and up are the "area" layers: they are the only ones `/contains` accepts, and the only
ones indexed by polygon for containment. `layers` is a hard filter on the partition scan; an
unknown name is a 400 listing the valid ones.

### 11.2 `osm_tag` grammar

`osm_tag` filters on the place's own classifying tag — the pair returned as `osm_key`/`osm_value`,
not on arbitrary OSM tags of the object. Grammar (`crates/geors-index/src/tag_filter.rs:28-67`,
`crates/geors-api/src/params.rs:77-83`):

| Value | Rule |
|---|---|
| `amenity` | bare key: any place whose `osm_key` is `amenity`, any value |
| `amenity:cafe` | key **and** value must match exactly |
| `:cafe` | any key with value `cafe` |
| `!amenity:parking` | exclusion: drop places matching this |
| repeated, or comma-separated | one value per `osm_tag=`, or several in one value separated by commas — `osm_tag=amenity:cafe&osm_tag=shop:bakery` and `osm_tag=amenity:cafe,shop:bakery` are the same filter |

Semantics: a place passes when it matches **any** include rule (or there are none) **and** no
exclude rule. Exclusions always win (`tag_filter.rs:64-67`). Matching is exact string equality —
no prefixes, no wildcards, no case folding. An empty value (`:`, `!`) is a 400.

Because the filter runs on the loaded document, it costs one document decode per candidate:
`/nearest` and the no-text `/search` apply it before truncating (exact k), a text `/search`
applies it after scoring (§3.2, `engine.rs:542`).

### 11.3 Text search

Tokenisation splits on whitespace and punctuation, lowercases, and strips diacritics where the
analyser can (`crates/geors-index/src/text.rs:180-184`).

**Autocomplete (`autocomplete`, default `true`, `/search` only).** The **last** word is treated as
a prefix unless the query string ends with whitespace — a trailing space means "this word is
finished" (`text.rs:353-361`). `q=vadu` matches `Vaduz`; `q=vaduz ` does not treat `vaduz` as a
prefix. `autocomplete=false` disables prefixes entirely, for exact-word search.

Prefix handling, by length:

| Prefix length | Behaviour |
|---|---|
| 1–2 chars | matched only against the *major place* n-gram field — important places only (cities and up, POIs with a Wikipedia/Wikidata link, importance ≥ 0.3), so `q=m` suggests München rather than scanning millions of names (`text.rs:54,631-637`) |
| 3–12 chars | matched against the name-prefix n-gram field, one term lookup |
| > 12 chars | falls back to a dictionary scan (`text.rs:46-47`) |

**Major places first.** A single word of 3–5 characters being typed, with no location, no bbox, no
`layers` and no `osm_tag`, is first looked up among major places only; the full index is searched
only if that yields fewer hits than `limit` (`crates/geors-index/src/engine.rs:35,441-453`).

**Phases, cheapest first.** A later phase runs only when the earlier ones found **nothing**
(`engine.rs:431-436,454-459`):

| Phase | What it allows | Penalty |
|---|---|---|
| 0 | exact terms, synonym/abbreviation expansions, prefix on the last word | 1.0 |
| 1 | one typo (edit distance 1) | 1.0 |
| 2 | two typos (edit distance 2) | 1.0 |
| 3 | one word may be missing (only when the query has ≥ 2 words) | 0.5 |

Edit distance is per word: 0 for words of ≤ 3 characters and for **any word containing a digit**,
1 for 4–7 characters, 2 for 8+ (`text.rs:363-372`); a word still being typed is capped at 1
(`text.rs:386-400`). A word the index already contains as typed is not fuzzily expanded at all —
only unknown words pay for typo matching (`text.rs:718-724`).

**Synonyms and abbreviations** are data files per language (`crates/geors-index/synonyms/`,
languages af, ca, de, en, es, fr, it, nl), applied by country: in Canada and the US the English
rules apply, so `st` → `street` / `saint`, `ave` → `avenue`, `blvd` → `boulevard`. A word may
expand to a phrase. Rules are listed with `geors synonyms <words>` (`docs/configuration.md:10-34`).

**Compound splitting.** A single word of ≥ 6 characters that the index does not know is split into
2–3 parts of ≥ 3 characters (`karlmarx` → `karl marx`), up to 4 alternative splits, most parts
first; known words of ≥ 10 characters are split too (`text.rs:193-199,755-800`).

**Address context.** Every word must match in some field; fields are the name, an area's English
name (scored like the name), alternative/translated names, address context (city, state, country,
postcode) and house number. Per word only the best field counts. So `510 west georgia vancouver`
works without the street name being repeated in one field.

**A brand is a name, not a filter.** `brand` is written into the index's alternative-name field
together with the place's names, translations and `alt_name` values
(`crates/geors-index/src/text.rs:284-291`), and it is queried in the same pass as those, weighted
**2.5** against the place's own name at **3.0** (`text.rs:59-60,585-591`). Its words also go into
the prefix n-gram fields that drive autocomplete (`text.rs:292-300`). Three consequences, all
observable on `/search`:

- A café whose `name` is "Artigiano" is still found by `q=starbucks`, because the brand matches as
  an alternative name.
- It ranks **below** an otherwise similar place that carries the chain name in `name`, because the
  alternative-name weight is lower.
- While a word is being typed, the brand's prefixes suggest the place too, so `q=starb` returns it
  rather than only places whose name begins with those letters.

There is no `brand=` parameter and no way to ask for "only this chain"; filter the response on the
`brand` property instead, and see §11.9 for "nearest branch".

**Partition skipping.** Before each phase, a partition whose term dictionary cannot contain a
query word (as typed, as a synonym, split, prefix or within the typo distance) is skipped
(`engine.rs:459-473`).

### 11.4 Ranking

Score, computed while collecting candidates (`crates/geors-rank/src/lib.rs:10-16,60-66`):

```text
score = text
      × (1 + importance_weight × importance)
      × ((1 - location_bias) + location_bias × exp(-distance_m / scale_m))   # only with a focus point
      × name_match_boost
      × city_echo_penalty
```

Defaults, from the config in force (`crates/geors-rank/src/lib.rs:38-48`, mirrored in
`geors.example.toml:18-30`; the deployed instance leaves them at these values):

| Setting | Default | Effect |
|---|---|---|
| `importance_weight` | `1.0` | how much static importance multiplies the text score |
| `location_bias` | `0.6` | share of the score driven by proximity; at distance 0 the factor is 1.0, far away it approaches 0.4 |
| `location_bias_scale_km` | `20.0` | distance at which the proximity factor has decayed to 1/e |
| `exact_match_boost` | `1.6` | name equals the query |
| `prefix_match_boost` | `1.25` | name starts with the query |
| `city_echo_penalty` | `0.5` | the name matches only the query words that are also its own city/region ("long st cape town" should not return "The Westin Cape Town") |

**Where `importance` comes from.** A prior by layer — house 0.10, poi 0.20, street 0.25, locality
0.30, district 0.40, city 0.55, county 0.60, state 0.80, country 1.00
(`crates/geors-core/src/layer.rs:63-75`) — adjusted at import by the place type and population,
plus a bonus for a Wikidata link: `0.35 ×` the linked article's importance when the Wikipedia
importance file was used at import, otherwise a flat `0.1`. Above 0.9 it approaches 1 smoothly so
large places keep their order (`docs/architecture.md:68-74`, `docs/configuration.md:135-161`).
The file is Nominatim's `wikimedia-importance.csv.gz`, **required** for this deployment
(`playbooks/03-deployment-design.md:85-88`). It is an import-time input: it cannot be changed
without re-importing (`docs/configuration.md:157-158`).

**Re-ranking.** After the text scan, hits are re-scored with the exact/prefix name-match boost and
the city-echo penalty against every name the place has, then sorted by score descending
(`engine.rs:543-571`). Then near-duplicates are dropped: same layer + same name + same house number
within 1 km of each other (a town's place node and its boundary, unmerged street pieces)
(`engine.rs:968-987`).

#### 11.4.1 What `score` means per endpoint

| Endpoint / mode | `score` is |
|---|---|
| `/search` with `q` | the full formula above; comparable **only within one response** |
| `/search` with `lat`/`lon` and no `q` | proximity factor, with importance as a 0.1 % tiebreak (`engine.rs:622-626`) |
| `/search` with `bbox` only | `importance` verbatim |
| `/reverse`, `/nearest` | proximity factor of the distance, in `[0.4, 1]` with defaults |
| `/lookup` | constant `1.0` |
| `/contains` | constant `0.0` |

Never compare scores across endpoints or across queries. For "closest first", sort by `distance`
yourself or use `/nearest`.

### 11.5 Distance

- Metres, straight-line on a sphere: haversine between the query point and the place's **centre**
  (fixed-point, 1e-7 degrees ≈ 1 cm before the haversine).
- Exception: a place with **line geometry** (street, river, waterway) is measured to the nearest
  point of its **line**, part by part, skipping parts whose bounding box cannot be closer
  (`crates/geors-index/src/partition.rs:324-334`, `crates/geors-core/src/storage.rs:281-310`).
  This is why a reverse-geocode 40 m from a street's midpoint still returns that street.
- Areas (city, state, country) are measured to their **centre point**, not to their outline. A
  `/nearest` for a country returns the country whose centre is nearest, which is rarely the
  country you are standing in — use `/contains` for that question.
- `distance` appears only when the request carried a location (§10.1).

### 11.6 `geometry=full`

`geometry=point` (default) returns the place centre as a `Point`. `geometry=full`
(`crates/geors/src/geojson.rs:134-147`) returns the stored geometry and **adds a `center`
property** with `[lon, lat]`:

| Place | `geometry` with `full` |
|---|---|
| point-only (house, POI node) | `Point` — identical to `point` mode, plus `center` |
| street, river | `LineString` for one part, `MultiLineString` for several (merged streets) |
| area, building, boundary | `Polygon` for one outline, `MultiPolygon` for several parts |

Geometry is **simplified**: about 1 m tolerance for buildings, up to tens of metres for countries
(`docs/architecture.md:81-84`). Polygons keep their holes. Coordinates are rounded to 7 decimals.
Full geometry is much larger on the wire — use it only when drawing or clipping.

### 11.7 `lang`

`lang` selects localised names from OSM's `name:<lang>` tags:

- `name` on a feature → `names[lang]`, falling back to the plain `name`
  (`crates/geors-core/src/model.rs:104-108`).
- `country`, `state`, `county`, `city`, `district` → the admin unit's localised name with the same
  fallback (`model.rs:41-44`, `engine.rs:150-182`).
- `type`, `osm_key`, `osm_value`, `countrycode` are never localised.
- An unknown or absent language silently falls back to the default name; there is no error and no
  way to assert that a translation was found.

### 11.8 Countries

- `country` takes ISO 3166-1 alpha-2 codes, **any case** (`CA`, `ca`, `Ca` all work), normalised to
  lowercase; anything that is not two ASCII letters is a 400 (`normalize_country_code`,
  `crates/geors-core/src/lib.rs:25-32`).
- Comma-separated for several: `country=ca,us`. Semantics are OR: any listed country.
- An ISO code that is valid but has **no loaded partition** is a 400 with
  `country 'fr' is not loaded (loaded: ca, us)` — not an empty result
  (`engine.rs:316-340`).
- In this deployment `ca` and `us` are **whole countries**, so `country=ca` covers every province
  and territory and `country=us` every state. There are no `ca@…`/`us@…` parts to reason about;
  the `@` form only appears when one country is imported from two sources
  (`docs/configuration.md:117-134`).
- There is **no state/province/county filter**. Region-level filtering is `bbox` or `radius`.

### 11.9 `/search` without `q`, `/nearest` and `/reverse` are three different things

| | `/search` no `q` | `/nearest` | `/reverse` |
|---|---|---|---|
| Requires | `lat`+`lon` **or** `bbox` | `lat`+`lon` | `lat`+`lon` |
| Default layers | all | all | `house,poi,street,locality` |
| Default limit | 10 | 5 | 1 |
| Distance cap | only if `radius` | only if `radius` | **1000 m** |
| Order with `lat`/`lon` | exact distance ascending | exact distance ascending | exact distance ascending |
| Order with `bbox` only | importance descending | n/a | n/a |
| Text query | yes | **no** | **no** |
| `osm_tag` applied | before truncation (exact) | during the walk (exact) | during the walk (exact) |

`/reverse` is `/nearest` with an address-like default layer set, a 1000 m default radius, a
default limit of 1, and the same exact-distance ordering. `/search` with no text and no `radius`
is `/nearest` with the search endpoint's defaults; add `radius` whenever a bounded answer matters.

Because `/nearest` and `/search?q=` rank differently, "the three nearest Starbucks" is answered in
two steps: find the brand with `/search?q=starbucks&lat&lon&radius=800`, then either accept that
order (relevance × proximity — approximate for "nearest") or take the coordinates of the brand's
branches and query `/nearest` per coordinate. `/nearest` cannot filter by brand.

### 11.10 Performance envelope

Measured by upstream on a 105-country, 263 M-place data set with 32 concurrent connections
(`README.md:107-123`), useful for client timeouts:

| Query | req/s | p50 | p99 |
|---|---|---|---|
| full address | 961 | 28 ms | 266 ms |
| autocomplete prefix | 175 | 167 ms | 559 ms |
| **with typos** | **67** | **441 ms** | **1.3 s** |
| name + location bias | 287 | 95 ms | 493 ms |
| category within 2 km | 1,279 | 23 ms | 73 ms |
| reverse | 29,010 | 1.0 ms | 3.8 ms |
| 10 nearest | 16,758 | 1.8 ms | 5.9 ms |

Typo search is the slow path: set client timeouts of 2 s or more for text queries, and expect
`/contains` to take seconds on its first call per country.

#### 11.10.1 This deployment, measured 2026-12-21

The table above is upstream's, on a 263 M-place set with 32 concurrent clients. Ours, measured on
donatello — 90.3 M places across three partitions, one client, no load.

**Cold `/contains`, 2026-12-21 13:20:22 MST**, timed after `docker restart geors-geors-1` (the engine
answered `ok` again 12.1 s later), two calls each on `:2322`:

| Partition | cold | warm |
|---|---|---|
| `ca` | **90.090 ms** | 0.422 ms |
| `us` | **374.040 ms** | 0.392 ms |
| warm baseline, no restart | — | 0.383 ms (`ca`) / 0.290 ms (`us`) |

**The caveat decides how to read those two numbers: this is container-cold, not disk-cold.** A
restart drops the process; the partition files stay in the host's page cache, so 374 ms is the cost
of re-opening a warm file, not of reading 39 GB off NVMe. A host that has just booted, or a data
directory evicted from cache, will be slower than this table says — "expect `/contains` to take
seconds on its first call per country" (above) is the disk-cold case, and stays the number to budget
against. Nothing here measures disk-cold.

**The sidecar imposes no per-route timeout, so a caller's is its own.** `grep -ri timeout sidecar/`
returns **0 hits**, `grep -ri deadline sidecar/` returns **0 hits**, tower-http is built with only
`trace` and `cors`, and the engine is linked in-process (`/v1` and the raw routes are library calls,
§17.16) — there is no upstream hop to bound. The yardstick is therefore GR-75's **4000 ms floor for a
single GET**, divided by each `/v1` route's median of ten calls, 2026-12-21:

| `/v1` route | median | × the 4000 ms floor |
|---|---|---|
| `/v1/categories` | 0.42 ms | 9,456× |
| `/v1/place/{osm_type}/{osm_id}` | 0.49 ms | 8,147× |
| `/v1/regions` | 0.64 ms | 6,255× |
| `/v1/reverse` | 0.72 ms | 5,575× |
| `/v1/place/{…}/corridor` | 1.97 ms | 2,028× |
| `/v1/nearest`, `kind=brand` | 3.05 ms | 1,310× |
| `/v1/nearby` | 3.06 ms | 1,307× |
| `/v1/search/within` | 6.05 ms | 661× |
| `/v1/batch`, four items | 16.53 ms | 242× |
| `/v1/geocode` `Main St Vancouver` | 16.87 ms | 237× |
| `/v1/geocode` `12 Main St Vancouver` | **414.0 ms** | **9.7×** |

**The tightest route is a house number, and the cost is the engine's, not the wrapper's:** the raw
`:2322/search` for the same string takes ~0.44 s, so `/v1/geocode` adds nothing worth measuring to it
— it is geors' text ranking against a full street address. Nothing measured on the surface is below
**8×** the floor, so GR-75's 4 s single-GET timeout holds on every route here; the case it does not
cover is the cold re-open above, which is a container-lifecycle cost rather than a query cost.

---

## 12. Limits and defaults

Defaults come from `ApiConfig::default()` (`crates/geors-api/src/lib.rs:44-54`) and are unchanged
in the deployed config (`/home/robchartier/geo/deploy/geors.toml`); they can be changed only by
restarting the server with a different config, so read them from behaviour, not from assumption.

| Setting | Value | Where enforced | Violation |
|---|---|---|---|
| `limit`, `/search` default | **10** | `params.rs:178` | — |
| `limit`, `/reverse` default | **1** | `params.rs:196` | — |
| `limit`, `/nearest` default | **5** | `params.rs:205` | — |
| `limit` minimum | **1** | `params.rs:100-102`, `request.rs:350-356` | 400 `'limit' must be at least 1` |
| `limit` maximum (`max_limit`) | **50** | `params.rs:103-106` | 400 `'limit' must be at most 50` |
| `radius` maximum (`max_radius_m`) | **500000 m** (500 km) | `params.rs:111-119` | 400 `'radius' must be at most 500000 metres` |
| `radius` minimum | > 0, finite | `request.rs:342-348` | 400 `a radius must be a positive number of metres` |
| `/reverse` default radius (`reverse_radius_m`) | **1000 m** | `params.rs:193` | — |
| ids per `/lookup` | **50** (`max_limit`) | `params.rs:242-247` | 400 `at most 50 ids per request` |
| `bbox` values | exactly 4 numbers | `geom.rs:184-205` | 400 (§3.3) |
| `lat` / `lon` range | ±90 / ±180 | `request.rs:331-340` | 400 `coordinates out of range: …` |
| `q` length, number of words | no limit | — | — |
| request body / URL length | no application limit; hyper/axum defaults apply `(unverified)` | — | 431/414 from the HTTP layer |
| concurrent requests | no limit, no queue | — | — |
| request timeout | none set in the service | — | client must time out for itself |
| rate limiting | none | — | — |

The `max_limit` value is also the cap on `osm_ids` **and** the hard ceiling on `limit` on every
endpoint. There is no `offset`, so a result set larger than 50 cannot be paged by the server; page
by tightening the spatial filter (`radius` reduced in steps, `bbox` windows) and by excluding
what you already have (`osm_tag=!…` does not help here — de-duplicate by `osm_id` client-side).

---

## 13. Data freshness and hot reload

**The marker file.** Every import and every update writes `<data>/GENERATION` with the current
time as `"<unix_seconds>.<nanoseconds>"`, atomically (write temp, rename) — so a reader sees
either the old value or the new one, never a partial file
(`crates/geors-core/src/storage.rs:50-70`). It sits at `/home/robchartier/geo/data/GENERATION` on
10.0.0.242.

**Reload.** The server polls that file on `[updates] watch_interval` — **30 s** in the deployed
config and the shipped default (`geors.example.toml:37-39`, `/home/robchartier/geo/deploy/geors.toml`,
`crates/geors-api/src/state.rs:32-47`). When the value differs from the one loaded, the watcher
opens the new partitions and swaps them in with an `ArcSwap`
(`crates/geors/src/geocoder.rs:182-204`):

- **Requests in flight finish on the old data.** The swap is a pointer replacement; nothing is
  invalidated under a running query. Upstream's test: 2,875 requests during a swap, all
  successful (`docs/updates.md:29-32`).
- **A failed reload keeps the old data.** The error is logged (`reload failed; still serving
  previous data`) and the next tick retries (`state.rs:40-45`). This is what happens if a
  partition was written by a different format version.
- Partition directories are replaced **atomically** by the importer, so the opener never sees a
  half-written partition (`docs/configuration.md:115`).
- Reloads are serialised by a lock (`geocoder.rs:94-95,183`), so two ticks cannot overlap.

**What `/status` shows after a reload:** a new `generation`, a new `loaded_unix`, the new
`places`/`layers`/`created_unix`/`source` per partition, and refreshed `sources[].state`.
Partition **names** stay the same (`ca`, `us`), so a consumer comparing names will see no change;
compare `generation` instead.

**How updates actually run here.** Not inside the server: `[updates] enabled = false` in the
deployed config. A host cron entry on 10.0.0.242 runs
`/home/robchartier/geo/deploy/update.sh` **weekly, Sunday 03:00 America/Vancouver**, which runs a
one-shot `docker compose run --rm` of the same image, then polls `/status` until the serving
process reports the new generation and a smoke query returns results. It exits non-zero and logs
if any of that fails (`/home/robchartier/geo/deploy/update.sh`, crontab
`0 3 * * 0 …/update.sh`). The deploy directory is `/home/robchartier/geo/deploy` on 10.0.0.242,
the data directory `/home/robchartier/geo/data`.

**What an update does.** `geors update` re-imports the whole extract — there is no incremental
re-index (`docs/updates.md:40-42`, upstream issue #1). Bandwidth is saved by diffs where the
source publishes them: the base PBF is kept under `<data>/.base/`, missing daily `.osc.gz` diffs
are downloaded and merged, then the partition is rebuilt. It falls back to a full download (with
`.md5` check) when the source has no diffs, is more than 90 diffs behind, or a diff step fails
(`docs/updates.md:1-32`).

**Freshness a consumer can count on.** Data is as fresh as the last published Geofabrik diff at
the last weekly run: up to ~7 days stale, by design. OSM edits from today will not be visible.
Check `partitions[].created_unix` in `/status` for the truth.

---

## 14. Known absences and behaviours not to rely on

Stated plainly, because each of these has cost someone a debugging session:

1. **No `/health`, `/ready`, `/livez`.** Use `GET /status` and check HTTP 200 plus
   `"status":"ok"` — but note that `status` is a constant, not a data check. To prove the data is
   serving, query something you know exists (`/lookup?osm_ids=…`) or check `partitions[].places > 0`.
2. **No authentication and no authorisation.** Anyone on the LAN can query everything.
3. **No `sort` parameter.** Ordering is fixed per endpoint (§2, §11.9). To sort by distance from a
   point, use `/nearest` or `/search` without `q`; for a text search, sort client-side by the
   `distance` property.
4. **No `q` on `/nearest`.** Sending one is silently ignored and you get the nearest places of all
   layers. Same trap for any other param a route does not define (§1.3).
5. **No state/province/county filter.** `country` only. Use `bbox` or `radius`.
6. **No pagination.** No `offset`, no cursor, `limit` ≤ 50.
7. **No runtime write API.** The index is immutable; adding data means an import. No POST, PUT or
   DELETE anywhere.
8. **No count.** The response has no `total`; `features.length` is all you get, and it is capped
   by `limit`.
9. **No intersection search, no route search, no isochrones, no address parsing into components.**
   `q` is free text, not structured; `housenumber`/`street`/`postcode` come out, they do not go in
   as separate parameters.
10. **No fuzzy matching on numbers.** Edit distance is 0 for any word containing a digit
    (`text.rs:363-366`), so a mistyped house number returns nothing.
11. **Typo search is the slowest path** (p99 1.3 s upstream). A misspelling is not a cheap query.
12. **The first `/contains` per country builds an index**, taking seconds; subsequent calls are
    ~1 ms. Warm it after a reload if latency matters.
13. **No per-request timeouts and no backpressure.** A slow query occupies a blocking worker;
    hammering with typo queries will queue.
14. **`/metrics` counts itself** as `endpoint="other"`, and so does every 404. Do not read `other`
    as "unknown traffic" alone.
15. **`/status.sources` disappears** if `sources.json` is missing or unparseable — treat a missing
    `sources` key as "no source registry", not as an empty one.
16. **Score is not a confidence and not comparable across queries** (§11.4.1). There is no
    threshold that means "good match".
17. **`extent` is not the geometry.** It is the object's bounding box, and it can be much larger
    than the place itself (a merged street's extent spans the whole street).
18. **`osm_id` is not unique across types.** Key results by `(osm_type, osm_id)`.
19. **Boundary simplification leaks into `/contains`.** A point within a few metres of a border may
    resolve to either side.
20. **The new place-detail fields need a fresh import.** They exist only in partitions written by
    the format-9 build; a v8 partition is refused at load, so it answers nothing rather than
    answering without them (§10.2). Once the directory is (re)imported, an absent property means
    the OSM object lacks the tag, not that the server dropped it.

---

## 15. Consumer recipes

All examples target `http://10.0.0.242:2322`. Pipe through `jq` for readable output.

### 15.1 Forward geocode an address

```sh
curl -sG 'http://10.0.0.242:2322/search' \
     --data-urlencode 'q=510 West Georgia Street, Vancouver, BC' \
     --data-urlencode 'limit=3'
```

Guidance: put the most specific part first, do not add commas as structure (they are tokenised
away), include the city — it is the strongest disambiguator. Add `&lat&lon` only if you want
nearby results before exact ones; a *full* address already ranks its own house first.

### 15.2 Reverse geocode a coordinate

```sh
curl -s 'http://10.0.0.242:2322/reverse?lat=49.2827&lon=-123.1207&radius=150&limit=3'
```

`features[0]` is the nearest address-like place; `properties.distance` says how far it is. If
`features` is empty, nothing address-like is within 150 m — widen `radius`, or drop `layers` to
see POIs and areas too.

### 15.3 Cafés within 500 m, nearest first

```sh
curl -s 'http://10.0.0.242:2322/nearest?lat=49.2827&lon=-123.1207&layers=poi&osm_tag=amenity:cafe&radius=500&limit=20'
```

`/nearest` gives exact distance order and applies `radius` as a cap. Do **not** use
`/search?q=cafe` for this: that ranks by text relevance and may return cafés 4 km away.

### 15.4 Nearest 5 of any category

```sh
curl -s 'http://10.0.0.242:2322/nearest?lat=49.2827&lon=-123.1207&layers=poi&osm_tag=shop:supermarket&limit=5'
```

Bare-key form for the whole family: `osm_tag=shop`. Exclude a sub-type:
`osm_tag=shop&osm_tag=!shop:convenience`.

### 15.5 Search a chain around a point — and why the order is approximate

```sh
curl -sG 'http://10.0.0.242:2322/search' \
     --data-urlencode 'q=starbucks' \
     --data-urlencode 'lat=49.2827' --data-urlencode 'lon=-123.1207' \
     --data-urlencode 'radius=1500' --data-urlencode 'limit=10'
```

Order is relevance × proximity, not distance, and `brand` is searched as text through the
alternative-name field (§11.3), so branches whose name omits the brand still match — ranked below a
place that carries the chain name in `name`. For "the nearest branch", take the returned
coordinates and re-query `/nearest?...&layers=poi&osm_tag=amenity:cafe`, or sort the response by
`properties.distance` and accept the radius as the guarantee. The radius is the honest bound: what
comes back is *within* 1500 m, in relevance order.

### 15.6 A business's contact details and opening hours

```sh
curl -s 'http://10.0.0.242:2322/lookup?osm_ids=N1877362233' | jq '.features[0].properties | {name, phone, website, email, opening_hours, brand, cuisine}'
```

Only the properties the object actually has are present; `null`-check every one. If you have an
address rather than an id, search first and carry `osm_type`+`osm_id` from the result.

### 15.7 Filter by country

```sh
curl -sG 'http://10.0.0.242:2322/search' \
     --data-urlencode 'q=coffee roasters' \
     --data-urlencode 'country=ca' --data-urlencode 'limit=10'
```

`country=us` for the United States; `country=ca,us` for both. A country with no loaded partition
is a 400 naming the loaded ones — treat that as "this instance has no data there", not as an
error to retry.

### 15.8 Page through results

```sh
# page 1
curl -s 'http://10.0.0.242:2322/nearest?lat=49.2827&lon=-123.1207&layers=poi&osm_tag=amenity:cafe&radius=300&limit=50'
# page 2: same query, smaller radius or a bbox window that excludes what you already have
curl -s 'http://10.0.0.242:2322/search?lat=49.2827&lon=-123.1207&radius=300&bbox=-123.1250,49.2800,-123.1170,49.2840&layers=poi&osm_tag=amenity:cafe&limit=50'
```

There is no `offset`. Page by shrinking the spatial window (radius steps 5000 → 2000 → 1000 → 500
→ 200 m, or bbox tiles), and de-duplicate by `(osm_type, osm_id)`.

### 15.9 Health and readiness probe

```sh
# live? (any HTTP answer means the process is up)
curl -fsS -o /dev/null -w '%{http_code}\n' 'http://10.0.0.242:2322/status'

# serving data? (generation present, partitions non-empty)
curl -s 'http://10.0.0.242:2322/status' \
  | jq -e '.status == "ok" and (.partitions | length > 0) and (.generation != null)' >/dev/null \
  && echo READY || echo NOT-READY

# end-to-end: a query that must return a hit
curl -s 'http://10.0.0.242:2322/search?q=vancouver&limit=1' | jq -e '.features | length > 0'
```

### 15.10 Detect that the data was reloaded

```sh
gen=$(curl -s 'http://10.0.0.242:2322/status' | jq -r '.generation')
# ... some time later ...
new=$(curl -s 'http://10.0.0.242:2322/status' | jq -r '.generation')
[ "$gen" != "$new" ] && echo "reloaded: $gen -> $new"
```

`generation` changes when a reload completes, `loaded_unix` when it happened. The same value is
exposed as the `generation` label of `geors_build_info`, so a Prometheus alert can fire on
`changes(geors_build_info[1h]) > 0`. A reload is not an outage: queries during it are answered
from the previous data.

### 15.11 Warm `/contains` after a reload

```sh
curl -s 'http://10.0.0.242:2322/contains?lat=49.2827&lon=-123.1207' >/dev/null   # ~seconds, first call
curl -s 'http://10.0.0.242:2322/contains?lat=43.6532&lon=-79.3832' >/dev/null   # same partition, ~ms
```

One call per partition (per country) is enough; the index stays for the life of the process.

### 15.12 Error handling skeleton

```python
import requests

BASE = "http://10.0.0.242:2322"

def search(**params):
    r = requests.get(f"{BASE}/search", params=params, timeout=10)
    if r.status_code == 400:
        raise ValueError(f"bad request: {r.json()['error']}")   # fix the query, do not retry
    if r.status_code >= 500:
        raise RuntimeError(f"server error: {r.json().get('error')}")  # retry once, then report
    r.raise_for_status()
    return r.json()["features"]                                  # may be []
```

---

## 16. What was verified, and what was not

**Verified by reading the code at commit `ea92c28` on 10.0.0.242** (branch `feat/place-details`):

- The eight routes, the `/api` alias, GET-only registration, CORS layer (`lib.rs:56-75`).
- Every parameter, default, and validation message in §3–§7 (`params.rs`, `request.rs`,
  `tag_filter.rs`, `geom.rs:184-205`).
- The property set, omission rules and rounding (`geojson.rs:59-148`).
- The fork's 33 place-detail fields end to end: on the model (`model.rs:102-184`), in the stored
  document (`doc.rs:33-101`), from the source tags with their fallbacks and `payment:`/`diet:`
  prefixes (`crates/geors-ingest/src/lib.rs:242-276`, `tags.rs:117-155,199-221`), and as emitted
  JSON (`geojson.rs:90-132`) — every one of them a string except `payment` and `diet`, which are
  objects; `ref` is emitted under the key `ref`.
- Ordering rules and the score formula per endpoint (`engine.rs:316-340,342-637,649-803,805-897`,
  `rank/src/lib.rs:38-129`), and where a brand sits in that: the alternative-name field and its
  2.5 weight, plus the prefix n-gram fields (`text.rs:59-60,284-300,585-591`).
- `/status` and `/metrics` field sets and metric names (`lib.rs:175-235`, `metrics.rs:15-184`).
- Format version **9** and the refusal of mismatched partitions (`storage.rs:31`,
  `partition.rs:170-176`).
- The operational facts in §0: compose ports/volumes (`/home/robchartier/geo/deploy/docker-compose.yml`),
  config values (`/home/robchartier/geo/deploy/geors.toml`), the weekly cron entry and what
  `update.sh` checks (`/home/robchartier/geo/deploy/.crontab.probe`, `update.sh:1-60`), the data
  directory contents (`/home/robchartier/geo/data` exists, empty apart from `import/`), and the
  image `geors:local` (built 2026-12-21 09:34 MST from this checkout; `docker images geors`).

**Not verified — stated from documentation or reasoning, or explicitly marked in place:**

- **No live response was captured.** The container is not running
  (`curl http://127.0.0.1:2322/status` → connection refused; no `geors` container in `docker ps`),
  and no partition has been imported yet (the data directory holds only `import/`), so nothing
  here has been exercised over HTTP. Every JSON example is composed from the code, with
  illustrative values: property sets, omission rules and the string-versus-object typing are exact,
  the values are not.
- Whether an imported v9 partition round-trips through `/status` and a live query — the format bump
  and the encoding are read from the code and covered by the branch's unit tests, but no import has
  been run against `ca`/`us` on this host.
- Exact HTTP status bodies for 404/405 and malformed-query rejections are axum's; not observed.
- Maximum request/URL size is hyper's default, not an application limit; not measured.
- All throughput and latency figures in §11.10 are upstream's, measured on a different data set
  (`README.md:107-123`), not measured on 10.0.0.242.
- `/contains` first-call cost (seconds) is upstream's figure for Germany (`docs/api.md:119-120`);
  not measured here for `ca`/`us`.

---

## 17. The sidecar's `/v1` surface — implemented

Everything in §0–§16 is the **geors engine's** API. This section is the second service
beside it: `geors-sidecar`, at **`http://10.0.0.242:2323`**, which imports the engine as a
Rust library (same process, same memory-mapped index — no HTTP hop) and publishes two
surfaces over it:

- the **raw geors routes** of §1–§15, at the same paths and with the same GeoJSON;
- the **composed `/v1` routes** below: plain JSON, shaped for a consumer rather than for a
  GeoJSON parser, adding the seven features listed in `06-wrapper-design.md`.

**Provenance.** Written against the implementation on branch `feat/sidecar`
(`sidecar/crates/geors-sidecar/`), 2026-12-21. The behaviour described here is exercised by
`sidecar/crates/geors-sidecar/tests/api.rs`, which runs the whole surface against a real
partition built with `geors_index::write_partition_from_places` (the helper geors' own
integration tests use) — not against a mock. The examples marked *(observed)* were captured
from the built image; the rest are composed from the code and the fixtures, because no
partition had been imported yet when §1–§17 were first written (§17.18). **`address_point`
(§17.8) and the register facts in §17.1 were added 2026-12-22** against commits `9442794` and
`ade0aba` on the same branch, and every value in them is a live reading from `10.0.0.242`.

### 17.1 Operational facts

| Fact | Value |
|---|---|
| Base URL | **`http://10.0.0.242:2323`** (the geors engine itself stays on `:2322`) |
| Transport | Plain HTTP/1.1, axum + hyper. No TLS, no HTTP/2, no compression. |
| Authentication | None. |
| CORS | Permissive, as geors has it. |
| Image | `geors-sidecar:local`, multi-stage: `rust:1-slim-bookworm` → `gcr.io/distroless/cc-debian12:nonroot` (`sidecar/Dockerfile`). No shell, no tzdata (the timezone database is compiled in). |
| Data | `/data`, mounted **read-only** (`:ro` — live since commit `4112988`, installed 13:17 MST 2026-12-21). The service never writes to it, and the container now cannot. |
| Reload | Polls `/data/GENERATION` every 5 s and swaps in a new import without a restart (`src/state.rs`, `AppState::refresh`). The same tick re-stats the address-register index (below). |
| Address register | A local index of the **Statistics Canada National Address Register**, edition **2026-06**, read into memory at startup and used by `/v1/reverse` (§17.8). `GEORS_ADDRESS_POINTS`, default **`/data/address_points/address_points.bin`**. |
| Readiness | Before a partition is loaded, `/v1` answers **503** and `/status` answers `"status": "no_data"`. The process starts anyway and retries, so it does not crash-loop behind a running import. |
| Metrics | `GET /metrics`, Prometheus text; the geors metric names plus `v1_*` endpoint labels (`src/metrics.rs`). |

**Proving the `:ro`, and the proof that does not work.** The image is distroless and has **no
shell**, so `docker compose exec sidecar sh -c '…'` fails with
`OCI runtime exec failed: … exec: "sh": executable file not found in $PATH` — it proves nothing about
the mount, and an agent that quotes it as evidence has measured the image, not the mount. The proof
that works borrows a shell from another image and attaches **this container's** mounts:

```sh
docker run --rm --volumes-from geors-sidecar-1 --entrypoint sh rust:1-slim-bookworm -c \
  'grep " /data " /proc/mounts; test -w /data && echo WRITABLE || echo READ-ONLY'
```

Observed on donatello 2026-12-21:

```
/dev/nvme0n1p2 /data ext4 ro,relatime 0 0
READ-ONLY
```

`docker inspect geors-sidecar-1 --format '{{range .Mounts}}{{.Destination}} RW={{.RW}} {{end}}'`
agrees — `/data RW=false`. Either is enough on its own; both together are what "the container cannot
write to the data" means.

**The address register, as an operational fact.** The file is not one of geors' imports: it is
**`address_points.bin`, 1,257,007,936 bytes (1.17 GiB)**, at `~/geo/data/address_points/address_points.bin`
on donatello (`/data/address_points/address_points.bin` in the container), owner `65532`, so the
read-only mount already lets the service read it and nothing else write it,
`sha256 129ee754b680639b46f5174c2b6f08988d2ce9239069535766cda58178c86061`. It is read **once at
startup** — not memory-mapped, read into memory — and the service's RSS goes to about **1.21 GiB** as a
result. Its own log line names what it loaded:

```
loaded the address register … count=17297393 source="StatsCan NAR 2026-06" edition="2026-06"
```

Behaviour on the 5 s tick, all three cases measured or read from `src/state.rs`:

| The file… | What happens |
|---|---|
| changed (length or mtime) | **reloaded**, and the new index replaces the old one |
| missing | **unloaded**: `address_point` becomes `null` everywhere on `/v1/reverse` and on the raw `/reverse`, rather than answering from a stale index |
| present but does not parse | the **previous index is kept** and one warning is logged; the tick does not retry until the file changes again |

A missing or unparsable register is **never** a startup failure — the sidecar serves everything else
and `/v1/reverse` answers with `address_point: null` (§17.8).

**Rebuilding the index by hand.** `nar-build` is a second binary in the sidecar crate. The register is
a 1,665,944,959-byte ZIP of per-province CSV pairs; extract it, build, and the file is written where the
service expects it:

```sh
# on donatello, from ~/geo/sidecar-work
cargo build --release --locked --bin nar-build
mkdir -p /tmp/nar-build ~/geo/data/import/nar/extracted
cp target/release/nar-build /tmp/nar-build/nar-build
unzip -o -q ~/geo/data/import/nar/202606.zip -d ~/geo/data/import/nar/extracted

docker run --rm \
  -v /tmp/nar-build:/bin/nar-build:ro \
  -v ~/geo/data/import/nar/extracted:/csv:ro \
  -v ~/geo/data/address_points:/out \
  --user 65532:65532 \
  rust:1-slim-bookworm /bin/nar-build /csv /out/address_points.bin --edition 2026-06
```

That is the command as it was run — the binary mounted through `/tmp/nar-build`, `--user 65532:65532` so
the output belongs to `65532` like the rest of `/data`. The run overwrites the index in place; the
service picks the new file up on its next 5 s tick, with no restart and no request error.

The import measured **17,362,476 address rows → 17,297,393 placed points in 50.5 s** (36.6 s parse,
13.9 s write), dropping 65,083 rows with no point — and none for a missing location, a malformed row
or an out-of-range coordinate. Points per province: ON 6,218,990 · QC 4,566,946 · BC 2,365,935 ·
AB 1,891,707 · MB 564,520 · NS 537,025 · SK 418,632 · NB 399,244 · NL 213,232 · PE 86,373 · YT 18,522 ·
NT 11,982 · NU 4,285. **The index is not refreshed by `update.sh` yet**: the weekly job updates the OSM
imports only, so a new register edition is a manual rebuild of the steps above followed by the 5 s
reload.

**Licence — carry this line wherever this data is named or shown.** The register is published under the
**Statistics Canada Open Licence**, which requires attribution. The attribution to carry is:

> Adapted from Statistics Canada's National Address Register, 2026-06. This does not constitute an
> endorsement by Statistics Canada of this product.

Source: `https://www150.statcan.gc.ca/n1/pub/46-26-0002/2022001/202606.zip`. `source` on every
`address_point` (`"StatsCan NAR 2026-06"`) is the machine-readable half of that attribution.

### 17.2 Conventions

- **Plain JSON, not GeoJSON.** Every `/v1` response is an object or an array of objects, at
  the top level, with coordinates as `lat` and `lon` numbers.
- **Every field is present.** Absent OSM values are `null`, not omitted — one struct binds,
  and "missing" is never confused with "empty".
- **Errors**: `{"error": {"code": "...", "message": "..."}}`, with the code and status:

| Status | `code` | Meaning |
|---|---|---|
| 400 | `bad_request` | The request was wrong: a missing or malformed parameter, an unknown category, a bad cursor, a country with no partition. |
| 404 | `not_found` | The place named does not exist in the loaded data. |
| 502 | `upstream_error` | The index could not answer. Retry once; changing parameters will not help. |
| 503 | `busy` | No data is loaded yet, or the query queue is closed. |

- **Unknown parameters are ignored**, as in geors (§1.3): the parameter structs are plain
  `serde::Deserialize` without `deny_unknown_fields`.
- **A parameter of the wrong type** (`limit=abc`) is a 400 whose message is the
  deserializer's.
- **Booleans** are `true` / `false`; **numbers** may be sent as strings in `POST /v1/batch`
  (`"5"` and `5` both work), because both routes run through the same parser.
- **Rounding**: `distance_m` to 1 decimal, `importance` to 3, `score` to 4 — the same
  precision the GeoJSON routes use (`crates/geors/src/geojson.rs:36-38`). Coordinates are
  not rounded.
- **Sorting**: `distance_m` ascending wherever a point is given, with OSM type and OSM id as
  the tie-break, so paging is stable.

### 17.3 The place object

Every `/v1` route that returns places returns this (`src/place.rs`, `ApiPlace`):

```json
{
  "osm_type": "N", "osm_id": 123456, "name": "Example Pharmacy",
  "category": "amenity:pharmacy",
  "address": {"housenumber": "12", "street": "Main St", "unit": null, "city": "Burnaby",
              "county": "Greater Vancouver", "state": "British Columbia", "postcode": "V5H",
              "country": "Canada", "country_code": "ca"},
  "lat": 49.2827, "lon": -123.1207, "distance_m": 213.4,
  "phone": "+1 604 555 0100", "website": "https://example.invalid", "email": null,
  "opening_hours": "Mo-Fr 09:00-18:00", "open_now": true,
  "brand": "ExampleChain", "brand_wikidata": null, "brand_wikipedia": null, "operator": null,
  "wheelchair": "yes", "takeaway": null, "delivery": null, "drive_through": null,
  "outdoor_seating": null, "internet_access": null, "air_conditioning": null, "smoking": null,
  "capacity": null, "rooms": null, "stars": null, "image": null, "website_menu": null,
  "ref": null, "check_date": "2026-05-01", "level": null, "payment": null, "diet": null,
  "dogs": null, "reservation": null, "atm": null, "cuisine": "coffee_shop",
  "wikidata": null, "wikipedia": null
}
```

| Field | Type | From |
|---|---|---|
| `osm_type` | `"N"` / `"W"` / `"R"` | the place's OSM element type |
| `osm_id` | integer | OSM id (`/v1/place` takes it back) |
| `name` | string \| null | `name` (the default name; `/v1` has no `lang` parameter) |
| `category` | `"key:value"` | `osm_key` + `osm_value` — the raw OSM classification, so `amenity:pharmacy`, `shop:supermarket`, `highway:residential` |
| `address` | object | `housenumber`, `street` and `postcode` from the place; `city`, `county`, `state`, `country` from the administrative parents the engine resolves; `unit` from `addr:unit`; `country_code` lowercase |
| `lat`, `lon` | number | the place centre |
| `distance_m` | number \| null | metres from the query point (1 decimal); `null` when the query had no point — `/v1/place`, and `/v1/search/within` with a `bbox` |
| `phone` … `wikipedia` | string \| null | the 33 retained detail tags of §10.2, unchanged |
| `payment`, `diet` | object \| null | `{suffix: value}` maps; `null` when the place has none (rather than `{}`) |
| `open_now` | `true` / `false` / `null` | §17.13 |

`distance_m` is the engine's distance to the place (line geometry for streets and rivers);
for `/v1/corridor` it is the distance to the **route**.

There is no `status` field: the wrapper design's example wrote
`"status": "open_now is true|false|null (...)"` as a description of `open_now`, not as a
second field. `open_now` is the tri-state. (Recorded in `06-wrapper-design.md`.)

### 17.4 `GET /v1/categories`

The terms this service understands and the OSM tag filters each one expands to. No
parameters.

```json
{"count": 114,
 "categories": [
   {"term": "accountant", "tags": ["office:accountant"], "aliases": ["accounting", "cpa"]},
   {"term": "pharmacy", "tags": ["amenity:pharmacy", "healthcare:pharmacy"],
    "aliases": ["drug store", "drugstore", "chemist", "apothecary", "dispensary"]}
 ]}
```

*(observed: `count` 114 from the built image; the entries above are trimmed from it.)*

114 terms: health, food and drink, retail, money and services, fuel and vehicles, lodging,
education and civic, leisure and culture, transport, everyday. The map lives in
`sidecar/crates/geors-sidecar/categories.toml` and is compiled in; edit it and rebuild, or
point `GEORS_CATEGORIES_FILE` at another file at startup (§17.14).

### 17.5 `GET /v1/nearby` — everything of a category inside a radius

| Parameter | Type | Default | Notes |
|---|---|---|---|
| `lat`, `lon` | number | **required** | range-checked by the engine |
| `radius` | number | 1000 | metres, **at most 5000**; a larger value is a 400 |
| `category` | string | — | a term from `/v1/categories`, or an `osm_tag` filter (`amenity:pharmacy`, `!amenity:parking`). **Omitted**: points of interest of every kind |
| `open_now` | bool | `false` | `true` keeps only places evaluated open |
| `limit` | integer | 20 | at most 100 |
| `page` | string | — | `next_cursor` from the previous response |

Response:

```json
{"results": [ {"..." : "place objects, distance_m ascending"} ],
 "next_cursor": "MS4wOzIxMy40O047MTIzNDU2OzUwMC4w",
 "total_returned": 20}
```

- With no `category`, the answer is "what is around me": **points of interest only**
  (`layer=poi`), because unnamed houses and street segments are not what the question means.
  With a category, the tag filter does the work and every layer is considered.
- The radius is a hard filter: nothing outside it is returned.
- `open_now=true` filters **before** paging, so a page holds only open places and the cursor
  still advances past the closed ones.
- Paging (§17.15) is a distance window: the query draws up to 500 candidates, drops what the
  cursor has seen, and returns the next `limit`.

### 17.6 `GET /v1/nearest` — the nearest N of a chain or category

geors' `/nearest` takes no text and `/search` with text is relevance-ranked, so "the nearest
three Starbucks" is neither. This route walks a radius ladder — 250 m, 500 m, 1 km, 2 km,
5 km, 10 km, 20 km, 50 km — stops at the first rung that yields enough results, and reports
which rung it used.

| Parameter | Type | Default | Notes |
|---|---|---|---|
| `lat`, `lon` | number | **required** | |
| `of` | string | **required** | a brand ("Starbucks") or a category term ("pharmacy") |
| `kind` | string | `any` | `brand`, `category`, or `any` |
| `count` | integer | 3 | at most 20 |
| `max_radius` | number | 20000 | metres; the ladder ends here |
| `open_now` | bool | `false` | keeps only places evaluated open, and **reads deeper at each rung** — 50 candidates by default, four times wider until `count` of them are found, the rung is exhausted, or 500 candidates — before climbing |

Response: `{"results": [place...], "radius_used_m": 500.0}`.

- `kind=category` resolves `of` through the category map and uses the engine's exact
  k-nearest query with a tag filter; an unknown term is a **400**.
- `kind=brand`, and `kind=any` when the term is not in the category map, are text searches
  biased to the point (`Search::text(of).near(point).radius_m(r)`), sorted by distance
  afterwards. A brand match is therefore approximate in the way §11.5 describes: it is the
  engine's text ranking, filtered to the radius.
- `radius_used_m` is the rung the answer came from — "3 within 500 m" and "3 within 20 km" are
  different answers, and the caller can tell them apart. It states the rung reached and the read
  depth, **not** a completeness proof: with `open_now=true` a rung is read deeper — from 50
  candidates, four times wider at a time, up to 500 — and the number says where the answer came
  from, not that everything open inside it was found. When nothing is found it is `max_radius`,
  and a short answer — fewer than `count` returned — also reports `max_radius`, because the
  whole ladder was walked and did not yield `count`.

### 17.7 `GET /v1/geocode` — text to an address

| Parameter | Type | Default | Notes |
|---|---|---|---|
| `q` | string | **required** | free text, search-as-you-type |
| `country` | string | — | ISO 3166-1 alpha-2, any case. A hard filter; an unloaded country is a 400 |
| `near_lat`, `near_lon` | number | — | both or neither; biases ranking toward the point without excluding anything |
| `limit` | integer | 1 | at most 20 |

```json
{"results": [
  {"formatted_address": "12 Main St, Burnaby, British Columbia, V5H, Canada",
   "housenumber": "12", "street": "Main St", "city": "Burnaby", "county": "Greater Vancouver",
   "state": "British Columbia", "postcode": "V5H", "country": "Canada", "country_code": "ca",
   "lat": 49.2827, "lon": -123.1207, "type": "poi", "importance": 0.42, "score": 21.87,
   "osm_type": "N", "osm_id": 123456}
]}
```

- `type` is the engine's layer (`house`, `poi`, `street`, `locality`, `city`, `county`,
  `state`, `country`), not the OSM tag.
- `formatted_address` is composed from the parts that exist, comma-joined, skipping gaps; it
  is a convenience, not a postal address. `score` and `importance` are unchanged from §11.4 —
  read them, do not invent thresholds.

### 17.8 `GET /v1/reverse` — the address at a point, plus what is around it

| Parameter | Type | Default | Notes |
|---|---|---|---|
| `lat`, `lon` | number | **required** | |
| `radius` | number | 1000 | metres, at most 50000. Governs `address` and `places`; `address_point` has its own fixed 50 m rule |

```json
{"address": {"housenumber": "1906", "street": "Haro Street", "unit": null, "city": "Vancouver",
             "county": "Metro Vancouver Regional District", "state": "British Columbia",
             "postcode": null, "country": "Canada", "country_code": "ca"},
 "address_point": {"housenumber": "1918", "street": "Haro Street", "unit": "101",
                   "city": "Vancouver", "county": null, "state": "British Columbia",
                   "postcode": "V6G 1H6", "country": "Canada", "country_code": "ca",
                   "lat": 49.291842, "lon": -123.138762, "distance_m": 21.4,
                   "source": "StatsCan NAR 2026-06"},
 "places": [ {"..." : "place objects, nearest first"} ]}
```

- `address` is the structured address of the **nearest** result; `null` when nothing is within
  the radius (an open field, the ocean).
- `address_point` is the civic address from the **Statistics Canada National Address Register**:
  the nearest register point **within 50 m** of the query coordinate, or `null`. It sits between
  `address` and `places`, and is present on every response — `null` is an answer, not an omission.
- `places` is the same query's results as place objects — up to 10 (`GEORS_REVERSE_LIMIT`).
  It is one engine call, not two: the address is the first row of the list.

**`address_point`'s members**, in the order they appear, mirroring the `address` object so a consumer
can hand it over unchanged:

| Member | Type | Contents |
|---|---|---|
| `housenumber` | string\|null | the register's civic number **with its suffix**: `CIVIC_NO` + `CIVIC_NO_SUFFIX` (`"12"`, `"12A"`) |
| `street` | string\|null | the official street name with its type expanded to a word and its direction kept (`"Haro Street"`, `"West Georgia Street"`); see the mapping below |
| `unit` | string\|null | `APT_NO_LABEL` — the sub-address, when the register carries one (`"101"`) |
| `city` | string\|null | the census-subdivision name (`CSD_ENG_NAME`), else the mailing municipality title-cased (`MAIL_MUN_NAME`) |
| `county` | **always `null`** | the register has no county field; the member exists so the object has the same shape as `address` |
| `state` | string\|null | the province's full name (`"British Columbia"`), matching `address.state` |
| `postcode` | string\|null | formatted as Canada Post writes it, `"V6G 1H6"` — not the register's compact `V6G1H6` |
| `country` | string\|null | `"Canada"` — the register is Canada-only |
| `country_code` | string, always present | `"ca"` |
| `lat`, `lon` | number | the register point's own coordinate, not the query's. A building point where the register has one, else the blockface's representative point |
| `distance_m` | number | metres from the query coordinate to that point, one decimal |
| `source` | string, always present | the register edition, `"StatsCan NAR 2026-06"`. Show it; it is the licence attribution in machine-readable form (§17.1) |

**The 50 m rule is fixed and is not the `radius` parameter.** `address` and `places` search the
`radius` the caller sends; `address_point` is either within 50 m of the coordinate or it is `null`. A
`radius=5000` request does **not** widen it, and a `radius=10` request does not narrow it. The number
is `MAX_DISTANCE_M` in `src/nar.rs` and it is the whole point of the member: a register point further
than 50 m is a different building, and naming it would be worse than saying nothing.

**Street types are expanded, not passed through.** `OFFICIAL_STREET_NAME` + the type + the direction
becomes one string, with these abbreviations turned into words: `AVE`→Avenue, `ST`→Street, `RD`→Road,
`DR`→Drive, `LN`/`LANE`→Lane, `PL`→Place, `CRES`→Crescent, `CRT`/`CT`→Court, `WAY`→Way, `HWY`→Highway,
`BLVD`→Boulevard, `TERR`→Terrace, `PKWY`→Parkway, `SQ`→Square, `CIR`→Circle, `RTE`→Route. Anything else
is kept verbatim — including the French forms (`RUE`, `AV`, `BOUL`, `CH`), which is the honest answer
for a register that is bilingual rather than a guess at a translation.

**Tie-break: strictly nearest, and deterministic.** Equal distances keep the **earlier record in the
index**, and the index is written sorted by latitude then longitude with a stable sort, so the same
query on the same file always answers with the same point. There is no random or hash-ordered
comparison to depend on, and a rebuilt index of the same edition reproduces the same order.

**`address_point` may name a different building than `address` — read both, assume neither.** Measured
at `49.2917124,-123.1385431`: `address` is **1906 Haro Street** at 0.0 m, while `address_point` is
**1918 Haro Street** at 21.4 m. The 1906 register point does exist; it sits 7.8 m from a nearby probe
point and about 30 m from this query, so the register's nearest point to *this* coordinate is the
neighbouring building. The member means "the nearest register point", is computed from the register
alone, and knows nothing about what OpenStreetMap has at that coordinate. A consumer that wants the
map's address reads `address`; one that wants a civic number reads `address_point`; one that shows
both must label them, because they can disagree by a house.

**The same member on the raw route, and where you will not find it.** `GET :2323/reverse` — the
sidecar's proxy of geors' own route — carries `address_point` as a **GeoJSON foreign member** at the
top level of the `FeatureCollection`, beside `features` (§4). `POST /v1/batch` items with
`"op": "reverse"` inherit it unchanged, because they run the same handler. The **engine on `:2322` is
unchanged** and has no `address_point` anywhere.

**No outbound call.** The lookup is a binary search over a local index already in memory. `/v1/reverse`
makes no network request for it, cannot be slowed by one, and does not depend on any service being up
— see §17.1 for the file, the environment variable and what happens when it is missing.

**Licence.** The data is the Statistics Canada National Address Register, June 2026 edition, under the
**Statistics Canada Open Licence**. Any surface that shows this address must carry:

> Adapted from Statistics Canada's National Address Register, 2026-06. This does not constitute an
> endorsement by Statistics Canada of this product.

### 17.9 `GET /v1/place/{osm_type}/{osm_id}`

`osm_type` is `N`, `W` or `R` (case-insensitive; `node`, `way`, `relation` are accepted too).
Returns `{"place": {...}}`, with `distance_m: null`.

- Unknown id → **404** `not_found`.
- Unparseable type → **400**, and the message names the expected values.
- This is the "business card" route: the whole contact and detail tag set, plus `open_now`.

### 17.10 `GET /v1/regions`

| Parameter | Type | Notes |
|---|---|---|
| `lat`, `lon` | number | required |

```json
{"regions": [{"layer": "city", "name": "Vancouver", "country_code": "ca"},
             {"layer": "county", "name": "Greater Vancouver", "country_code": "ca"},
             {"layer": "state", "name": "British Columbia", "country_code": "ca"},
             {"layer": "country", "name": "Canada", "country_code": "ca"}]}
```

District → country, most specific first, from the areas whose polygons contain the point
(the engine's `/contains`). **An empty list is a normal answer**: area polygons come from the
import, and a partition imported without boundary relations has none. It is not an error and
does not mean the point is nowhere.

### 17.11 `GET /v1/search/within` — the province/state restriction

| Parameter | Type | Default | Notes |
|---|---|---|---|
| `q` | string | — | free text. One of `q`, `category` is required; both may be given |
| `category` | string | — | a term or an `osm_tag` filter, applied together with `q` |
| `state` | string | — | `BC`, `British Columbia`, `Washington`: name or code, resolved through the table in §17.13. Applied as a filter on each result's `state` |
| `country` | string | — | ISO alpha-2, a hard filter inside the engine |
| `lat`, `lon` | number | — | with `radius`, the search area |
| `radius` | number | 2000 | metres, at most 50000; requires `lat`/`lon` |
| `bbox` | string | — | `min_lon,min_lat,max_lon,max_lat` — the alternative to a point |
| `open_now` | bool | `false` | |
| `limit` | integer | 20 | at most 100 |
| `page` | string | — | |

Response: `{"results": [place...], "next_cursor": "..."}`.

- With a point, results are ordered by distance and carry `distance_m`; with only a `bbox`,
  they are ordered by importance and `distance_m` is `null`. Paging follows that order.
- The state filter is a post-filter over the candidate window (§17.15), because the engine has
  no `state` filter. `state=Alberta` over Vancouver data returns an empty list, not an error.
- `state` and `country` are independent: `country=ca&state=BC` is the precise form,
  `state=BC` alone resolves the spelling and leaves the country to the data.

### 17.12 `POST /v1/batch`

```json
{"requests": [
  {"op": "geocode",  "params": {"q": "12 Main St Burnaby"}},
  {"op": "detail",   "params": {"osm_type": "N", "osm_id": 123456}},
  {"op": "nearby",   "params": {"lat": 49.2827, "lon": -123.1207, "radius": 500, "category": "coffee"}},
  {"op": "reverse",  "params": {"lat": 49.2827, "lon": -123.1207}}
]}
```

```json
{"results": [
  {"ok": true,  "result": {"results": [ {"..." : "geocode result"} ]}},
  {"ok": true,  "result": {"place": {"..." : "place"}}},
  {"ok": true,  "result": {"results": [ {"..." : "place"} ], "next_cursor": null, "total_returned": 3}},
  {"ok": false, "error": {"code": "bad_request", "message": "'lat' and 'lon' are required"}}
]}
```

- **Ops**: `geocode`, `reverse`, `detail`, `nearby`. Anything else is a per-item error, not a
  failed batch.
- **At most 50 items** (400 above that, or an empty list).
- **Results are in request order**, each with `ok: true|false`; one item's failure never fails
  another. A 400/404/502 from the matching `GET` route becomes that item's
  `error.code`/`error.message`.
- **Bounded concurrency**: at most 8 engine calls in flight at once (`GEORS_BATCH_CONCURRENCY`),
  enforced by a shared permit gate, so a 50-item batch queues rather than swamping the index.
- `params` are the matching `GET`'s query parameters as JSON; strings, numbers and booleans
  are all accepted. A parameter that is an object is a 400 for that item.

### 17.13 Open-now: `opening_hours`, timezones and the tri-state

`open_now` is `true` (open by the parsed schedule at the place's local time), `false` (closed
by it), or `null` (**hours absent, hours unparseable, or the place's timezone unknown**).
`null` is never treated as open, and never as closed.

**The parser** (`sidecar/crates/geors-sidecar/src/hours.rs`) covers the forms that dominate
OSM shop and service data:

| Covered | Example |
|---|---|
| Weekday selectors, ranges, lists, wrapping ranges | `Mo-Fr 09:00-17:00`, `Mo,We,Fr 09:00-12:00,13:00-18:00`, `Sa-Mo 22:00-02:00` |
| Time lists | `Mo-Fr 08:00-12:00,13:00-17:00` |
| `24/7`, `off`, `closed` | `24/7`, `Su off`, `24/7; PH off` |
| Several rules, later wins | `Mo-Fr 09:00-17:00; Sa 09:00-13:00; Su off` |
| Intervals past midnight | `Fr,Sa 18:00-02:00`, `Sa 20:00-26:00` |
| Calendar dates and ranges | `Dec 25 off`, `Dec 25 10:00-14:00`, `Dec 24-26 off`, `Dec 25-Jan 01 off` |
| A weekday with no time = all day; a date with no time = closed | `Mo-Sa`, `Dec 25` |
| `PH` (public holidays), quoted comments, `A \|\| B` fallbacks | `Mo-Fr 09:00-17:00; PH off`, `Mo-Fr 09:00-17:00 "by appointment"` |

**Not covered**, and therefore `null`: `sunrise`/`sunset`, open-ended times (`09:00+`),
`week 1-5/2`, `easter`, month-only selectors (`Jun-Aug`), free text. A value that mixes
covered and uncovered syntax is `null` as a whole — dropping the unreadable part could turn a
closed place into an open one, which is the one error this field must not make.

**`PH` is parsed and ignored.** The service holds no public-holiday calendar, so it cannot
know whether a `PH` selector applies today. Ignoring it leaves ordinary days exactly right and
holiday overrides unsaid; a value whose only content is `PH` is `null`.

**Timezones** (`src/regions.rs`): country code + state name → IANA zone, compiled in
because the distroless image has no `/usr/share/zoneinfo`.

- Canada and the United States by province/state — name or code (`BC` and `British Columbia`
  are the same request) — plus Australia by state, and a country default for ~130 countries.
- **Multi-zone states use their largest population's zone**: far-west Texas (El Paso) and the
  Florida panhandle are an hour off, which is the documented cost of one zone per state.
- An unknown country/state combination yields `null`, never a guessed offset.
- A state name the table knows is trusted even when the country code does not resolve; the
  name is the stronger signal.

`/v1/search/within?state=` reuses the same table, so `state=BC` matches a result whose
`address.state` is `British Columbia`.

### 17.14 The category map

`sidecar/crates/geors-sidecar/categories.toml`: TOML, `[categories]` term → list of `osm_tag`
filters, `[aliases]` phrase → term. Photon's grammar, so a leading `!` excludes
(`!amenity:parking`) and a bare key or bare value works (`shop`, `:cafe`).

```toml
[categories]
pharmacy = ["amenity:pharmacy", "healthcare:pharmacy"]
grocery  = ["shop:supermarket", "shop:grocery", "shop:greengrocer", "shop:farm"]

[aliases]
"drug store" = "pharmacy"
"depanneur"  = "convenience_store"
```

- Lookup is case- and separator-insensitive: `Hardware Store`, `hardware store` and
  `hardware_store` are the same term.
- **A raw filter always works**: any value containing `:` (or starting with `!`) is passed to
  the engine unchanged, so `category=amenity:pharmacy` needs no entry in the file. The map is a
  convenience, not a gate.
- An unknown term is a 400 that names the way out (use a term from `/v1/categories`, or an
  `osm_tag` filter). The message does not list all 114 terms; `/v1/categories` does.
- Add a term: edit the file, `cargo build`, redeploy — or set `GEORS_CATEGORIES_FILE` to an
  alternative file, which is read at startup and validated (every filter must parse, every
  alias must point at a term) with the offending term named on failure.

### 17.15 Paging, and its one limit

geors caps `limit` and has no `offset`, so a page cannot be "rows 20–40". Instead:

**The parameter that carries the cursor is `page` — not `cursor`.** Pass the previous response's
`next_cursor` back as `page=<next_cursor>`. Because unknown parameters are silently ignored (§17.2),
a walk that passes `cursor=…` gets page 1 again every time: the same rows, the same `next_cursor`, no
error — which reads exactly like a broken cursor *(measured 2026-12-21; a correct walk returns
advancing distances, then an empty page with `next_cursor: null`)*.

1. each request draws up to **500 candidates** from the engine (`GEORS_PAGE_WINDOW`), nearest
   first;
2. the open-now and state filters are applied to those candidates;
3. everything at or before the cursor — `(distance, osm_type, osm_id)`, compared as a total
   order — is dropped;
4. the next `limit` are returned, with `next_cursor` set when there may be more: because the
   page was full, or because the window was full.

**`next_cursor` is evidence about the window, never about the data.** A full page always carries
one. A short page that carries one means the window was full and the request's filter trimmed it —
the walk continues. A short page with no cursor means the window was exhausted. **An empty page
carries no cursor, and it means either that nothing inside the window matched or that the window was
full and the filter emptied it — the two are indistinguishable, and a caller must read an empty page
as "the walk may have been truncated", never as "there is nothing more".**

**The consequence, stated plainly:** a result set larger than the window pages to the window
and stops. A 2000-row `nearby` query walked at `limit=100` returns five full pages of 100 — **each
one carrying a `next_cursor`** — and the sixth request comes back empty with `next_cursor: null`:
500 rows and then nothing, and that sixth page is not a page of data. Raise `GEORS_PAGE_WINDOW` if
you page deeper than 500; the cost is one engine query returning more rows, not a memory blow-up.

The cursor is opaque: base64url of a versioned record. It carries the sort key and the radius,
so a follow-up request that omits `radius` looks at the same window. A malformed or invented
cursor is a 400, never a different result set. Cursors do not expire, but they are only
meaningful against the same data generation (`/status.generation`): after an import the same
cursor may skip or repeat rows.

### 17.16 The raw routes on this service

`/search`, `/api`, `/reverse`, `/nearest`, `/lookup`, `/contains`, `/status` and `/metrics`
are the routes of §1–§15, answered in-process by the same library calls
(`sidecar/crates/geors-sidecar/src/raw.rs` mirrors `crates/geors-api/src/`). Same paths, same
parameters, same defaults, same limits, same GeoJSON bodies, same feature properties — a
client of the geors server needs only the port changed.

Three differences, all deliberate:

- **The error body** is the sidecar's `{"error": {"code", "message"}}` (with 400 and 502 where
  geors answers 400 and 500), not geors' `{"error": "..."}`. Everything else about a failure —
  which input causes it, the message text — is unchanged.
- **`/reverse` carries one extra member**: `address_point`, a GeoJSON foreign member at the top
  level of the `FeatureCollection` (§4, §17.8). `null` when no register point is within 50 m or no
  register is loaded; the `features` array is byte-for-byte what geors would answer.
- **`/status` always answers.** geors cannot start without data; this service can, so before
  the first partition is loaded `/status` returns `200` with `"status": "no_data"` and
  `"partitions": []` rather than a connection failure. Use it as the readiness probe.

### 17.17 Limits and defaults

| Route | `limit` | Radius | Notes |
|---|---|---|---|
| `/v1/nearby` | default 20, max 100 | default 1000 m, max 5000 m | window 500 |
| `/v1/nearest` | `count` default 3, max 20 | `max_radius` default 20000 m, max **100000 m** | ladder from 250 m |
| `/v1/geocode` | default 1, max 20 | — | `near_lat`/`near_lon` bias only |
| `/v1/reverse` | fixed 10 (`GEORS_REVERSE_LIMIT`) | default 1000 m, max 50000 m | |
| `/v1/place` | — | — | one place |
| `/v1/regions` | — | — | all containing areas |
| `/v1/search/within` | default 20, max 100 | default 2000 m, max 50000 m | window 500 |
| `/v1/batch` | max 50 items | — | ≤8 calls in flight |
| `/v1/corridor` | default 50, max 200 | `width` default 200 m, max 2000 m | ≤100 points, ≤120 samples |

**The message names a parameter you did not send.** `nearest` validates `count` and `max_radius`
through the shared parameter helper (`src/params.rs:44-65`), so the text is the helper's, not the
route's: `count=25` is answered `'limit' must be at most 20`, and `max_radius=150000` is answered
`'radius' must be at most 100000 metres` (`max_radius`'s cap is
`ABSOLUTE_MAX_RADIUS_M = 100_000.0`, `src/v1/nearest.rs:28-29`, checked at `:97-107`). A zero or
negative `max_radius` is `'radius' must be a positive number of metres`. Each refusal is a 400 and
each is correct — but **do not parse the parameter name out of the message** to learn which field you got
wrong: the caller already knows what it sent, and the wording belongs to a helper shared by several
routes, so it may be reworded without notice. Match on the status code and the field you filled in,
never on the string.

**The corridor's trade-off**: the route is sampled every `width` metres, one radius query per
sample, capped at 120 samples (`GEORS_CORRIDOR_MAX_SAMPLES`). A route that needs more is
scanned with a wider spacing than `width`, so places can be missed between samples on a very
long corridor — a 10 km route with a 50 m width is searched coarsely. Raise the cap if that
matters; each sample is one engine query.

### 17.18 What was verified, and what was not

**Verified by running it** (2026-12-21, branch `feat/sidecar`):

- `cargo test` — **85 tests, all passing**: 65 unit tests (the `opening_hours` parser and its
  tri-state, the timezone and state table, the category map, cursor encode/decode, distance and
  sampling geometry, ordering, parameter policy, error mapping) and 20 handler-level tests that
  run the real router against a real partition built by
  `geors_index::write_partition_from_places` — every `/v1` route, the raw routes, paging to
  exhaustion, the 404/400/503 shapes, batch ordering and per-item errors, corridor dedupe and
  ordering, and a hot reload that picks up a rewritten `GENERATION`.
- `cargo clippy --all-targets` — **clean**, no warnings.
- `cargo fmt --check` — clean.
- `docker build -f sidecar/Dockerfile .` — the release image builds
  (`geors-sidecar:local`, distroless `cc-debian12:nonroot`), and the container **runs**: against
  an empty read-only data directory it served `/status` → `{"status":"no_data",...}`,
  `/v1/categories` → 114 terms, `/v1/nearby` → 503 `busy` with the message naming the import
  command, and `/metrics` → `geors_partitions 0` with the build info line *(observed)*.

**Verified against the live deployment** (2026-12-21, `10.0.0.242`, both containers up, `/status`
answering `ok` on `:2322` and `:2323` with the same `generation`):

- **The logs carry no coordinates** — a grep of both containers' logs for a `lat`/`lon` pair
  returned **0 hits** *(observed 2026-12-21)*.
- **The walk §17.15 describes is the walk the service performs**: six requests at
  `radius=5000&limit=100`, each following the previous `next_cursor`, returned **five pages of 100
  rows, each with a cursor, then a sixth page empty with `next_cursor: null` — 500 rows in total**
  *(observed 2026-12-21)*.
- **A place object carries 41 members**, read from `/v1/place` against the real index
  *(observed 2026-12-21)*.
- **`/v1/categories` answers 114 terms** against a loaded index — the same catalogue the image
  answered with no data at all, which is the point: the list is the sidecar's, not the index's.
- **The nearest three open places** — `of=restaurant&kind=category&count=3&open_now=true` at 12:25
  MST returned **three** open places (11.1 / 123.1 / 165.2 m, `radius_used_m 250.0`), which is what
  a caller wants and **not** what the same request returned an hour earlier: at 11:38 MST it
  returned **one** (123.1 m, `radius_used_m 50000.0`), and `count=5` returned **four** at
  `radius_used_m 50000.0`, all on the **same unfixed image**. The route reads the six nearest
  restaurants and filters them; one of those six was open at 11:38 and three were open at 12:25.
  **A single live reading therefore cannot tell this defect from lunchtime** — which is why the
  proof of any repair is a pinned-clock test, and a live curl is corroboration with its hour
  recorded *(observed 2026-12-21, twice, unchanged code)*.

**Verified against the live deployment — the address register and `address_point`** (2026-12-22
19:25–19:27 MST, `10.0.0.242`, deployed image `sha256:c955265fcd96…` from commit `ade0aba`, sidecar
`StartedAt 2026-12-23T02:25:17.428Z`):

- **A register address on a real street**, `curl :2323/v1/reverse?lat=49.2917124&lon=-123.1385431
  *(observed)*: `address` unchanged — 1906 Haro Street, Vancouver, British Columbia, `postcode: null`;
  `address_point` `{"housenumber": "1918", "street": "Haro Street", "unit": "101", "city": "Vancouver",
  "county": null, "state": "British Columbia", "postcode": "V6G 1H6", "country": "Canada",
  "country_code": "ca", "lat": 49.291842, "lon": -123.138762, "distance_m": 21.4,
  "source": "StatsCan NAR 2026-06"}`. **The two name different houses**, which is the caveat in §17.8
  measured rather than argued: 1906 at 0.0 m from the map, 1918 at 21.4 m from the register.
- **A real hit where the map has nothing**: `49.2640,-122.9740` (Burnaby) answered `address_point`
  **6269 Broadway, Burnaby, V5B 2Y3, at 15.8 m** *(observed)*. This is the case the member exists for.
- **The null cases, all three** *(observed)*: Burrard Inlet `49.3100,-123.1600` → `null`; English Bay
  `49.2850,-123.1500` → `null` (and `address` still answers with the city, as before); Seattle
  `47.6062,-122.3321` → `null` **with the key present**, which is the Canada-only rule answering
  honestly rather than erroring.
- **The raw route carries it**: `:2323/reverse` returned the `FeatureCollection` with the same object
  as the foreign member, and a `POST /v1/batch` reverse item returned the same `address_point`
  *(observed)*.
- **No latency regression**: twenty calls from the workstation before the deploy (19:13 MST) were
  median **5.30 ms**, p90 **12.30 ms**; after it (19:27 MST) median **5.06 ms**, p90 **6.70 ms** (min
  4.67, max 7.93). The register read adds memory to the process, not time to the request path.
- **The deploy is the one that added it**: commit `ade0aba6be9f28ba52d1eab0b445a1490628429c` on
  `feat/sidecar`, image `sha256:c955265fcd96116cb359a6ee3399c17b15c51b60ae20d22f51973f1ad44194e5`,
  rollback tag `geors-sidecar:rollback-20261222-1924` (`sha256:36a0ef6d2e5e…`). Sidecar
  `StartedAt 2026-12-23T02:25:17.428Z`; **the engine was not restarted** and kept
  `StartedAt 2026-12-21T20:20:33.396Z`. Generation `1797874200.550951907` on **both** ports,
  `loaded_unix 1797992718`, `/status` `ok`, `RestartCount 0`, `/data` still `ro`. A grep of the
  sidecar's logs for every coordinate queried in this pass returned **0 hits**.
- **126 tests pass**: 89 library tests (24 of them the register importer and index), 10 `nar-build`
  tests, 27 API tests.

**Not verified:**

- **Ranking quality and latency on the real index.** The readings above are single probes at one
  hour, not a benchmark: nothing here says what a query costs at p95, or whether the ranking is any
  good. The handler tests prove the wiring on a synthetic partition, not the answer quality on real
  OSM data.
- **Cold `/contains` timing — measured 2026-12-21, container-cold only.** `ca` 90.090 ms and `us`
  374.040 ms on the first call after `docker restart geors-geors-1`, against 0.42 / 0.39 ms warm
  (§11.10.1). That is *container*-cold: the files stayed in the host page cache. **Disk-cold is still
  unmeasured** — a booted host, or a data directory evicted from cache, will be slower than those
  numbers.
- **The interrupted update.** The claim that a run killed mid-import leaves the previous data
  serving (atomic partition replacement, `GENERATION` last) is read from the source and has not
  been tested by killing one.
- **`open_now` over the deployment's own `opening_hours` text.** The parser is unit-tested on the
  forms listed in §17.13; the import has run, but nobody has measured what share of the
  *deployment's* `opening_hours` text it reads. Expect `null` for the long tail
  (`sunrise-sunset`, month selectors, free text).
- **Timezone coverage beyond Canada/US/Australia** is a country-level table; a place in a
  multi-zone country outside those three gets its country's default zone, which may be an hour
  or more off.
- **Throughput under concurrency** is unmeasured: no load test has been run on this service.
- **The register's own accuracy, and its stability across editions.** One edition (`2026-06`) has been
  imported and no second one compared. The import drops a row with no point (65,083 of 17,362,476), but
  how often a blockface representative point stands in for a missing building point has not been
  counted per address, and nothing here measures whether a register point is on the right building —
  the Haro Street reading (§17.8) shows it can be the neighbouring house. The tie-break order is a
  property of the file built today; a rebuilt index of a different edition has not been compared
  against it.
- **What the register does *not* fill.** A point with no register address within 50 m answers `null`
  even when a register address exists 60 m away. The 50 m rule was chosen, not measured against a
  street's real geometry, and 65,083 rows have no point at all.

### 17.19 Recipes

```sh
# Drug stores within 500 m, nearest first
curl 'http://10.0.0.242:2323/v1/nearby?lat=49.2827&lon=-123.1207&radius=500&category=drug%20store'

# ... only the ones open now
curl 'http://10.0.0.242:2323/v1/nearby?lat=49.2827&lon=-123.1207&radius=500&category=pharmacy&open_now=true'

# Page 2 of that query: take next_cursor from page 1 and pass it back as page=
curl 'http://10.0.0.242:2323/v1/nearby?lat=49.2827&lon=-123.1207&radius=500&category=pharmacy&page=<next_cursor>'

# The nearest three Starbucks, and how far the search had to reach
curl 'http://10.0.0.242:2323/v1/nearest?lat=49.2827&lon=-123.1207&of=Starbucks&kind=brand&count=3'

# An address, resolved
curl 'http://10.0.0.242:2323/v1/geocode?q=12%20Main%20St%20Burnaby&country=ca&limit=3'

# What is at this point — address (the map's), address_point (the Statistics Canada register, or null), places
curl 'http://10.0.0.242:2323/v1/reverse?lat=49.2917124&lon=-123.1385431'

# The full business card for one place
curl 'http://10.0.0.242:2323/v1/place/N/123456'

# Cafes in British Columbia within 2 km, open now
curl 'http://10.0.0.242:2323/v1/search/within?category=cafe&state=BC&lat=49.2827&lon=-123.1207&radius=2000&open_now=true'

# Coffee along a drive from downtown to Burnaby
curl 'http://10.0.0.242:2323/v1/corridor?polyline=49.2827,-123.1207;49.2488,-122.9805&width=250&category=coffee'

# Four questions in one round trip
curl -X POST 'http://10.0.0.242:2323/v1/batch' -H 'content-type: application/json' -d '{
  "requests": [
    {"op": "geocode", "params": {"q": "12 Main St Burnaby", "country": "ca"}},
    {"op": "nearby",  "params": {"lat": 49.2827, "lon": -123.1207, "radius": 300, "category": "coffee"}},
    {"op": "detail",  "params": {"osm_type": "N", "osm_id": 123456}},
    {"op": "reverse", "params": {"lat": 49.2827, "lon": -123.1207}}
  ]}'

# Readiness, then a probe that must return a hit
curl -s http://10.0.0.242:2323/status        # "status": "no_data" means wait
curl -s 'http://10.0.0.242:2323/v1/geocode?q=Vancouver'
```
