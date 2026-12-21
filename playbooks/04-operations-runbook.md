# 04 — Operations runbook (from the 2026-12-21 run on donatello)

This is no longer a plan to be executed: the steps below were run on donatello on **2026-12-21** — the
image build, the cargo test suite inside Docker (`rust:1.95-bookworm`, 85 passing), and the deployment
checks (`docker compose ps` showing both containers up, `/status` answering `ok` on `:2322` and `:2323`
with the same `generation`, `/v1/categories` answering 114 terms, and a grep of both containers' logs
for coordinate pairs returning 0 hits). Replace each "TODO" with the command that was actually run and
the output that was actually seen; do not write a step here before running it.

## Commands reference (run on donatello 2026-12-21)

```sh
# Build the image (from the repo checkout)
cd ~/geo/geors && docker build -t geors:local .

# Import a region (writes partition, registers source, keeps base PBF)
docker run --rm -v ~/geo/data:/data geors:local import geofabrik:north-america/canada/british-columbia

# Update everything tracked, then drop replaced originals
docker run --rm -v ~/geo/data:/data geors:local update --prune-originals

# What is in the data dir / what sources are tracked
docker run --rm -v ~/geo/data:/data geors:local info
docker run --rm -v ~/geo/data:/data geors:local sources

# Serve (compose does this)
docker run -d --name geors -p 2322:2322 -v ~/geo/data:/data geors:local serve

# Smoke checks
curl -s 'http://10.0.0.242:2322/status'
curl -s 'http://10.0.0.242:2322/search?q=vancouver&limit=3'
curl -s 'http://10.0.0.242:2322/reverse?lat=49.2827&lon=-123.1207'
curl -s 'http://10.0.0.242:2322/nearest?lat=49.2827&lon=-123.1207&layers=poi&osm_tag=amenity:cafe&limit=5'
```

## Verification checklist after import

- [ ] `/status` lists the partitions this deployment loads: **`ca`** (whole Canada), **`us`** (whole USA)
      and an incidental **`fr`** — a France extract that came along with the sources.
      Read `/status` for the real list; do not expect `ca@alberta`, `us@washington` or `us@oregon`: those
      part extracts were abandoned on 2026-12-21 in favour of whole countries, and `fr` is genuinely in the
      index rather than a mistake to clean up. `/status` is the answer to "what is loaded", on `:2322` and
      on `:2323` (they must agree, including the `generation`).
- [ ] Each partition's `places` count is plausible for a whole country; `ca` holds all of Canada, not BC.
- [ ] `/status` shows all partitions and each source's state with no error.
- [ ] Forward, reverse, radius, category and nearest queries return results; spot-check one address
      in Vancouver BC, one in Calgary AB, one in Seattle WA, one in Portland OR, one in Los Angeles CA.
- [ ] Serving survives an update: run `geors update --force` and confirm `/status` generation changes
      with no request errors.

## Troubleshooting

- Import fails with permission denied on `/data` → check ownership of the host directory is 65532:65532.
- `another geors import/update is running on ...` → the data-dir lock; wait for the other run.
- Update falls back to full download → source >90 diffs behind or a diff step failed; check `geors sources`.
