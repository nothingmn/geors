# 03 — Proposed deployment design (NOT agreed)

Nothing here is approved or executed. Rob locks this before any build, pull or start.
All numbers marked **estimate** are derived from upstream benchmarks, not measured on donatello.

## Data footprint (Geofabrik `-latest.osm.pbf`, measured 2026-12-21 by HEAD)

| Source | Region | PBF |
|---|---|---|
| `geofabrik:north-america/canada/british-columbia` | BC | 1.16 GB |
| `geofabrik:north-america/canada/alberta` | AB | 0.33 GB |
| `geofabrik:north-america/us/california` | CA | 1.25 GB |
| `geofabrik:north-america/us/washington` | WA | 0.34 GB |
| `geofabrik:north-america/us/oregon` | OR | 0.24 GB |
| **our five** | | **3.32 GB** |
| `geofabrik:north-america/canada` (whole) | Canada | 6.03 GB |
| `geofabrik:north-america/us` (whole) | USA | 11.49 GB |

### Five regions vs whole countries — cost comparison

Derived from upstream's measured ratio index ≈ 0.4–1.2 × PBF (Austria 1.03, Germany 1.22,
Europe 0.82, South Africa 0.37; central ~0.9 ×) and import heap ≈ 0.18–0.25 GB per PBF GB
(Germany 1.0 GB at 4.6 GB, Europe 5.9 GB at 33 GB). **All figures estimate; replace with the
first real import's numbers.**

| | our five (BC AB CA WA OR) | Canada + USA whole ← **chosen** |
|---|---|---|
| PBF downloaded | 3.3 GB | 17.5 GB |
| Index on disk | ~3–4 GB | ~16–18 GB |
| Base PBF kept in `.base/` | 3.3 GB | 17.5 GB |
| Steady disk total | ~7–8 GB | ~34–36 GB |
| Peak extra disk during an import | ~+4 GB | ~+18 GB |
| Peak import memory | ~1–1.5 GB | ~2–4 GB |
| Import time (24 threads) | ~6–12 min | ~20–25 min |
| Weekly update: diffs → full re-import | mins, small diffs | ~20–25 min, bigger diffs; 17.5 GB full-download fallback |

Serving memory barely moves with index size (upstream: Europe 232 MB idle; three continents 713 MB),
because the index lives in page cache. Either way it is small next to the host's 58 GB free.

**Functional note:** the API filters by `country=` only. With whole Canada and USA loaded,
`country=ca` searches all provinces and `country=us` all states — a text query with no location can
return a place far away (up to `importance` ranking). Callers who want a region restrict with
`lat/lon + radius`, `bbox`, or both.

### CPU impact on donatello (the question Rob asked 2026-12-21)

Measured baseline on the host (2026-12-21): 24 threads, load average 0.32, only `droppedneedle`
busy at ~86 % of one core; Plex, *arr stack idle. So ~23 threads are free.

- **Build the image** (one-time): `cargo build --release` on 24 threads, all cores busy for
  ~4–8 min. This is the only host-wide saturation during setup. Option in our fork: an `ARG CARGO_JOBS`
  in the Dockerfile so the build can be capped (`-j 8`–`12`).
- **First import** (one-time): ~20–25 min with `--threads` default (all cores). Capped with
  `--threads 12` it takes roughly twice as long at half the load. Scheduling it when Plex is quiet
  keeps NVENC transcode latency untouched.
- **Weekly update**: the same burst, ~20–25 min once a week. The host cron entry should
  pass `--threads 12` (global flag, not stored in the source) and run in the early morning
  (e.g. 03:00 on the 1st).
- **Serving**: idle almost nothing. A lone search uses one partition per core — with two partitions
  (`ca`, `us`) at most 2 cores per query. Not a factor.

Rule of thumb: CPU cost is three bounded bursts (build, first import, weekly update); between them
the process is a memory-mapped reader.

With diffs, base PBFs stay in `<data>/.base/` → 17.5 GB of base extracts on disk alongside the index.

## Scope — decided by Rob 2026-12-21: **whole Canada and whole USA**

