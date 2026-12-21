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
      At 2026-12-21 13:2x MST the expected reading was **`ca` 40,548,834 · `fr` 4,307 · `us` 49,729,495**
      at generation **`1797874200.550951907`**, identical on `:2322` and `:2323`.
- [ ] `/status` shows all partitions and each source's state with no error.
- [ ] Forward, reverse, radius, category and nearest queries return results; spot-check one address
      in Vancouver BC, one in Calgary AB, one in Seattle WA, one in Portland OR, one in Los Angeles CA.
- [ ] Serving survives an update: run `geors update --force` and confirm `/status` generation changes
      with no request errors.

## The deployed state, 2026-12-21 13:2x MST

Everything below was read or run on donatello that afternoon. It is the state the rest of this
runbook assumes; re-read it before quoting any of it.

| What | Value |
|---|---|
| `feat/sidecar` on donatello (`git -C ~/geo/geors rev-parse HEAD`) | **`03a48f5`** — equal to `origin/feat/sidecar` |
| sidecar image | `sha256:36a0ef6d2e5eff1ba72a1e12c277d1d830653a2403ae5c5fbac73046b331b686` (`geors-sidecar:local`, short id `36a0ef6d2e5e`) |
| rollback tag kept | `geors-sidecar:rollback-20261221-1314` = `f9a68c0e7291` |
| engine image | `geors:local` = `be19cfea4f5b` |
| generation | **`1797874200.550951907`**, equal on `:2322` and `:2323` |
| partitions | `ca` 40,548,834 · `fr` 4,307 · `us` 49,729,495 |
| engine process | `StartedAt 2026-12-21T17:34:18Z` — the engine was **not** restarted by this deploy |
| sidecar process | `StartedAt 2026-12-21T20:17:53Z`, `RestartCount 0` |

**One real `update.sh` run**, 13:19:33–13:19:34 MST, exit 0 — the first time the weekly job ran end
to end. It was a quiet week, and the log says so:

```
[update.sh] pre-flight: on-disk GENERATION=1797874200.550951907
[update.sh] pre-flight: server generation=1797874200.550951907 loaded_unix=1797874458 …
[update.sh] attempt 1/3: /usr/bin/docker compose run --rm geors update --prune-originals --threads 12
[update.sh]   | canada: up to date
[update.sh]   | us: up to date
[update.sh] attempt 1 succeeded (exit 0)
[update.sh] post-update: on-disk GENERATION=1797874200.550951907 (was 1797874200.550951907)
[update.sh] no source changed upstream (all sources reported 'up to date'); nothing to fold in
[update.sh] smoke query OK: 1 result(s)
[update.sh] composed service generation matches the engine: 1797874200.550951907
[update.sh] === geors update finished cleanly ===
```

**What that run proves, and what it does not.** It proves the script, its retry wrapper, its smoke
call on `:2323` and its generation compare all work against this tree. It does **not** prove the
fold-in path: no source had changed, so no diff was applied and no partition was rewritten — the retry
loop and the fold-in poll have still never run against a real change.

## The live deploy files are the repository's files, and nobody edits them by hand

The three files that run the deployment — `docker-compose.yml`, `geors.toml`, `update.sh` — are
tracked in the repo at `deploy/`, on `feat/sidecar`. `~/geo/deploy` on donatello holds **installed
copies** of those blobs. It is not a second source of truth.

**The rule: every change to a deploy file is a commit in `deploy/` on `feat/sidecar`, and an install
from that commit whose installed copy is proved identical to the blob. Nobody edits `~/geo/deploy` by
hand.** A hand-edit is invisible — no commit shows it, and the next deploy silently overwrites it —
which is why the drift check below exists. (The `:ro` line is the recent example: made in the tracked
copy, committed, installed from it.)

Install on the host, after merging `origin/feat/sidecar`. Write to `.new`, compare against the blob,
then `mv` — an `mv` within the filesystem is atomic, and a half-written `update.sh` is a syntax error
at 03:00 on a Sunday:

```sh
cd ~/geo/geors/deploy
install -m 0644 docker-compose.yml ~/geo/deploy/docker-compose.yml.new
install -m 0644 geors.toml         ~/geo/deploy/geors.toml.new
install -m 0755 update.sh          ~/geo/deploy/update.sh.new

for f in docker-compose.yml geors.toml update.sh; do
  a=$(git -C ~/geo/geors cat-file -p "HEAD:deploy/$f" | sha256sum | awk '{print $1}')
  b=$(sha256sum ~/geo/deploy/$f.new | awk '{print $1}')
  [ "$a" = "$b" ] && echo "identical to the commit: $f" || echo "MISMATCH: $f"
done

mv ~/geo/deploy/docker-compose.yml.new ~/geo/deploy/docker-compose.yml
mv ~/geo/deploy/geors.toml.new         ~/geo/deploy/geors.toml
mv ~/geo/deploy/update.sh.new          ~/geo/deploy/update.sh
```

