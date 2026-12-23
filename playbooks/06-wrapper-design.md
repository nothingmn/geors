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
  "cuisine": null, "wikidata": null, "wikipedia": null
}
```

Routes (query params unless noted):

| Route | Params | Returns |
|---|---|---|
| `GET /v1/categories` | — | list of supported plain-language terms and the OSM tag filters each expands to |
| `GET /v1/nearby` | `lat`, `lon`, `radius` (m, ≤5000), `category` (term or `osm_key:value`), `open_now` (bool, default false), `limit` (default 20, max 100), `page` cursor (opaque, from previous response) | `{results:[place...], next_cursor: string|null, total_returned: n}` sorted by `distance_m` asc |
| `GET /v1/nearest` | `lat`, `lon`, `of` (text: brand or category term), `kind` (`brand|category|any`, default any), `count` (default 3, max 20), `max_radius` (m, default 20000, **max 100000**), `open_now` | `{results:[place...], radius_used_m: n`} sorted by distance |
| `GET /v1/geocode` | `q`, `country` (optional, alpha-2), `near_lat`, `near_lon`, `limit` (default 1, max 20) | `{results:[{formatted_address, housenumber, street, city, county, state, postcode, country, country_code, lat, lon, type, importance, score, osm_type, osm_id}]}` |
| `GET /v1/reverse` | `lat`, `lon`, `radius` (m, default 1000) | `{address: {...structured...}, address_point: {...}\|null, places:[place...]}` — best address, the nearest **Statistics Canada register** point within 50 m (or null), plus nearby named places |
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

**`open_now=true` spends candidates, and the spend is capped.** The route reads the nearest
candidates and then filters them, so a head full of closed places would answer fewer than `count`.
It deepens instead: the first fetch asks for `count.max(open_now_min_candidates)` — **50 by
default** — clamped to the cap, each further fetch multiplies by **4**, and the rung stops at
`min(open_now_max_candidates, page_window)` — **500 by default**, so the filter can never make a
request read more than the window the route promised never to exceed. Past that cap the route
returns a short page rather than a longer search. **These caps are the design** and ship with the
deepening change; the image built on 2026-12-21 reads a fixed `count + 3` head, which is why a
`count` larger than the open places in that head answers short today (§17.18 of the API reference).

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

## Decisions taken while building the sidecar (2026-12-21, branch `feat/sidecar`)

The contract above is what was built, with these decisions where it was silent or ambiguous.
Each is implemented, not proposed; the code is in `sidecar/crates/geors-sidecar/`.

1. **No `status` field on the place object.** `open_now` alone carries the tri-state, and a
   client that expected a string there gets nothing rather than a redundant copy. The contract
   example used to carry a `"status": "open_now is true|false|null (...)"` description line; it
   was deleted on 2026-12-21 because a wrapper's builder read it as a field to implement, which
   is a defect the .NET client actually shipped. `src/place.rs`.
2. **503 has a real cause: no data loaded.** A request that arrives before the first partition
   is opened answers `503 {"error":{"code":"busy"}}` naming the import command, and `/status`
   answers `"status": "no_data"`. The process starts without data and retries every 5 s
   instead of crash-looping behind a running import (`src/state.rs`). geors itself cannot start
   without data, so this case does not exist there.
3. **`/v1/nearby` without a `category`** returns points of interest (`layer=poi`) — "what is
   around me" — rather than every house and street segment. With a category, the tag filter
   decides and all layers are considered.
4. **Paging is a bounded window.** Each request draws at most 500 candidates
   (`GEORS_PAGE_WINDOW`) and returns the part after the cursor; a result set larger than the
   window pages to 500 and stops with `next_cursor: null`. The engine has no `offset`, and a
   second `search` call cannot be told where to resume. Raise the window to page deeper.
   An empty page that carries no `next_cursor` is not proof that nothing else matched: if the
   filter emptied a full window, the walk was truncated at the window and the answer is short.
   Read it as "there may be more", never as "there is nothing more". `src/cursor.rs`.
5. **`/v1/search/within`'s `state` filter is a post-filter** over those 500 candidates, not a
   pre-constraint from the region's bbox. The bbox route was rejected: it needs a second
   lookup for the region's own extent, and it would silently drop results when the region's
   polygon is missing from the partition. Consequence: a state filter over a very dense area
   may return a short page (`next_cursor` continues).
6. **`/v1/reverse` returns one engine call, twice over**: the nearest row's structured address
   as `address` (null when nothing is within the radius) and the same rows as `places`
   (10, `GEORS_REVERSE_LIMIT`). No `limit` parameter, per the contract.
7. **`/v1/nearest` reports `radius_used_m`** — the rung of the ladder (250 m … `max_radius`)
   the answer came from, or `max_radius` when nothing was found. `kind=any` treats the term as
   a category when the map knows it and as brand text otherwise; `kind=category` with an
   unknown term is a 400.
8. **`/v1/corridor` is sampled at most 120 times** and widens its spacing beyond that, so a
   route long relative to `width` is searched coarsely rather than with hundreds of queries.
   `limit` is capped at 200 (the contract gave a default only). `distance_m` on a corridor
   result is the distance to the route, not to the sample. `src/v1/corridor.rs`, `src/geo.rs`.
9. **`/v1/batch`'s unknown `op` is a per-item error**, not a 400 for the whole request: a
   client that sends one bad item still gets the other 49 answers. `op` names are
   `geocode|reverse|detail|nearby`, as the contract listed.
10. **Raw routes keep geors' bodies but not geors' error shape.** `{"error":{"code","message"}}`
    everywhere the sidecar answers, including `/search`; a geors client that parses
    `error` as a string must change that one line. Success bodies (GeoJSON, `/status`,
    `/metrics`) are unchanged.
11. **`payment`/`diet` are `null` when empty**, not `{}`, matching the "absent values are null"
    rule the rest of the object follows.
12. **Timezone coverage**: state-level for Canada, the United States and Australia; a country
    default for ~130 countries; `null` (and therefore `open_now: null`) for anything else.
    Multi-zone states use their largest population's zone. `src/regions.rs`.
13. **`PH` selectors are parsed and ignored** (no holiday calendar); a value whose only
    content is `PH` is `null`. `src/hours.rs`.
14. **The category map ships 114 terms** including every term the requirement named (drug
    store/pharmacy, coffee, restaurant, grocery, hardware store, bank, post office, gas station,
    hotel, school, hospital, dentist, hair salon, liquor store, convenience store, fast food),
    and is overridable with `GEORS_CATEGORIES_FILE`.
15. **The sidecar has its own Cargo workspace and lockfile** (`sidecar/Cargo.lock`), pinned to
    the same axum 0.8.9 / tokio 1.53 / tower-http 0.7 as the root workspace, so the image build
    is reproducible and the two workspaces cannot drift into duplicate dependency trees.
16. **`address_point` comes from a local Statistics Canada register index — no query-time
    outbound call** (2026-12-22, branch `feat/sidecar`). `/v1/reverse` gains one member between
    `address` and `places`: the nearest point of the **National Address Register, 2026-06
    edition**, **within a fixed 50 m** of the query coordinate, else `null`. The index is a
    single 1.17 GiB file read into memory at startup (`GEORS_ADDRESS_POINTS`, default
    `/data/address_points/address_points.bin`), so the answer is a binary search in-process: no
    geocoder, no rate limit, nothing to be down. A missing file is not an error — the member is
    `null` everywhere until a file appears, and the 5 s reload tick picks up a rebuilt one without
    a restart. **Tie-break is deterministic**: equal distances keep the earlier record in an index
    sorted by latitude then longitude with a stable sort. **It is not the map's address and must
    not be presented as one**: measured at 49.2917124,-123.1385431 the map answers 1906 Haro
    Street at 0.0 m while the register's nearest point is 1918 Haro Street at 21.4 m, so the two
    legitimately name different houses and a consumer showing both must label them. Field names
    mirror `address` (`county` is always `null` — the register has no county), street types are
    expanded to words and French forms are kept verbatim, and `source` carries the edition
    (`"StatsCan NAR 2026-06"`). **Licence: Statistics Canada Open Licence** — carry *"Adapted from
    Statistics Canada's National Address Register, 2026-06. This does not constitute an
    endorsement by Statistics Canada of this product."* wherever the address is shown. The raw
    `/reverse` on `:2323` carries the same object as a GeoJSON foreign member; the engine on
    `:2322` is unchanged. The register is **not** refreshed by `update.sh` yet: a new edition is a
    manual `nar-build` rebuild (`05-api-reference.md` §17.1).

## Status (2026-12-21, updated 2026-12-23)

- Shape recorded; sidecar **built and tested** on `feat/sidecar`; the .NET client dispatched
  in parallel on its own branch.
- The `/v1` surface is folded into `05-api-reference.md` §17 (same commit as the code).
- 85 tests passed at the first build (`cargo test`), `cargo clippy --all-targets` was clean, and the
  distroless image built and ran — verified serving 503/`no_data`/114 categories against an empty data
  directory, not against imported data.
- **Now live on 10.0.0.242 with data**: `ca`/`fr`/`us` imported, `/v1` answering against the real
  index since 2026-12-21 13:2x MST, and the register-backed `address_point` shipped on 2026-12-22
  (commit `ade0aba`, image `c955265fcd96…`, 126 tests). The live readings — the two Haro Street
  houses, the Burnaby hit, the three null cases, the before/after latency — are in
  `05-api-reference.md` §17.18; the deployed state is in `04-operations-runbook.md`.
- Still to do outside this branch: the register refresh inside `update.sh` (today a manual
  `nar-build`, §17.1), and a sampling pass over real `opening_hours` values.