Geofabrik per-province/per-state extracts exist for all of them, but Rob chose whole-country coverage
(Canada 6.03 GB + USA 11.49 GB = 17.52 GB downloaded) because memory is not a constraint on this host.

### Import plan (revised for whole-country scope)

```
geors import --importance <wikimedia-importance.csv.gz> geofabrik:north-america/canada
geors import --importance <wikimedia-importance.csv.gz> geofabrik:north-america/us
```

Expected partitions: `ca`, `us` — one each, no `@` parts.
Source names: `canada`, `us` (derived from file names `canada-latest.osm.pbf`, `us-latest.osm.pbf`).
Do not pass `--countries` (replaces the partition with just that extract; irrelevant with one source
per country, but keep the habit). `--importance` is applied per import and stored with the source.


`--importance` is **required** (decided 2026-12-21) with Nominatim's `wikimedia-importance.csv.gz`
(~320 MB, cached ~30 MB in `<data>/.importance/`) so well-known places outrank same-named ones. It
only affects import, needs a re-import to change, and is applied to both sources so country rankings
stay comparable. Download it with `curl -LO -A "geors" https://nominatim.org/data/wikimedia-importance.csv.gz`.

## A second data source: the Statistics Canada National Address Register (added 2026-12-22)

The OSM import answers with what a mapper recorded. In Canada that is often nothing at a house: at
the operator's own pin the live `/v1/reverse` answered `city: Burnaby, state: British Columbia` with
no street and no house number, because the nearest mapped OSM address point was 154 m away. The
register fills that hole with an authoritative civic address, and it is the **only** data source in
this stack that does not come from Geofabrik.

