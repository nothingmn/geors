# 02 — The 23 requirements against what geors does today

Verdicts are from reading commit `d47fdc1`; nothing was executed against a running instance yet.
**Yes** = works out of the box. **Partial** = works with a workaround, or a piece is missing.
**No** = not supported by the code as written.

| # | Requirement | Verdict | How it is answered / what is missing |
|---|---|---|---|
| 1 | Reverse geocoding lat/lon → address | Yes | `/reverse` with layers, radius, distance to street lines, house → street → city → state hierarchy |
| 2 | Forward geocoding address → lat/lon | Yes | `/search` with prefix, typo tolerance, synonyms, house numbers |
| 3 | Discover nearby businesses/POIs | Yes | `/search?lat&lon&radius&layers=poi` or `/nearest?layers=poi`, with `osm_tag` category filters |
| 4 | Search businesses by name or brand | **Required fork change** | Name yes. `brand` / `brand:wikidata` tags are not read at all (`tags.rs` has no such keys); a chain is only found if the brand text is in the place `name`. Amended 2026-12-21: brand must be kept, returned, and searchable |
| 5 | Search businesses by category | Yes | `osm_tag=amenity:cafe`, `shop:bakery`, bare `amenity`, `!` excludes |
| 6 | Nearest specific business or chain | **Partial** | `/nearest` has no `q`. `search?q=starbucks&lat&lon&radius` ranks by relevance × proximity, not pure distance, so "the 3 nearest Starbucks" is approximate; reliable form is a small radius or stepping radii |
| 7 | Nearest businesses within a category | Yes | `/nearest?lat&lon&layers=poi&osm_tag=amenity:cafe&limit=N` — exact distance order |
| 8 | Search within configurable radius | Yes | `radius` metres on `/search`, `/reverse`, `/nearest`; `max_radius_m` 500 km default |
| 9 | Sort results by geographic distance | **Partial** | Yes for `/nearest` and for `/search` without `q`. No `sort` parameter; a text search is relevance-ranked |
| 10 | Business details: address, phone, website, opening hours | **Required fork change** | Only address is stored today. `Place` and `docs.bin` carry no phone / website / opening_hours; the API has no field to return them. Amended 2026-12-21: every location returns its contact and opening data |
| 11 | Download arbitrary geographic regions | Yes | `geofabrik:<region>`, any URL, local path; bbbike and protomaps also work |
| 12 | Multiple provinces/states/countries at once | **Partial** | Data side yes: each province extract becomes a part (`ca`, `ca@alberta`, `us`, `us@washington` …), searched together. API filter is `country=` only — no `state=`/`province=` filter |
| 13 | Add regions as needed | Yes | Another `geors import`; partitions hot-reload |
| 14 | Periodic data updates | Yes | `[updates] enabled/interval` in-server, or external `geors update`; diffs + base PBF; hot swap at `GENERATION` |
| 15 | Persist all data locally | Yes | Everything under `<data>/`: partitions, `.base/` PBFs, `sources.json`, `.importance/` |
| 16 | Single unified REST API | Yes | One axum server on one port, GeoJSON throughout |
| 17 | Operate offline after import | Yes | Serving reads only local mmap files; network is used by import/update only |
| 18 | Fully self-hosted | Yes | Single container, local data dir |
| 19 | Free and open-source | Yes | MIT; data is ODbL (attribution required) |
| 20 | No API keys / external auth | Yes | None in the code |
| 21 | No subscriptions or per-request fees | Yes | — |
| 22 | No cloud dependency | Yes | — |
| 23 | Automated deployment, configuration, maintenance | Yes, we supply it | Upstream ships only a bare `Dockerfile`. Compose file, volumes, update schedule, health probe and logs are ours to write |

## Amendment 2026-12-21 — location detail fields (Rob's decision)

**Rob's instruction:** include the extra location data the importer currently discards — contact
details, opening hours, brand — on every location returned by the API.

This is now a **required part of the deployment**, not an optional extra: the fork changes before
the stack is deployed. The playbook's job here is to hold the agreed field list and the change scope.

### Field list (proposed scope; confirm only if the list is wrong)

Kept at import, stored per place, returned as GeoJSON properties by every endpoint:

| Output field | OSM source keys (first present wins) | Notes |
|---|---|---|
| `phone` | `phone`, `contact:phone` | |
| `website` | `website`, `contact:website` | |
| `email` | `email`, `contact:email` | |
| `opening_hours` | `opening_hours` | OSM opening_hours syntax, passed through as text |
| `brand` | `brand` | also made **searchable** as text (req 4) |
| `brand_wikidata` | `brand:wikidata` | chain identity |
| `operator` | `operator` | |
| `wikidata` | `wikidata` | already read for importance, not returned today |
| `wikipedia` | `wikipedia` | same |
| `cuisine` | `cuisine` | restaurant type, useful filter text |

### Field list — decided by Rob 2026-12-21

**Accepted (in):** the ten core fields above, plus:

