#!/bin/bash
set -e

if [ "${1:-}" = "--user" ]; then
  cd "$(dirname "$0")"
  umask 077
  prefix="$(realpath -m "${GB_LOCAL_PREFIX:-$PWD/.local}")"
  export GB_LOCAL_PREFIX="$prefix"
  export CARGO_HOME="${CARGO_HOME:-$prefix/cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$prefix/rustup}"
  export PATH="$CARGO_HOME/bin:$PATH"
  ./DEV-DEPENDENCIES.sh --user
  export LIBRARY_PATH="$prefix/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
  export LD_LIBRARY_PATH="$prefix/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  if [ "$(uname -m)" = x86_64 ] && [ "$(uname -s)" = Linux ]; then
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$(command -v gcc || command -v cc)"
    export RUSTFLAGS="${RUSTFLAGS-}"
  fi
  features=()
  if [ -n "${GB_BOTSERVER_FEATURES:-}" ]; then
    features=(--features "$GB_BOTSERVER_FEATURES")
  fi
  cargo build --locked -p botserver -p botui "${features[@]}"
  export PORT="${PORT:-3080}"
  export GB_ROOTLESS_WEB=1
  export BOTSERVER_ENV="${BOTSERVER_ENV:-development}"
  export BOTSERVER_URL="${BOTSERVER_URL:-http://127.0.0.1:$PORT}"
  export BOTSERVER_STACK_PATH="${BOTSERVER_STACK_PATH:-$prefix/web-stack}"
  export BOTSERVER_INSTALLERS_PATH="${BOTSERVER_INSTALLERS_PATH:-$prefix/installers}"
  mkdir -p "$BOTSERVER_STACK_PATH" "$BOTSERVER_INSTALLERS_PATH"
  export TMPDIR="$prefix/tmp"
  export GB_SECRET_DIR="${GB_SECRET_DIR:-$BOTSERVER_STACK_PATH/conf/vault/credentials}"
  install -d -m 700 "$TMPDIR" "$GB_SECRET_DIR"
  if [ ! -e "$BOTSERVER_STACK_PATH/.product" ]; then
    (
      set -o noclobber
      {
        awk '!/^services_off=/' botserver/.product
        printf '\nservices_off=directory\n'
      } > "$BOTSERVER_STACK_PATH/.product"
    )
  fi
  build_dir="$(realpath "${CARGO_TARGET_DIR:-target}/debug")"
  (cd "$BOTSERVER_STACK_PATH" && exec "$build_dir/botserver" --noconsole) > "$prefix/botserver.log" 2>&1 &
  server_pid=$!
  "$build_dir/botui" > "$prefix/botui.log" 2>&1 &
  ui_pid=$!
  trap 'kill "$server_pid" "$ui_pid" 2>/dev/null || true' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
  echo "Starting botserver ($server_pid) and botui ($ui_pid). Logs are in $prefix."
  status=0
  wait -n "$server_pid" "$ui_pid" || status=$?
  echo "A web service exited. See $prefix/botserver.log and $prefix/botui.log." >&2
  exit "$((status == 0 ? 1 : status))"
fi

echo "=== Fast Restart: botserver + botui + botmodels ==="

killall -9 botserver botui uvicorn 2>/dev/null || true
pkill -x botserver || true
pkill -x botui || true
pkill -f "target/debug/botserver" || true
pkill -f "botmodels" || true
pkill -f "uvicorn.*src.main" || true
sleep 1


# Optional extra feature set for product/dev profiles (e.g. sources).
FEATURES_ARG=""
if [ -n "${GB_BOTSERVER_FEATURES:-}" ]; then
  FEATURES_ARG="--features ${GB_BOTSERVER_FEATURES}"
fi
cargo build -p botserver ${FEATURES_ARG}
cargo build -p botui

# Load operator-provided secrets before choosing the BotModels key, so a value
# from .env/Vault-injected env is honoured. Never fall back to a shipped literal.
set -a; source .env 2>/dev/null; set +a
if [ -z "${BOTMODELS_API_KEY:-}" ] || [ ${#BOTMODELS_API_KEY} -lt 32 ]; then
  if [ -n "${BOTMODELS_API_KEY:-}" ]; then
    echo "WARNING: BOTMODELS_API_KEY is too short; generating an ephemeral key instead" >&2
  fi
  if command -v python3 >/dev/null 2>&1; then
    BOTMODELS_API_KEY=$(python3 -c 'import secrets; print(secrets.token_hex(24))')
  elif command -v openssl >/dev/null 2>&1; then
    BOTMODELS_API_KEY=$(openssl rand -hex 24)
  else
    echo "ERROR: no CSPRNG available (python3 or openssl) to generate BOTMODELS_API_KEY" >&2
    exit 1
  fi
  if [ -z "${BOTMODELS_API_KEY:-}" ]; then
    echo "ERROR: failed to generate a BotModels API key" >&2
    exit 1
  fi
fi
export BOTMODELS_API_KEY
echo "  botmodels API key ready (length ${#BOTMODELS_API_KEY})"

cd botmodels
UVICORN=$(which uvicorn 2>/dev/null || echo "$HOME/.local/bin/uvicorn")
# BotModels authenticates HTTP with API_KEY and voice sockets with ?api_key=.
# One shared key goes to both BotModels and botserver; bind to loopback only so
# there is no guessable default and no external exposure (#2764).
API_KEY="$BOTMODELS_API_KEY" nohup $UVICORN src.main:app --host 127.0.0.1 --port 8085 > ../botmodels.log 2>&1 &
echo "  botmodels PID: $!"
cd ..

for i in $(seq 1 20); do
  if curl -s http://localhost:8085/api/health > /dev/null 2>&1; then
    echo "  botmodels ready"
    break
  fi
  sleep 1
done

VAULT_BIN="${VAULT_BIN:-./botserver-stack/bin/vault/vault}"
# Only resolve Drive credentials when they were not provided by the caller;
# never overwrite working env with an empty Vault read.
if [ -z "${OTTERIO_ACCESS_KEY:-}" ]; then
  OTTERIO_ACCESS_KEY=$($VAULT_BIN kv get -field=accesskey -tls-skip-verify secret/gbo/drive 2>/dev/null)
  OTTERIO_SECRET_KEY=$($VAULT_BIN kv get -field=secret -tls-skip-verify secret/gbo/drive 2>/dev/null)
fi
OTTERIO_ENDPOINT="${OTTERIO_ENDPOINT:-http://127.0.0.1:9100}"
OTTERIO_BUCKET="${OTTERIO_BUCKET:-default.gbai}"
OTTERIO_SERVER="${OTTERIO_SERVER:-http://127.0.0.1:9100}"
BOTMODELS_HOST="http://localhost:8085" RUST_LOG=info nohup ./target/debug/botserver --noconsole > botserver.log 2>&1 &
echo "  botserver PID: $!"

sleep 2

nohup ./target/debug/botui > botui.log 2>&1 &
echo "  botui PID: $!"

echo "Done. botserver=$(pgrep -f 'botserver --noconsole') botui=$(pgrep -f botui) botmodels=$(pgrep -f botmodels)"