**The drift check — run it at each deploy, and on any day something looks off.** It compares the live
files against the commit the **host reports as HEAD**, not against a branch tip: a workstation
checkout that has moved ahead of the deploy would otherwise report drift on files nothing touched, and
the one signal that catches a hand-edit would turn into noise.

```sh
# from the workstation, any day — is the host serving the commit it says it is, byte for byte?
served=$(ssh robchartier@10.0.0.242 'git -C ~/geo/geors rev-parse HEAD')
tip=$(git -C /home/robchartier/geo/sidecar-work rev-parse feat/sidecar)
[ "$served" = "$tip" ] || echo "NOTE: host HEAD ${served:0:7} != feat/sidecar ${tip:0:7} — a deploy is owed"

for f in docker-compose.yml geors.toml update.sh; do
  if ! git -C /home/robchartier/geo/sidecar-work cat-file -e "${served}:deploy/$f" 2>/dev/null; then
    echo "CANNOT TELL: ${served:0:7} is not in the workstation clone — fetch first"; continue
  fi
  cmp <(ssh robchartier@10.0.0.242 cat "~/geo/deploy/$f") \
      <(git -C /home/robchartier/geo/sidecar-work show "${served}:deploy/$f") \
    && echo "in sync: $f"
done
```

It gives three different answers, and they are three different facts:

- **`in sync: <file>`** — the installed copy is the blob at the commit the host is serving.
- **`NOTE: host HEAD … != feat/sidecar …`** — the host is behind, or on another commit. The per-file
  comparison still runs, against what the host actually has, which is the right comparison; a deploy
  is owed.
- **`CANNOT TELL: …`** — the workstation has not fetched the commit the host reports. Fetch and run it
  again. This branch exists so the check never prints a `cmp` error that reads like drift: a check
  that fails lying is worse than no check at all.

Run from the workstation 2026-12-21 13:2x MST, with `served=03a48f5e80b1…` equal to the branch tip:

```
in sync: docker-compose.yml
in sync: geors.toml
in sync: update.sh
```

**Expect the `NOTE` line on a documentation-only commit — it is not drift.** Measured straight after
this runbook was committed (`bf12999`, playbooks only): `served=03a48f5e80b1…` against
`tip=bf12999f2b62…` printed the `NOTE`, and the three files still answered `in sync`. The `NOTE` says
the two HEADs differ; the three `in sync` lines are what say whether a deploy file is missing.

## When the weekly smoke fails — the one line to remember

**A smoke failure after a successful import means the composed service, not the data. Read
`:2323/status`; if it answers `ok` with the same `generation`, the import is current and the failing
half is the container.**

It is worth a heading because the smoke now calls a **live `/v1` route** on `:2323`
(`/v1/nearest?…&of=starbucks&kind=brand&count=1`), so one exit code covers two services. The script
reads `:2323/status` before it gives up and its `die` message names the failing half, but a line in
the log can still read like a data problem. Cheapest check first:

1. `curl -s http://127.0.0.1:2323/status` answers `ok` with the same `generation` as `:2322` → the
   data is fine; the smoke's zero results is a sidecar problem. Read `docker ps` and
   `docker logs geors-sidecar-1`.
2. `:2323/status` answers `no_data`, 503, or refuses a connection → the import may be perfectly good
   and the sidecar is not serving. `docker compose up -d --no-deps sidecar`, then re-check.
3. `:2322/status` is also wrong → now it is the data, and the import is what to read.

The exit code is non-zero in every case: a run that could not be smoked did not pass.

## Measured numbers: cold `/contains`, and how far each route sits from the timeout

Read on donatello 2026-12-21 13:20:22 MST, after `docker restart geors-geors-1`; the engine answered
`ok` again 12.1 s later:

| Cold `/contains` (`:2322`) | cold | warm |
|---|---|---|
| `ca` | **90.090 ms** | 0.422 ms |
| `us` | **374.040 ms** | 0.392 ms |
| warm baseline, no restart | — | 0.383 ms (`ca`) / 0.290 ms (`us`) |

**Caveat that decides how to read it: container-cold, not disk-cold.** The restart drops the process;
the partition files stay in the host's page cache. A just-booted host, or an evicted cache, is slower
than this. Nothing here measures disk-cold.

