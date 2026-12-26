#!/usr/bin/env bash
# Scrape, check and build the site on your own Docker host when GitHub Actions is down.
# Started by hand over SSH, or by the maintainer's weekday check. See docs/operations.md.
#
#   NGJ_FALLBACK_HOST=<ssh host> scripts/host_fallback.sh start [--site-only] [--recover-outage]
#   NGJ_FALLBACK_HOST=<ssh host> scripts/host_fallback.sh status
#
# The site is built from origin/main, without secrets; this script itself comes from your checkout. The host keeps finished builds in
# ~/ngj-fallback/releases and points ~/ngj-fallback/current at the newest good one.
# A failed run leaves `current` alone. Nothing here deploys, pushes or changes DNS.
set -euo pipefail
umask 022

PYTHON_IMAGE='python:3.11-slim'
NODE_IMAGE='node:22-slim'
KEEP_RELEASES=2
KEEP_RUNS=10
NETWORK='ngj-fallback'
# Per container. A full scrape took 19 minutes on one CPU.
TIME_LIMIT='35m'
USAGE='usage: NGJ_FALLBACK_HOST=<ssh host> host_fallback.sh start [--site-only] [--recover-outage] | status'

log() { printf '%s host-fallback: %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }
die() { log "$1"; exit "${2:-1}"; }

# --- on the host ---------------------------------------------------------------------------------

# in_container <image> <shell command> [extra docker args...]
in_container() {
  local image="$1" command="$2"
  shift 2
  docker run --rm --init --name ngj-fallback --user "$(id -u):$(id -g)" \
    --network "$NETWORK" --oom-score-adj 500 \
    --memory "${NGJ_FALLBACK_MEMORY:-1500m}" --memory-swap 3g --cpus 1 --pids-limit 512 \
    --cap-drop ALL --security-opt no-new-privileges \
    -e HOME=/tmp -e PYTHONUNBUFFERED=1 "$@" -v "$SRC:/work" -w /work \
    "$image" timeout -k 30s "$TIME_LIMIT" bash -c "set -euo pipefail; $command"
}

# prune <dir> <keep> <name>: keep <name> and the newest others, <keep> in all.
# Run ids start with a UTC timestamp, but a slow clock can make the newest run sort last.
prune() {
  local name
  find "$1" -mindepth 1 -maxdepth 1 -type d -name '[0-9]*' ! -name "$3" -exec basename {} \; | sort -r | tail -n "+$2" |
    while IFS= read -r name; do rm -rf "${1:?}/$name"; done
}

# SUCCEEDED, not $?: an EXIT trap reached through a signal can see status 0.
finish() {
  rm -rf "$SRC"
  if [ "$SUCCEEDED" = 1 ]; then echo ok > "$RUN/status"; else echo failed > "$RUN/status"; fi
  log "run $RUN_ID finished: $(cat "$RUN/status")"
}

host_run() { # host_run <run-id> <full|site-only> <recover 0|1>
  RUN_ID="$1"
  local mode="$2" recover="$3" root="${NGJ_FALLBACK_ROOT:-$HOME/ngj-fallback}"
  RUN="$root/runs/$RUN_ID"
  SRC="$RUN/src"
  SUCCEEDED=0
  mkdir -p "$root/releases"
  exec 9> "$root/lock"
  if ! flock -n 9; then
    rm -rf "$SRC"
    echo refused > "$RUN/status"
    die "another fallback run is in progress"
  fi
  trap finish EXIT
  trap 'exit 143' TERM INT HUP
  echo running > "$RUN/status"

  # Its own network keeps the build away from containers on Docker's default bridge.
  docker network inspect "$NETWORK" > /dev/null 2>&1 || docker network create "$NETWORK" > /dev/null

  local python_steps='python -m venv /tmp/venv; /tmp/venv/bin/pip install -q --require-hashes -r requirements.txt;'
  if [ "$mode" = site-only ]; then
    log "downloading the published data"
    in_container "$NODE_IMAGE" 'cd site; node scripts/fetch-data.mjs'
  else
    log "scraping"
    python_steps="$python_steps /tmp/venv/bin/python scripts/update_jobs.py;"
  fi
  in_container "$PYTHON_IMAGE" "$python_steps /tmp/venv/bin/python scripts/check_integrity.py" \
    -e "NGJ_RECOVER_OUTAGE=$recover"

  log "building the site"
  in_container "$NODE_IMAGE" 'cd site; node scripts/fetch-reach.mjs; npm ci --no-audit --no-fund; npm run build'
  local file
  for file in index.html health.json; do
    [ -s "$SRC/site/dist/$file" ] || die "the build has no $file"
  done

  mv "$SRC/site/dist" "$root/releases/$RUN_ID"
  ln -sfn "releases/$RUN_ID" "$root/current.new"
  # Rename over the old link so a web server never sees it missing (GNU mv, then BSD mv).
  mv -Tf "$root/current.new" "$root/current" 2> /dev/null || mv -fh "$root/current.new" "$root/current"
  log "current is now releases/$RUN_ID"
  prune "$root/releases" "$KEEP_RELEASES" "$RUN_ID"
  prune "$root/runs" "$KEEP_RUNS" "$RUN_ID"
  SUCCEEDED=1
}

# --- on your machine -----------------------------------------------------------------------------

need_host() {
  HOST="${NGJ_FALLBACK_HOST:-}"
  [ -n "$HOST" ] || die "set NGJ_FALLBACK_HOST to the SSH host to use" 2
}

start() {
  local mode=full recover=0 repo run_id dir
  for arg in "$@"; do
    case "$arg" in
      --site-only) mode=site-only ;;
      --recover-outage) recover=1 ;;
      *) echo "$USAGE" >&2; exit 2 ;;
    esac
  done
  need_host
  repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  git -C "$repo" fetch -q origin main || log "could not reach GitHub; using the last fetched origin/main"
  run_id="$(date -u +%Y%m%dT%H%M%SZ)-$$"
  dir="ngj-fallback/runs/$run_id"
  log "sending origin/main ($(git -C "$repo" rev-parse --short origin/main)) to $HOST"
  git -C "$repo" archive origin/main | ssh "$HOST" "mkdir -p $dir/src && tar -x -C $dir/src"
  ssh "$HOST" "cat > $dir/host_fallback.sh" < "${BASH_SOURCE[0]}"
  # Detached, so a dropped connection does not stop the run.
  ssh "$HOST" "nohup setsid bash $dir/host_fallback.sh __host $run_id $mode $recover > $dir/log 2>&1 < /dev/null &"
  log "started run $run_id ($mode); follow it with: $0 status"
}

status() {
  need_host
  ssh "$HOST" 'cd ~/ngj-fallback 2>/dev/null || { echo "no fallback runs yet"; exit 0; }
    run=$(ls runs | sort | tail -1)
    # While the lock is held, show the run holding it rather than a newer refused one.
    if ! flock -n lock true; then run=$(grep -lx running runs/*/status | sort | tail -1 | cut -d/ -f2); fi
    echo "run: $run ($(cat "runs/$run/status" 2>/dev/null || echo starting))"
    echo "current: $(readlink current || echo none)"
    grep -v "Error parsing date" "runs/$run/log" | tail -15 | cut -c1-240'
}

command="${1:-}"
shift || true
case "$command" in
  start) start "$@" ;;
  status) status ;;
  __host) host_run "$@" ;;
  *) echo "$USAGE" >&2; exit 2 ;;
esac
