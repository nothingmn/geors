# geors-sidecar

The geors engine plus a composed API for consumers, in one process.

The engine (`geors`, linked as a library) answers text search, reverse
geocoding, exact nearest neighbours, lookup by OSM id and area containment.
This service puts two surfaces on it:

- **the raw geors routes**, at geors' own paths and with geors' own GeoJSON —
  `/search`, `/api`, `/reverse`, `/nearest`, `/lookup`, `/contains`, `/status`,
  `/metrics` — so an existing client needs no change but the port;
- **the composed `/v1` routes**, plain JSON, which add what the engine does not
  do: plain-language categories ("drug store" → `amenity:pharmacy`), open-now
  from `opening_hours` in the place's own timezone, radius/geofence search,
  state restriction, paging past the engine's limit, detail by id, batch and
  corridor.

The contract, every parameter and every response field are in
`playbooks/05-api-reference.md` §17 (raw routes: §1–§15).

## Layout

```
sidecar/
  Cargo.toml                  the sidecar's own workspace
  Cargo.lock
  Dockerfile                  multi-stage, built from the repository root
  crates/geors-sidecar/
    categories.toml           the embedded category map (edit + rebuild)
    src/                      lib.rs, main.rs, raw.rs, hours.rs, regions.rs, v1/
    tests/api.rs              the whole HTTP surface against a real fixture index
```

The engine crates are path dependencies (`../../../crates/geors`), not copies:
one index, one process, no HTTP hop.

## Build and test

```sh
cd sidecar
cargo test               # 65 unit tests + 20 handler-level tests
cargo clippy --all-targets
cargo build --release
```

The handler tests build a real partition with
`geors_index::write_partition_from_places`, so they exercise the engine rather
than a mock; they need no imported data.

## Container

```sh
# From the repository root, so `crates/` is in the context:
docker build -f sidecar/Dockerfile -t geors-sidecar:local .

docker run --rm -p 2323:2323 \
  -v /path/to/geors-data:/data:ro \
  geors-sidecar:local
```

The data directory is opened **read-only**. The service never writes to it; it
polls `/data/GENERATION` and swaps in a new import on its own when `geors
import` (or an update) bumps it.

Until a partition is loaded — the directory is empty, or the import is still
running — `/v1` routes answer **503** with `{"error":{"code":"busy",...}}` and
`/status` answers `"status": "no_data"`. The container starts anyway and keeps
retrying, so it does not crash-loop behind a running import.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `GEORS_DATA` | `/data` | The geors data directory (read-only). |
| `GEORS_BIND` | `0.0.0.0:2323` | Listen address. |
| `GEORS_WATCH_SECS` | `5` | How often `GENERATION` is checked. |
| `GEORS_LOG` | `info` | `tracing` filter (`geors=debug,info`). `RUST_LOG` is the fallback. |
| `GEORS_CATEGORIES_FILE` | — | A category map to load instead of the embedded one. |
| `GEORS_PAGE_WINDOW` | `500` | Candidates one page is drawn from (see the paging note below). |
| `GEORS_REVERSE_LIMIT` | `10` | Places `/v1/reverse` returns beside the address. |
| `GEORS_BATCH_MAX` | `50` | Requests per `/v1/batch` (the contract's cap). |
| `GEORS_BATCH_CONCURRENCY` | `8` | Engine calls in flight at once, across batch and corridor. |
| `GEORS_CORRIDOR_MAX_SAMPLES` | `120` | Points a corridor is sampled at. |
| `GEORS_CORRIDOR_CONCURRENCY` | `4` | Corridor samples queried at once. |

## Two things worth knowing before you use it

**Paging is a window, not an offset.** geors has no `offset`, so `page` carries
the distance and OSM id of the last item the previous page returned. Each
request draws at most `GEORS_PAGE_WINDOW` candidates from the engine and returns
the part of them that comes after the cursor. A result set larger than the
window pages up to the window and then stops (`next_cursor: null`). Raise
`GEORS_PAGE_WINDOW` if you page deeper than that.

**`open_now` is tri-state.** `true` and `false` are assertions from the parsed
`opening_hours` at the place's local time; `null` means the hours are missing,
written in a form the parser does not cover (`sunrise-sunset`, `09:00+`, month
selectors), or the country/state is not in the timezone table. `null` is never
treated as open — and never as closed.

## Operations

- `GET /status` — partitions, generation, load time, import sources. Always
  answers; `"status": "no_data"` before the first partition is loaded.
- `GET /metrics` — Prometheus text, the same metric names geors exposes plus
  `v1_*` endpoint labels.
- `SIGTERM`/`SIGINT` — graceful shutdown.