**The sidecar sets no per-route timeout** — `grep -ri timeout sidecar/` and `grep -ri deadline
sidecar/` both return nothing, and the engine is linked in-process, so there is no upstream hop to
bound. The caller's timeout is therefore its own, and GR-75's **4000 ms single-GET floor** is the
yardstick. Medians of ten calls per route, 2026-12-21:

| `/v1` route | median | × the floor |
|---|---|---|
| categories | 0.42 ms | 9,456× |
| place | 0.49 ms | 8,147× |
| regions | 0.64 ms | 6,255× |
| reverse | 0.72 ms | 5,575× |
| corridor | 1.97 ms | 2,028× |
| nearest (brand) | 3.05 ms | 1,310× |
| nearby | 3.06 ms | 1,307× |
| search/within | 6.05 ms | 661× |
| batch (4 items) | 16.53 ms | 242× |
| geocode `Main St Vancouver` | 16.87 ms | 237× |
| geocode `12 Main St Vancouver` | **414.0 ms** | **9.7×** |

The tightest route is a house number and the cost is the engine's, not the wrapper's: raw
`:2322/search` takes ~0.44 s for the same string. **No route is below 8× the floor**, so the 4 s
single-GET budget holds on everything measured here. The full table with the caveats is in
`05-api-reference.md` §11.10.1.

## Rollback, and the rehearsal that says what it proves

Two levels, both fast, neither needing a rebuild.

**(a) Put the previous compose file back** — the byte copy from the commit before the live one:

```sh
cd ~/geo/geors
git show "$(git rev-parse HEAD)~1:deploy/docker-compose.yml" > ~/geo/deploy/docker-compose.yml
cd ~/geo/deploy && docker compose up -d --no-deps sidecar
```

**(b) Swap the image back** to the tag the deploy kept:

```sh
docker tag geors-sidecar:rollback-20261221-1314 geors-sidecar:local
docker compose up -d --no-deps sidecar
curl -s http://127.0.0.1:2323/status        # ok, and the same generation
```

**Rehearsed 2026-12-21 13:21:30 MST, on the serving image, with nothing at stake:**

| Step | Observed |
|---|---|
| `docker tag geors-sidecar:local geors-sidecar:rollback-rehearsal`, then the reverse | both names on image `36a0ef6d2e5e` |
| `docker compose up -d --no-deps sidecar` | `Container geors-sidecar-1 Running`, wall **0.073 s** |
| `/status` on `:2322` and `:2323`, before and after | `ok` on both; generation `1797874200.550951907` on both, unchanged |
| `RestartCount` | **0** |

**What the rehearsal proved, and what it did not — measured, not assumed:** because both tags resolved
to the **same image ID**, compose found nothing to do and did not recreate the container. So it proves
the tag round-trip is harmless and the service keeps serving; it does **not** prove a rollback
recreates anything. Recreation needs a **different** image ID, and the kept tag
`geors-sidecar:rollback-20261221-1314` is `f9a68c0e7291` — that is the swap that would exercise it.
Two smaller traps worth carrying: `RestartCount` counts only restart-policy restarts (it reads 0 after
a manual `docker restart` too, so quote `State.StartedAt`), and a rollback of the compose file is a
byte copy from git, never a hand-edit.

## Proving `/data` is read-only — and the proof that does not work

The sidecar's `/data` has been mounted `:ro` since commit `4112988`, installed 13:17 MST 2026-12-21.

**Do not reach for `docker compose exec sidecar sh -c '…'`.** The image is distroless and carries no
shell, so it fails before running anything:

```
OCI runtime exec failed: exec failed: unable to start container process: exec: "sh": executable file not found in $PATH
```

Quoting that as evidence measures the image, not the mount. The proof that works runs a shell from
another image against **this container's** mounts:

```sh
docker run --rm --volumes-from geors-sidecar-1 --entrypoint sh rust:1-slim-bookworm -c \
  'grep " /data " /proc/mounts; test -w /data && echo WRITABLE || echo READ-ONLY'
```

Observed 2026-12-21:

```
/dev/nvme0n1p2 /data ext4 ro,relatime 0 0
READ-ONLY
```

`docker inspect geors-sidecar-1 --format '{{range .Mounts}}{{.Destination}} RW={{.RW}} {{end}}'`
agrees: `/data RW=false`. Either answer is enough on its own; both together are what "the container
cannot write to the data" means.

## Troubleshooting

- Import fails with permission denied on `/data` → check ownership of the host directory is 65532:65532.
- `another geors import/update is running on ...` → the data-dir lock; wait for the other run.
- Update falls back to full download → source >90 diffs behind or a diff step failed; check `geors sources`.
