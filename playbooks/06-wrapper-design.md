# 06 — Composed API sidecar + .NET client (shape decided 2026-12-21)

## Decision

**Shape (Rob, 2026-12-21):** keep the geors fork as close to upstream as possible — the field
retention commit is the only change to the engine. The seven composed features live in a **sidecar
container** beside geors, at **http://10.0.0.242:2323**, which **links the geors engine as a Rust
library** (no HTTP hop to geors) and serves:

- the raw geors routes, proxied unchanged at the same paths (`/search`, `/api`, `/reverse`,
  `/nearest`, `/lookup`, `/contains`, `/status`, `/metrics`), and
- the composed routes under `/v1/...` (below).

The **.NET class library** is a dumb typed client of that one base URL: raw endpoints and `/v1`
methods, nothing clever. Owned by Rob's .NET deployment; lives in this fork under `dotnet/` for now
(GitHub CLI/token unavailable here, so no new repo yet).

**Why this shape:** performance equals baking into geors (same process as the index), while the fork
stays upstream-friendly (additive directory only; merge conflicts limited to the field commit's
files). If the sidecar ever needs to become a plain HTTP proxy, the contract does not change.

## The seven composed features (Rob agreed all, 2026-12-21)

1. **Nearest branch of a chain/category** — geors `/nearest` takes no text and `/search` with text is
   relevance-ranked, so the sidecar expands the radius and sorts by `distance` itself.
2. **Open now** — evaluate `opening_hours` for the place's local timezone; tri-state result.
3. **Plain-language categories** — "drug store", "coffee", "pharmacy" → sets of `osm_tag` filters.
4. **Radius / geofence nearby** — "all drug stores within 500 m of lat/lon" (geors does this
   natively; the sidecar adds the category map, order and open-now filter).
5. **Province/state restriction** — results carry `state`; no filter exists in geors, so the sidecar
   filters by `state` or constrains first by the region's bbox.
6. **Paging past 50** — geors caps `limit` at 50 and has no offset; the sidecar pages by
   distance-window or bbox subdivision.
7. **Detail by id + corridor search** — `/lookup` already returns the detail fields (business card);
   "what's along this route" is per-segment radius queries, deduplicated by OSM id, sorted by
   distance to the line.

## Contract v1 for the sidecar (both subagents build against this; deviations update this file)

Base: `http://10.0.0.242:2323`. JSON responses, `Content-Type: application/json`. Errors:
`{"error": {"code": "bad_request|not_found|upstream_error|busy", "message": "..."}}` with 400/404/502/503.
No auth, CORS permissive, same as geors. All responses are plain JSON (not GeoJSON) — normalised for
consumers.

Common place object returned by `/v1` routes:

```json
{
  "osm_type": "N", "osm_id": 123456, "name": "Example Pharmacy",
  "category": "amenity:pharmacy",
  "address": {"housenumber": "12", "street": "Main St", "unit": null, "city": "Burnaby",
              "county": "Greater Vancouver", "state": "British Columbia", "postcode": "V5H",
              "country": "Canada", "country_code": "ca"},
  "lat": 49.2827, "lon": -123.1207, "distance_m": 213.4,
  "phone": "+1 604 555 0100", "website": "https://...", "email": null, "opening_hours": "Mo-Fr 09:00-18:00",
  "open_now": true, "brand": "ExampleChain", "brand_wikidata": null, "operator": null,
  "wheelchair": "yes", "takeaway": null, "delivery": null, "drive_through": null,
  "outdoor_seating": null, "internet_access": null, "air_conditioning": null, "smoking": null,
  "capacity": null, "rooms": null, "stars": null, "image": null, "website_menu": null,
  "ref": null, "check_date": "2026-05-01", "level": null, "payment": null, "diet": null,
  "brand_wikipedia": null, "dogs": null, "reservation": null, "atm": null,
  "cuisine": null, "wikidata": null, "wikipedia": null,
  "status": "open_now is true|false|null (null = hours absent or unparseable)"
}
```

Routes (query params unless noted):

