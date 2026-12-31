#!/usr/bin/env bash
# Explicit local login only. Never sourced by server startup or a release build.
set -euo pipefail
umask 077
if [[ $# != 1 || ! $1 =~ ^--(check|cdp|status|stop|restart)$ ]]; then
  echo "Usage: scripts/local-uat.sh --check | --cdp | --status | --stop | --restart" >&2
  exit 2
fi
cd "$(dirname "$0")/.."
case "${BOTSERVER_ENV:-development}" in
  development|local|test) ;;
  *) echo "Local development and test stacks only" >&2; exit 2 ;;
esac
case "$1" in
  --status|--stop) exec python3 -B scripts/uat_sessions.py "$1" ;;
  --restart)
    python3 -B scripts/uat_sessions.py --stop
    exec ./scripts/local-uat.sh --cdp
    ;;
  --cdp)
    exec 9<scripts/local-uat.sh
    flock -n 9 || { echo "UAT is active. Use --status or --restart." >&2; exit 1; }
    ;;
esac
prefix="${GB_LOCAL_PREFIX:-$PWD/.local}"
export BOTSERVER_STACK_PATH="${BOTSERVER_STACK_PATH:-$prefix/web-stack}"
export CARGO_HOME="${CARGO_HOME:-$prefix/cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$prefix/rustup}"
export PATH="$CARGO_HOME/bin:$prefix/bin:$PATH"
export LIBRARY_PATH="$prefix/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
export LD_LIBRARY_PATH="$prefix/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
driver="${GB_UAT_BROWSER:-chromium}"
case "$driver" in
  chromium|obscura) ;;
  *) echo "GB_UAT_BROWSER must be chromium or obscura" >&2; exit 2 ;;
esac
browser="$(command -v "$driver" || true)"
[[ -n "$browser" ]] || { echo "$driver is required" >&2; exit 2; }
python3 -c 'from websockets.sync.client import connect' || {
  echo 'Install the Python websockets package (>=15) for local CDP.' >&2
  exit 2
}
curl -q --noproxy '*' --max-time 5 -fsS http://localhost:3000/health >/dev/null
curl -q --noproxy '*' --max-time 5 -fsS http://localhost:8300/debug/ready >/dev/null
cargo run --quiet --locked --manifest-path scripts/botcheck/Cargo.toml \
  --bin uat-drive-directory -- --verify-logins

run="$(mktemp -d "$HOME/.cache/vibe/tmp/gb-browsers.XXXXXXXX")"
pids=()
cleanup() {
  # Only the disposable profiles and subprocesses created by this invocation.
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${pids[@]}"; do wait "$pid" 2>/dev/null || true; done
  python3 -c 'import shutil, sys; shutil.rmtree(sys.argv[1], ignore_errors=True)' "$run"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
for name in alice bob; do
  profile="$run/$name"
  mkdir "$profile"
  if [[ $driver == chromium ]]; then
    # Opt in to synthetic capture for the isolated Meet UAT profiles.
    # Media permissions still require an origin-specific grant.
    media_args=()
    if [[ ${GB_UAT_SYNTHETIC_MEDIA:-0} == 1 ]]; then
      media_args+=(--use-fake-device-for-media-stream)
    fi
    "$browser" "${media_args[@]}" --headless=new --no-sandbox --single-process --no-zygote --in-process-gpu \
      --disable-gpu-compositing --renderer-process-limit=1 --disable-site-isolation-trials \
      --disable-extensions --disable-sync --disable-background-networking \
      --disable-component-update --disable-default-apps --disable-translate \
      --disk-cache-size=52428800 --media-cache-size=52428800 \
      --js-flags=--max-old-space-size=256 --disable-dev-shm-usage --mute-audio \
      --user-data-dir="$profile" --remote-debugging-address=127.0.0.1 --remote-debugging-port=0 \
      about:blank 9<&- >"$run/$name.log" 2>&1 &
    pids+=("$!")
  else
    "$browser" serve --host 127.0.0.1 --port 0 --allow-private-network \
      --storage-dir="$profile" --ready-file="$profile/ready.json" \
      9<&- >"$run/$name.log" 2>&1 &
    pids+=("$!")
    for attempt in $(seq 1 30); do
      [[ -s "$profile/ready.json" ]] && break
      sleep 0.2
    done
    python3 - "$profile/ready.json" "$profile/DevToolsActivePort" <<'PY'
import json
import sys
from pathlib import Path

ready = json.loads(Path(sys.argv[1]).read_text())
Path(sys.argv[2]).write_text(f"{ready['port']}\n")
PY
  fi
  python3 scripts/uat_browser_step.py "$profile" open
  python3 scripts/uat_browser_step.py "$profile" login
done
python3 -B scripts/uat_workspace.py "$run"
for name in alice bob; do
  profile="$run/$name"
  if [[ -f "$run/renew" ]]; then python3 scripts/uat_browser_step.py "$profile" login; fi
  for action in desktop verify reload verify; do
    python3 scripts/uat_browser_step.py "$profile" "$action"
  done
done
if cmp -s "$run/alice/identity" "$run/bob/identity"; then
  echo "The two sessions resolved to the same General Bots user" >&2
  exit 1
fi
echo "PASS: two independent General Bots desktop sessions survived reload"
if [[ $1 == --cdp ]]; then
  for name in alice bob; do
    echo "$name CDP http://localhost:$(head -n 1 "$run/$name/DevToolsActivePort")"
  done
  echo "Keep this command running during UAT. Ctrl+C ends these disposable sessions."
  wait -n "${pids[@]}"
fi
