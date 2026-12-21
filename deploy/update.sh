#!/usr/bin/env bash
#
# geors weekly update and fold-in verification.
#
# Installed in robchartier's crontab: Sunday 03:00 host local time
# (America/Vancouver). Nothing here builds or starts the serving container:
# the update runs as a one-shot `docker compose run --rm`, exactly like a
# manual run, and the server picks the new partitions up via [updates]
# watch_interval in geors.toml.
#
# Exit 0 only when: the update command succeeded AND the running server is
# demonstrably serving the new data AND a smoke query returns results.
# Every failure is logged with a timestamp and exits non-zero.

set -euo pipefail

DEPLOY_DIR=/home/robchartier/geo/deploy
DATA_DIR=/home/robchartier/geo/data
GENERATION_FILE=$DATA_DIR/GENERATION
STATUS_URL=http://127.0.0.1:2322/status
SMOKE_URL='http://127.0.0.1:2323/v1/nearest?lat=49.2827&lon=-123.1207&of=starbucks&kind=brand&count=1'

MAX_ATTEMPTS=3
RETRY_SLEEP=120
POLL_INTERVAL=5
POLL_TIMEOUT=120

JQ=/usr/bin/jq
CURL=/usr/bin/curl
DOCKER=/usr/bin/docker

log() { printf '%s [update.sh] %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*"; }
die() { log "ERROR: $*"; exit 1; }

cd "$DEPLOY_DIR" || die "cannot cd to $DEPLOY_DIR"

# One run at a time: two concurrent updates would race inside geors' own data
# lock and waste a 17 GB download.
exec 9>"$DEPLOY_DIR/.update.lock"
flock -n 9 || die "another update is already running (lock held: $DEPLOY_DIR/.update.lock)"

# jq helper: first partition matching $1, its field $2 (empty when absent).
field_partition() {
  "$JQ" -r --arg p "$1" --arg f "$2" \
    '[.partitions[] | select(.partition == $p)][0][$f] // empty' <<<"$3"
}

log "=== geors update starting (attempt limit $MAX_ATTEMPTS, retry delay ${RETRY_SLEEP}s) ==="

# ---------------------------------------------------------------- pre-flight
# The fold-in check below proves the *serving* process noticed the new data.
# With no server there is nothing to prove and no reason to spend 20 minutes
# importing into a deployment that is not up, so this is a hard stop.
gen_file_before=""
if [ -f "$GENERATION_FILE" ]; then
  gen_file_before=$(tr -d '[:space:]' <"$GENERATION_FILE")
fi
log "pre-flight: on-disk GENERATION=${gen_file_before:-<none>}"

status_before=$("$CURL" -fsS --max-time 10 "$STATUS_URL") \
  || die "$STATUS_URL is unreachable; the geors server is not running, refusing to update"
gen_before=$("$JQ" -r '.generation // ""' <<<"$status_before")
loaded_before=$("$JQ" -r '.loaded_unix // 0' <<<"$status_before")
ca_before=$(field_partition ca created_unix "$status_before")
us_before=$(field_partition us created_unix "$status_before")
log "pre-flight: server generation=${gen_before:-<none>} loaded_unix=$loaded_before ca.created_unix=${ca_before:-<none>} us.created_unix=${us_before:-<none>}"

# ------------------------------------------------------------------- update
attempt=1
updated_ok=0
out=""
while [ "$attempt" -le "$MAX_ATTEMPTS" ]; do
  log "attempt $attempt/$MAX_ATTEMPTS: $DOCKER compose run --rm geors update --prune-originals --threads 12"
  rc=0
  out=$("$DOCKER" compose run --rm geors update --prune-originals --threads 12 2>&1) || rc=$?
  while IFS= read -r line; do
    log "  | $line"
  done <<<"$out"
  if [ "$rc" -eq 0 ]; then
    updated_ok=1
    log "attempt $attempt succeeded (exit 0)"
    break
  fi
  log "attempt $attempt failed (exit $rc)"
  if [ "$attempt" -lt "$MAX_ATTEMPTS" ]; then
    log "sleeping ${RETRY_SLEEP}s before the next attempt"
    sleep "$RETRY_SLEEP"
  fi
  attempt=$((attempt + 1))
done

if [ "$updated_ok" -ne 1 ]; then
  die "update command failed after $MAX_ATTEMPTS attempts; the server keeps serving the previous partitions (see 'docker compose logs geors' and 'geors sources')"
fi

gen_file_after=""
if [ -f "$GENERATION_FILE" ]; then
  gen_file_after=$(tr -d '[:space:]' <"$GENERATION_FILE")
fi
log "post-update: on-disk GENERATION=${gen_file_after:-<none>} (was ${gen_file_before:-<none>})"

# --------------------------------------------------------- fold-in check
# `geors update` exits 0 both when it applied new data and when every source
# was already current. Only the first case has something to prove: a quiet
# week must not be reported as a verification failure.
changes="$(grep -c 'updated (' <<<"$out" || true)"

if [ "$changes" -eq 0 ]; then
  log "no source changed upstream (all sources reported 'up to date'); nothing to fold in"
  if [ "$gen_file_after" != "$gen_file_before" ]; then
    log "WARNING: GENERATION changed although no source reported an update (${gen_file_before:-<none>} -> ${gen_file_after:-<none>})"
  fi
else
  log "$changes source(s) updated; verifying the server picked them up (polling every ${POLL_INTERVAL}s for up to ${POLL_TIMEOUT}s)"
  deadline=$((SECONDS + POLL_TIMEOUT))
  verified=0
  while [ "$SECONDS" -lt "$deadline" ]; do
    if body=$("$CURL" -fsS --max-time 10 "$STATUS_URL" 2>/dev/null); then
      g=$("$JQ" -r '.generation // ""' <<<"$body")
      lu=$("$JQ" -r '.loaded_unix // 0' <<<"$body")
      ca=$(field_partition ca created_unix "$body")
      us=$(field_partition us created_unix "$body")
      log "poll: generation=${g:-<none>} loaded_unix=$lu ca.created_unix=${ca:-<none>} us.created_unix=${us:-<none>}"
      if [ "$g" != "$gen_before" ] \
        && [ "$lu" != "$loaded_before" ] \
        && [ -n "$ca" ] && [ "$ca" != "$ca_before" ] \
        && [ -n "$us" ] && [ "$us" != "$us_before" ]; then
        verified=1
        break
      fi
    else
      log "poll: $STATUS_URL unreachable"
    fi
    sleep "$POLL_INTERVAL"
  done

  if [ "$verified" -ne 1 ]; then
    log "ERROR: the running server did not adopt the new generation within ${POLL_TIMEOUT}s"
    log "ERROR: expected generation != ${gen_before:-<none>}, loaded_unix != $loaded_before, ca.created_unix != ${ca_before:-<none>}, us.created_unix != ${us_before:-<none>}"
    log "ERROR: the new data is on disk (GENERATION=${gen_file_after:-<none>}) but is not being served; check 'docker compose logs geors' and [updates] watch_interval in geors.toml"
    exit 1
  fi
  log "verified: server reloaded (generation=${g:-<none>} loaded_unix=$lu ca.created_unix=$ca us.created_unix=$us)"
  if [ -n "$gen_file_after" ] && [ "$g" != "$gen_file_after" ]; then
    log "WARNING: server generation ($g) differs from on-disk GENERATION ($gen_file_after)"
  fi
fi

# ------------------------------------------------------------- smoke query
# The smoke is a live /v1 call against the composed service on :2323, because
# that is the port every client uses and :2322 answers 404 for every /v1 path.
# It must be a data query: /v1/categories is answered from the sidecar's own
# category file and would pass against an empty index.
COMPOSED_STATUS_URL=http://127.0.0.1:2323/status
log "smoke query: $SMOKE_URL"
smoke=$("$CURL" -fsS --max-time 30 "$SMOKE_URL") || smoke=""
hits=""
if [ -n "$smoke" ]; then
  hits=$("$JQ" -r '(.results // []) | length' <<<"$smoke" 2>/dev/null) || hits=""
fi
if [ -z "$hits" ] || [ "$hits" -lt 1 ]; then
  # The smoke now tests a second service, so a failure says which half failed:
  # if :2323/status does not answer 200 the container is down and the import is
  # probably fine; if it does answer, the index is what looks wrong.
  code=$("$CURL" -s --max-time 5 -o /dev/null -w '%{http_code}' "$COMPOSED_STATUS_URL") || code="000"
  if [ "$code" != "200" ]; then
    die "smoke failed: the composed service on :2323 did not answer (/status $code) — the import itself may have succeeded; check logs/update.log and :2323/status before re-running"
  fi
  die "smoke query returned 0 results for 'starbucks'; the index or the sidecar looks empty or broken"
fi
log "smoke query OK: $hits result(s)"

# The fold-in check above proves the *engine* reloaded; the composed service is
# what every client uses, so its generation has to agree before this run is
# clean. On a quiet week the fold-in block did not run, so the engine's
# pre-flight generation stands in for the verified one.
gen_engine=${g:-$gen_before}
g2=$("$CURL" -s --max-time 10 "$COMPOSED_STATUS_URL" | "$JQ" -r '.generation // ""') || g2=""
if [ -n "$gen_engine" ] && [ "$g2" != "$gen_engine" ]; then
  die "the composed service on :2323 is serving generation '${g2:-<none>}' while the engine serves '${gen_engine:-<none>}'; the sidecar has not adopted the new data — check 'docker compose logs sidecar' and :2323/status"
fi
log "composed service generation matches the engine: ${g2:-<none>}"

log "=== geors update finished cleanly ==="