| Route | Params | Returns |
|---|---|---|
| `GET /v1/categories` | — | list of supported plain-language terms and the OSM tag filters each expands to |
| `GET /v1/nearby` | `lat`, `lon`, `radius` (m, ≤5000), `category` (term or `osm_key:value`), `open_now` (bool, default false), `limit` (default 20, max 100), `page` cursor (opaque, from previous response) | `{results:[place...], next_cursor: string|null, total_returned: n}` sorted by `distance_m` asc |
| `GET /v1/nearest` | `lat`, `lon`, `of` (text: brand or category term), `kind` (`brand|category|any`, default any), `count` (default 3, max 20), `max_radius` (m, default 20000), `open_now` | `{results:[place...], radius_used_m: n`} sorted by distance |
| `GET /v1/geocode` | `q`, `country` (optional, alpha-2), `near_lat`, `near_lon`, `limit` (default 1, max 20) | `{results:[{formatted_address, housenumber, street, city, county, state, postcode, country, country_code, lat, lon, type, importance, score, osm_type, osm_id}]}` |
| `GET /v1/reverse` | `lat`, `lon`, `radius` (m, default 1000) | `{address: {...structured...}, places:[place...]}` — best address plus nearby named places |
| `GET /v1/place/{osm_type}/{osm_id}` | — | `{place: place}` (404 if unknown) |
| `GET /v1/regions` | `lat`, `lon` | `{regions:[{layer, name, country_code}]}` district→country, most specific first |
| `GET /v1/search/within` | `q` or `category`, `state` (or `country`), `lat`,`lon`,`radius` or `bbox`, `open_now`, `limit` (default 20, max 100), `page` cursor | `{results:[place...], next_cursor}` — province filter applied |
| `POST /v1/batch` | body `{"requests":[{"op":"geocode|reverse|detail|nearby","params":{...}}, ...]}` (max 50), bounded concurrency (≤8 upstream calls in flight) | `{"results":[{"ok":true,"result":{...}}|{"ok":false,"error":{"code","message"}}]}` same order |
| `GET /v1/corridor` | `polyline` (`lat,lon;lat,lon;...`, max 100 points), `width` (m, default 200, max 2000), `category`, `open_now`, `limit` (default 50) | `{results:[place...]}` deduped by OSM id, sorted by distance to the polyline |

Open-now semantics: `true` = definitely open by the parsed `opening_hours` at the place's local
time, `false` = definitely closed, `null` = hours absent or syntax not parsed. `open_now=true` keeps
only `true`. Timezone: country/state → IANA zone table maintained in the sidecar (e.g. BC →
America/Vancouver; CA → America/Los_Angeles; AB → America/Edmonton; WA/OR/CA US states as
appropriate). Parser covers common OSM forms (days, ranges, `24/7`, `PH off`, comma lists); everything
else is `null` and never treated as open or closed.

Category map: maintained in the sidecar (embedded file), term → list of `osm_key:value` filters;
seeded with common retail/food/health terms (drug store/pharmacy → `amenity:pharmacy`;
coffee → `amenity:cafe`; etc.); unknown term → 400 with the allowed list. `category` also accepts
raw `osm_key:value` so the map is a convenience, not a gate.

## Sidecar repo layout (this fork)

- Directory `sidecar/` with its own Cargo workspace (`Cargo.toml` + crate `geors-sidecar`), depending
  on the geors library crate by path (`../crates/geors` + `../crates/geors-core` etc. as needed).
- Opens the data directory read-only and uses the geors library's hot reload (polls `GENERATION`);
  it never writes to `/data`.
- Its own Dockerfile (multi-stage Rust, same distroless runtime base as geors) and a compose entry
  in `~/geo/deploy` to be added later once the image builds.
- Branch: `feat/sidecar` off `feat/place-details`. The geors engine code on
  `feat/place-details` is not modified by the sidecar work.

## .NET client repo layout (this fork)

- Directory `dotnet/Geors.Client` (class library, .NET 10, `System.Text.Json`, async +
  `CancellationToken` everywhere, DI extension `AddGeorsClient(...)`), with `dotnet/Geors.Client.Tests`.
- Methods mirror this contract exactly (raw: Search, Reverse, Nearest, Lookup, Contains, Status,
  Metrics; composed: Nearby, Nearest, Geocode, ReverseAddress, Place, Regions, SearchWithin, Batch,
  Corridor, Categories). It is a dumb consumer: builds the request, deserialises the response, no
  business logic.
- Branch: `feat/dotnet-client` off `feat/place-details`.
- Unit tests use a fake `HttpMessageHandler` with fixture JSON captured from the API reference; an
  opt-in integration test runs against `GEORS_BASE_URL` when the live server has data.

## Status (2026-12-21)

- Shape recorded; sidecar and .NET client subagents dispatched.
- Sidecar must fold its `/v1` routes into `05-api-reference.md` once implemented (same commit).
- Live server not yet serving (import pending); no `/v1` response captured yet — all examples are
  contract, not observed output.
