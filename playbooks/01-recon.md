# 01 — Recon: what geors is and how it works

Source read: repo at `~/geo/geors` on donatello, commit `d47fdc1` (upstream main, 2026-10-23),
plus `docs/`, `Dockerfile`, `geors.example.toml`, `crates/geors-core/src/model.rs`,
`crates/geors-api/src/lib.rs|params.rs`, `crates/geors-update/src/lib.rs`, `crates/geors/src/request.rs`.

## What it is

A geocoder over OpenStreetMap data, Rust, inspired by Photon. Not a database-backed geocoder:
each country is an **immutable, memory-mapped index** (tantivy text index + packed Hilbert R-tree +
binary docs), rebuilt from a PBF extract. Single binary, ~14 MB, distroless Docker image ~70 MB.
License MIT. No API keys, no external service, not a cloud product.

Layers: `house, poi, street, locality, district, city, county, state, country`.
Places carry: name (+ localised names, alt names), housenumber, street, postcode, city,
admin parents, country code, centre, extent, `osm_key`, `osm_value`, importance (0–1).

## API (axum, all responses GeoJSON FeatureCollection except `/status` and `/metrics`)

Routes: `GET /search` (alias `/api`), `/reverse`, `/nearest`, `/lookup`, `/contains`, `/status`, `/metrics`.
No `/health`, no `/version`; `/status` returns partitions + source state.

- `/search`: `q, lat, lon, radius (m), bbox (min_lon,min_lat,max_lon,max_lat), country, layers, osm_tag, limit (default 10, max 50), lang, autocomplete, geometry=point|full`.
  Text search with prefix, typo (edit distance 1/2), synonyms (`str`→`strasse`, per-language files embedded at build, languages af ca de en es fr it nl), house numbers.
  Ranking = text × (1+importance) × proximity. With lat/lon and **no** `q`, returns places in the
  spatial filter **nearest first**. With only bbox, most important first.
- `/reverse`: `lat, lon, radius (default 1000), limit (default 1), layers (default house,poi,street,locality), osm_tag, country, lang, geometry`. Distance to street *lines*, not centres.
- `/nearest`: `lat, lon, limit (default 5), radius, layers, osm_tag, country, lang, geometry`. Exact k-NN, distance-ordered. **No text query.**
- `/lookup`: `osm_ids=N…,W…,R…` (and `P<id>` for Nominatim dumps).
- `/contains`: areas containing a point, most specific first.
- `osm_tag` is Photon syntax: `amenity`, `amenity:cafe`, `:cafe`, leading `!` excludes; repeat or comma-separate.
- Properties returned: `name, housenumber, street, postcode, city, county, country, countrycode, type, osm_type, osm_id, osm_key, osm_value, extent, distance, score, importance`.
  **Nothing else:** no phone, website, opening_hours, brand.
- CORS on by default (`cors = true`); `default_limit` 10, `max_limit` 50, `max_radius_m` 500000.

## Update model

- `geors import <geofabrik:region | URL | path>` registers a **source** in `<data>/sources.json`
  and writes a partition per country. `--no-track` skips registration.
- `geors update` checks replication `state.txt`, downloads missing daily `.osc.gz` diffs, merges into
  the base PBF in `<data>/.base/`, then **re-imports the whole extract**. Diffs save bandwidth, not
  rebuild time (Germany ~5 min, Europe ~30 min). Full re-download fallback if no diffs, >90 diffs
  behind (Geofabrik keeps 100 days), or a diff step fails. Plain URLs: ETag/Last-Modified/size.
- Hot reload: rebuild bumps `<data>/GENERATION`; running servers poll every 30 s (`watch_interval`)
  and swap partitions; in-flight requests finish on old data.
- Two ways to schedule: in-server (`[updates] enabled = true, interval = "6h"` or `serve --update-interval`)
  or externally (cron/systemd timer running `geors update`; server picks it up).
- A lock file prevents concurrent import/update on one data dir. `geors sources` lists state and last error.
- `geors upgrade` backfills new per-place files (`importance.bin`, `centers.bin`) without re-import.
- `geors export CC` dumps JSON lines; `geors info` lists partitions; `geors synonyms` shows expansions.

## Partitioning rules (matter for our provinces/states)

Partitions are keyed by **country code**, not state/province. From `import_file` / `other_owner`:

- A country is kept if its complete boundary is inside the extract, or complete regions with an
  `ISO3166-2` code lie inside it and it has ≥0.1% of places, or it has ≥1% of places
  (`docs/configuration.md` "Partitions and border slivers"). A province extract therefore lands as
  its country partition containing only that province.
- First source to write a country owns `<cc>`. A second source for the same country is written as
  `<cc>@<source_name>` **unless** it has <1/10 of the existing places (then it is skipped as a
  "strip", with the `--countries` override). Search treats all parts as one country and dedupes
  overlap.
- Consequence: importing BC then Alberta gives `ca` + `ca@alberta`; importing CA, WA, OR gives
  `us` + `us@washington` + `us@oregon`. **Never pass `--countries`** in this setup — it *replaces*
  the `<cc>` partition with just that extract.
- No state/province filter exists in the API query params (`country=` only).

## Build and container facts

- `Dockerfile`: multi-stage, `rust:1-slim-bookworm` build with cargo cache mounts, runtime
  `gcr.io/distroless/cc-debian12:nonroot` (uid 65532, no shell, no curl). `ENV GEORS_DATA=/data
  GEORS_BIND=0.0.0.0:2322`, `VOLUME /data`, `EXPOSE 2322`, `ENTRYPOINT [geors]`, `CMD [serve]`.
- Edition 2024. Global flags: `--threads`, `--index-memory-mb`, `--node-lookup auto|memory|sorted`.
- Tests: `cargo test --workspace`, `cargo clippy --workspace --all-targets`. 35 test modules incl.
  `crates/geors/tests/{geocoder,import}.rs` and `crates/geors-index/tests/engine.rs`.
- Import memory is bounded: peak heap is reported per extract (Germany 1.0 GB, Europe 5.9 GB);
  serving is mostly OS page cache (713 MB RSS after load test on a 59 GB index).
- Import is deterministic (byte-identical partitions on repeat; float last digit may differ macOS vs Linux).

## Host facts (donatello, measured 2026-12-21)

24 threads (Ryzen Threadripper PRO 3945WX), 62 GB RAM (58 GB available; Plex holds 28 GB),
468 GB root with 191 GB free. Docker 29.7.2. `cargo`/`rustc` not installed on host → build via Docker.
Port 2322 not in use. Existing stack: `~/media-server/docker-compose.yml` (8 containers).