| | |
|---|---|
| What | **National Address Register**, Statistics Canada |
| Edition | **June 2026 (`2026-06`)** |
| Download | `https://www150.statcan.gc.ca/n1/pub/46-26-0002/2022001/202606.zip` — **1,665,944,959 bytes** |
| Shape | a ZIP of per-province CSV pairs (address + location) joined on a location key: civic number and suffix, official street name, type and direction, sub-address, and a georeferenced point (building point where the register has one, else the blockface's representative point) |
| Imported | **17,362,476 address rows → 17,297,393 placed points**, 50.5 s (36.6 s parse, 13.9 s write) |
| Built index | `~/geo/data/address_points/address_points.bin`, **1,257,007,936 bytes (1.17 GiB)**, `sha256 129ee754…c86061`, owner `65532` |
| Serving cost | read into memory at startup: RSS ≈ **1.21 GiB**. No query-time cost measured (median 5.06 ms after against 5.30 ms before, §17.18 of `05-api-reference.md`) |
| Licence | **Statistics Canada Open Licence** — attribution required, see below |

**Why it is its own file and not a geors partition.** geors' data directory belongs to the imports and
is replaced wholesale on a new generation; the register index is built once per edition and swapped on
its own. So it sits beside them — `~/geo/data/address_points/` (still under `/data`, so still on the
persistent bind mount and still covered by the read-only container mount) — and the sidecar re-stats it
on the same 5 s tick that watches `GENERATION`. A rebuilt index is picked up without a restart; a
deleted one unloads and `address_point` becomes `null`; a corrupt one keeps the previous index and
logs one warning.

**Import and rebuild, as run on donatello 2026-12-22** (from `~/geo/sidecar-work`, the fork's own
`nar-build` binary — no server change, no image rebuild):

```sh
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

Points per province, measured from that run: ON 6,218,990 · QC 4,566,946 · BC 2,365,935 · AB 1,891,707 ·
MB 564,520 · NS 537,025 · SK 418,632 · NB 399,244 · NL 213,232 · PE 86,373 · YT 18,522 · NT 11,982 ·
NU 4,285. The 65,083 rows dropped had no point at all; none was dropped for a missing location, a
malformed row or an out-of-range coordinate.

**Not wired into `update.sh`.** The weekly job updates the OSM imports and nothing else, so the register
is refreshed by hand — the command above, then the 5 s tick picks it up. Wiring it in is a separate
change: it needs a check for a newer edition, a download that survives an interruption (there is no
resume in geors' downloader and this file is 1.6 GB), and the same fold-in verification the OSM path
has. Until then a stale register answers with a stale `source` string, which is honest about its
edition.

**Licence — Statistics Canada Open Licence, attribution required.** Wherever an address from this
register is shown or passed on, carry:

> Adapted from Statistics Canada's National Address Register, 2026-06. This does not constitute an
> endorsement by Statistics Canada of this product.

The API's `address_point.source` (`"StatsCan NAR 2026-06"`) names the edition so a consumer can build
that line itself.

## Timezone — settled 2026-12-21

Host donatello is already `America/Vancouver` (`/etc/timezone` and `/etc/localtime` → Vancouver,
NTP active). Note: tzdata 2026f puts BC on permanent UTC-7 labelled MST; `date` showing `MST` is
correct, not a misconfiguration.

- **Scheduling is host-local**: the cron entry for the weekly update runs in host local
  time, so 03:00 means 03:00 Vancouver with no extra work.
- **geors logs are UTC**: `tracing_subscriber::fmt` default timer (no local-time formatter in the
  code). Setting `TZ=America/Vancouver` in compose is harmless and can be added for tidiness, but it
  does not change geors' log timestamps, and distroless may lack the zoneinfo database anyway.
- `/status` `created_unix` and metrics are epoch seconds — timezone-agnostic.

## Download and retry behaviour (read from `crates/geors-update/src/remote.rs`, `replicate.rs`, `lib.rs`)

Reliable on integrity, weak on retry:

- **Integrity:** every download streams to `<file>.part`, checks received bytes against
  `Content-Length`, and verifies the MD5 from Geofabrik's `.md5` sidecar; a mismatch or incomplete
  body deletes the `.part` and errors. The file only appears at its final name on success.
- **Retry:** exactly one automatic retry, and only for a checksum mismatch (file republished between
  check and download → re-check, download again). There is **no retry loop or backoff** for timeouts,
  resets or interrupted reads — those fail the command.
- **No resume:** no HTTP Range support. A 11.5 GB download that drops at 90 % starts over.
- **Update fallback:** inside `geors update`, if the diff path fails for a remote source, it logs
  `diff update failed; downloading in full` and does a full download in the same run (full downloads
  verify `.md5`, plain URLs use ETag/Last-Modified/size). Beyond 90 diffs behind (`MAX_DIFFS = 90`) it
  skips diffs and downloads in full directly. A **local** source that fails is recorded as failed,
  not retried via full.
- **Failure is safe for serving:** base replaced only after the diff merge completes to a temp file
  and renames; partition replacement is atomic; `GENERATION` bumps at the end. A failed run leaves the
  previous data serving and the error in `sources.json` (`geors sources` shows last error).
- **Client:** ureq, user agent `geors/<version>`, 30 s connect timeout, 60 s to response headers;
  body streaming has no overall cap.

Operational mitigations we control (no code change): the update wrapper script retries the
`docker compose run … update` a few times on non-zero exit; a weekly run **instead of a 30-day one** keeps each
diff batch at ~7 files rather than ~30, reducing the chance a mid-diff failure triggers an 11.5 GB
full re-download. **Settled 2026-12-21: weekly, Sunday 03:00 host local (America/Vancouver).**
The wrapper must also verify the fold-in after each run: wait for the server to pick up the new
`GENERATION`, confirm `/status` shows a newer `created_unix` / generation for both `ca` and `us`, and
run a smoke query; a failed verification is logged and reported, not silently ignored.

## Stack layout (proposed)

Location on donatello: `~/geo/deploy/` (outside the git repo so deployments don't dirty the fork).

> **Superseded 2026-12-21 (T5.4a):** the three files are now **tracked** in the repo at `deploy/` on
> `feat/sidecar`, and `~/geo/deploy` holds installed copies of those blobs. The repo is the source of
> truth; a change is a commit there and an install from it, and nobody edits `~/geo/deploy` by hand.
> The drift check that keeps that honest, and the install procedure, are in
> `04-operations-runbook.md`. The parenthetical above and "Open decisions" item 4 are the history of
> the decision, not its current form.

```
~/geo/deploy/docker-compose.yml
~/geo/deploy/geors.toml          # data_dir, bind, api limits, cors, [updates]
~/geo/data/                      # bind mount -> /data, chown 65532:65532
```

### Persistence rule — Rob, 2026-12-21

**Required to persist across container restarts/recreate:** the large data — index partitions,
`.base/` extracts, `sources.json`, `.importance/` cache, `GENERATION`. All of it lives in `/data`,
which is a **host bind mount** (`~/geo/data`), never a container layer or tmpfs.

**Ephemeral, persistence not required:** logs and scratch. geors logs to stderr (Docker json-log);
the updater's log at `~/geo/deploy/logs/update.log` is on the host but its retention is not a
requirement. Nothing else needs a volume.

- Image: build from `~/geo/geors` (`docker compose build geors`), not pulled (none published).
- Service `geors`: `restart: unless-stopped`, `ports: "0.0.0.0:2322:2322"` (port free on donatello),
  `volumes: ~/geo/data:/data`, `environment: GEORS_DATA=/data GEORS_BIND=0.0.0.0:2322 RUST_LOG=info`,
  `--memory` not capped (host is idle) but a 4 GB soft cap is harmless.
- Import/update are **one-shot runs of the same image**: `docker compose run --rm geors import …`
  and `docker compose run --rm geors update`.
- Config keys to set: `bind = "0.0.0.0:2322"`, `[api] cors = true`, limit values as defaults,
  `[updates] watch_interval = "30s"`.

### Two things to verify at build time (not yet tested)

1. **`/data` ownership.** Image runs as distroless uid 65532. A fresh named volume is created
   root-owned and the binary has no shell to chown it. Bind mount with host-side
   `sudo chown -R 65532:65532 ~/geo/data` is the planned fix; confirm the import writes.
2. **Healthcheck.** Distroless has no shell or curl and there is no `/health` route. Plan: probe
   `http://127.0.0.1:2322/status` from the host in the update/watch script, or add a `geors` subcommand
   later. Compose `healthcheck` can use `CMD ["/usr/local/bin/geors", "info"]`-style trick only if the
   binary stays on PATH — confirm at build.

## Weekly self-update (settled 2026-12-21)

Recommendation: **external**, not in-server.

- Host **cron** entry, weekly Sunday 03:00 — **installed on 10.0.0.242** (GR-94, verified 2026-12-21; there is no systemd timer, `list-timers` shows 0): `docker compose -f ~/geo/deploy/docker-compose.yml run --rm geors update --prune-originals >> ~/geo/deploy/logs/update.log 2>&1`
- Server's `watch_interval` (30 s) sees the new `GENERATION` and hot-swaps; in-flight requests finish.
- Why external over `[updates] enabled = true, interval = "720h"`: the rebuild runs as a separate
  short-lived container, its memory and failure are isolated from the serving process, and the log
  is a file the operator can read. In-server is a config-only fallback if a timer is unwanted.
- Weekly cadence is compatible with diffs: Geofabrik keeps 100 daily diffs and geors falls back to
  a full download beyond 90, so a month of diffs still applies incrementally (≈ 30 files per source).
- A run also refreshes the importance cache if `--importance` is configured.
- **`update.sh` is the tracked `deploy/update.sh` installed from the commit** (2026-12-21, T5.4a): a
  change to the weekly job is a commit in `deploy/` and an install from it, never an edit in
  `~/geo/deploy` — `04-operations-runbook.md` carries the install and the drift check.

## Exposure

- Host-facing on 0.0.0.0:2322 per the requirement. No auth (requirement 20) → anyone on the LAN can
  query and can reach `/metrics` and `/status`. Acceptable on the home LAN; if later exposed beyond
  it, front with Caddy (already present on donatello as an image) — decision for later.
- CORS is permissive (`cors = true`), which suits browser-based consumers.

## Build cost

- `docker compose build`: Rust release build, edition 2024, `rust:1-slim-bookworm` base, cargo cache
  mounts. **Estimate** 4–8 min first time on 24 threads; image ~70 MB.
- The fork currently equals upstream; any change for requirements 4/6/10 would be committed on a
  branch in `nothingmn/geors` and the image rebuilt from that branch.

## Custom locations (own data points) — SKIPPED by Rob 2026-12-21

Rob will solve custom points another way; none of the options below are in scope. Kept for the next
agent only as reference: geors has no runtime write API; the three routes would have been a second
instance, a synthetic country-code partition, or a fork change to allow a small custom part. Not
planned, not built.

<details><summary>Reference notes (out of scope)</summary>

geors has **no runtime write API** — the index is immutable; adding points means an import that
bumps `GENERATION` and hot-reloads, same as any source. Two ingest formats accept custom data:

- **Photon/Nominatim dump JSONL** (`{"type":"Place","content":[{...}]}` lines): `object_type`
  N/W/R, `object_id`, `centroid`, `name`, `country_code` (any two ASCII letters accepted),
  optional `address{street,city,...}`, `postcode`, `osm_key`/`osm_value`, `importance`, `bbox`,
  `geometry`. No phone/website/opening_hours fields in the dump schema today.
- **OSM `.osm.pbf`** (built with `osmium` from your data): arbitrary tags, so the fork's new fields
  apply unchanged.

**The partition-ownership catch:** a custom source tagged with a country already owned by the
big import (`ca`, `us`) is skipped as a "strip" when it has <1/10 of the existing places
(`import_file` guard in `geors-update/src/lib.rs`); passing `--countries ca` instead *replaces*
the whole country partition. So a small custom set cannot simply join `ca`/`us`.

| Option | How | Trade-off |
|---|---|---|
| **A. Second instance** | own data dir + second container/port for custom points only | clean isolation, no code change; custom points do not appear in main results — caller queries two endpoints |
| **B. Synthetic country code** | dump tagged e.g. `zz` → partition `zz`; searched whenever `country=` is omitted | no code change; excluded whenever a caller passes `country=ca`/`us`; `countrycode` shows `zz` |
| **C. Fork change: custom part** | bypass the strip guard for a named source; dump/PBF tagged `CA` with source `custom` → partition `ca@custom`, searched as part of Canada | blends into main results with `country=ca`; small fork edit (a `--as-part` / `--allow-small-part` flag); the dump reader would also need the new fields added if custom points need phone/hours/brand |

Tracked local sources are re-checked by file mtime on `geors update`, so a JSONL file you edit on
the host becomes a self-refreshing custom source.

</details>

## Open decisions for Rob

1. ~~Do we extend the fork for requirement 10~~ — **decided 2026-12-21: yes.** Contact details,
   opening hours and brand are required on every location. The fork changes before deployment; see
   `02-requirements-map.md` "Amendment 2026-12-21" for the field list and change scope. This replaces
   the earlier "deploy as-is first" recommendation.
3. **Wikipedia importance file**: **decided 2026-12-21 — include** (`--importance` on every import;
   file refreshed with the update run). ~320 MB download, ~30 MB cache in `<data>/.importance/`.
4. **Stack directory location**: **decided 2026-12-21 — `~/geo/deploy`**, outside the git repo.
   Rationale: host paths and host-specific config stay out of a public fork; the repo keeps source +
   playbooks only.
5. **Nearest-by-name and state filter**: leave for a second pass unless a consumer needs them now.
6. **Extra location fields**: **decided 2026-12-21** — final locked field list in
   `02-requirements-map.md` ("Final field list"). All decisions are now closed; only the
   nearest-by-name and state-filter items remain deferred to a later pass.

## Order of work (proposed, once Rob says go)

1. Branch in `~/geo/geors` (`nothingmn/geors`) for the field amendment; implement, test, commit, push.
2. Build the image from that branch; chown `~/geo/data`; start the stack.
3. Import the five sources; run the verification checklist in `04-operations-runbook.md`.
4. Measure real field coverage (how many POIs carry phone/website/hours/brand per region) and
   record the numbers here.
5. **Confirm** the weekly cron entry rather than installing one — it has been in place since 2026-12-21 (GR-94), and a second line makes one weekly run exit `ERROR: another update is already running` (`update.sh`'s `flock -n 9`).