| Output field | OSM keys | State |
|---|---|---|
| `wheelchair` | `wheelchair` | ACCEPTED |
| `takeaway`, `delivery`, `drive_through` | same | ACCEPTED |
| `outdoor_seating`, `internet_access`, `air_conditioning`, `smoking` | same | ACCEPTED |
| `capacity`, `rooms`, `stars` | same | ACCEPTED |
| `image` | `image` | ACCEPTED (URL to third-party host; not copied locally) |
| `website_menu` | `website:menu` | ACCEPTED |
| `ref` | `ref` | ACCEPTED |
| `check_date` | `check_date`, `survey:date` | ACCEPTED |
| `level` | `level` | ACCEPTED |
| `addr_unit` | `addr:unit`, `addr:suite` | ACCEPTED |
| `payment` | `payment:*` (cash, credit_cards, debit_cards, contactless, …) | ACCEPTED — small map |
| `diet` | `diet:*` (vegan, vegetarian, gluten_free, …) | ACCEPTED — small map |
| `brand_wikipedia` | `brand:wikipedia` | ACCEPTED |

**Declined (out):**
- `operator_wikidata` — Rob does not want it shown; it is not used by any internal mechanism in geors
  (importance uses the place's own `wikidata`, not the operator's), so it is dropped entirely.
- `contact_social` (facebook / instagram / twitter / youtube) — skipped.
- `alt_name`, `official_name`, `short_name` — already read for search only; **not returned**.
- `description`, `fax` — declined.
- `socket:*`, `fuel:*` — not included.

### Niche flags — decided by Rob 2026-12-21

Each flag is independent (one OSM key each), not all-or-nothing.

**ACCEPTED:** `dogs`, `reservation`, `atm`.

**OUT:** `toilets`, `toilets:wheelchair`, `changing_table`, `heritage`, `heritage:operator`,
`heritage:ref`, `self_service`, `indoor_seating`, `organic`, `seasonal`, `access`, `opening_date`,
`start_date`, `beds`, `emergency`, `wheelchair:description`, `internet_access:fee`.

### Final field list (locked 2026-12-21)

Core ten: `phone`, `website`, `email`, `opening_hours`, `brand`, `brand_wikidata`, `operator`,
`wikidata`, `wikipedia`, `cuisine`.
Accepted extras: `wheelchair`, `takeaway`, `delivery`, `drive_through`, `outdoor_seating`,
`internet_access`, `air_conditioning`, `smoking`, `capacity`, `rooms`, `stars`, `image`,
`website_menu`, `ref`, `check_date`, `level`, `addr_unit`, `payment` (map), `diet` (map),
`brand_wikipedia`, `dogs`, `reservation`, `atm`.
Returned for all layers/places where the tag exists; absent when the source has no value (not null-filled).

The mechanism is the same for every one: add the key to `is_relevant_key` in `tags.rs`, field on
`Place`, field on `Core` in `doc.rs`, `put()` line in `geojson.rs`. Each extra costs a little space
in `docs.bin` per place that carries it; the `payment:*` and `diet:*` families need a small map rather
than a string field.

### Change scope (from reading the code)

- `crates/geors-ingest/src/tags.rs` — `is_relevant_key()` (line 109) is the single gate that decides
  which tags survive ingestion; add the keys there. `KEEP_KEYS` / `POI_KEYS` are the existing lists.
- `crates/geors-core/src/model.rs` — new fields on `Place` (129-line file).
- `crates/geors-core/src/doc.rs` — carry them in `Core` (the stored `docs.bin` record) (309 lines).
- `crates/geors-core/src/storage.rs` — bump `FORMAT_VERSION` (currently 8) so old partitions are
  refused rather than misread.
- `crates/geors/src/geojson.rs` — one `feature()` builder (line 59) feeds every endpoint; add the
  `put()` lines there.
- Search: index `brand` as an additional name field so a chain query matches branded places
  (`geors-index` / `geors-ingest` writer path).
- Tests: `cargo test --workspace` (35 test modules) plus new cases for tag retention, doc round-trip,
  and response properties; `cargo clippy --workspace --all-targets`.
- Cost: full re-import of the 5 sources after the change (~10 min, as planned anyway). Index size
  grows by the contact strings for POIs that have them — **estimate** a few percent of `docs.bin`.

## Gaps still open (not decided, not blocking the first deploy)

1. **Requirement 6/9 — nearest chain by name.** `/nearest` has no `q`. Adding it later is an engine
   change (`geors-index`) plus `Nearest` in `geors/src/request.rs` and `/nearest` params. Until then
   the workaround is `search?q=<brand>&lat&lon&radius` (approximate order) or `/nearest` + `osm_tag`.
2. **Requirement 12 — state/province filter.** Filtering by admin parent in the query engine. Not
   needed while clients filter by `bbox`/`radius`. Decide only if a consumer asks.

Everything else on the 23-point list is satisfied by deploying the project once the amended fields
above are in place.
