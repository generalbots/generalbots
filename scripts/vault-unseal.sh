#!/usr/bin/env bash
# Unseal Vault/OpenBao from an operator-supplied key file (#3162).
#
# Why this is a script and not a botserver startup step: botserver needs Vault
# to read `secret/gbo/tables` before it can build its database pool, so a copy
# of the unseal keys inside the server process would recreate the deadlock it
# is meant to solve and widen the blast radius. Unsealing belongs to the
# supervisor (a systemd unit, an Incus start hook) or to an operator following
# the runbook. The keys never enter the repository: the path must resolve
# outside the checkout, and `ops-tools check-identity-secrets` enforces that
# before a single key is read.
#
# Usage:
#   scripts/vault-unseal.sh --status            # report the health state only
#   scripts/vault-unseal.sh [--dry-run]         # unseal with the configured keys
#   scripts/vault-unseal.sh --key-file <path>   # override VAULT_UNSEAL_KEY_FILE
#
# Environment:
#   VAULT_ADDR                 required (the same value botserver uses)
#   VAULT_UNSEAL_KEY_FILE      default /tmp/vault-unseal-key-gb
#   VAULT_UNSEAL_THRESHOLD     keys to submit, default 3 (the installer creates
#                              5 shares with a threshold of 3)
#   VAULT_BIN                  vault/bao binary; discovered when unset
#   VAULT_CACERT, VAULT_SKIP_VERIFY   as for the CLI
#
# Exit codes: 0 unsealed (or already unsealed); 1 the unseal did not reach the
# threshold, or the key material is unusable; 2 usage error.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

identity_guard() {
    cargo run --locked --quiet --manifest-path "$ROOT/scripts/botcheck/Cargo.toml" \
        --no-default-features --features tools,audit --bin ops-tools -- \
        check-identity-secrets "$@"
}

usage() {
    sed -n '2,26p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 2
}

mode="unseal"
dry_run=0
key_file="${VAULT_UNSEAL_KEY_FILE:-/tmp/vault-unseal-key-gb}"

while [ $# -gt 0 ]; do
    case "$1" in
        --status) mode="status" ;;
        --dry-run) dry_run=1 ;;
        --key-file) shift; [ $# -gt 0 ] || usage; key_file="$1" ;;
        -h|--help) usage ;;
        *) echo "vault-unseal: unknown argument '$1'" >&2; usage ;;
    esac
    shift
done

vault_addr="${VAULT_ADDR:-}"
if [ -z "$vault_addr" ]; then
    echo "vault-unseal: VAULT_ADDR is not set; source the stack .env first" >&2
    exit 2
fi

find_vault_bin() {
    if [ -n "${VAULT_BIN:-}" ] && [ -x "${VAULT_BIN}" ]; then
        printf '%s\n' "${VAULT_BIN}"
        return 0
    fi
    local candidate
    for candidate in \
        "$ROOT/botserver-stack/bin/vault/bao" \
        "$ROOT/botserver-stack/bin/vault/vault" \
        "${BOTSERVER_STACK_PATH:-/opt/gbo}/bin/vault/bao" \
        "${BOTSERVER_STACK_PATH:-/opt/gbo}/bin/vault/vault"; do
        if [ -x "$candidate" ]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    for candidate in bao vault; do
        if command -v "$candidate" >/dev/null 2>&1; then
            command -v "$candidate"
            return 0
        fi
    done
    return 1
}

# Reads `/v1/sys/health` and prints the state the readiness probe also reports:
# ok | standby | performance_standby | sealed | not_initialized | unreachable.
health_state() {
    local body code
    local -a curl_opts=(-s --connect-timeout 2 --max-time 4)
    if [ "${VAULT_SKIP_VERIFY:-}" = "true" ] || [ "${VAULT_SKIP_VERIFY:-}" = "1" ]; then
        curl_opts+=(-k)
    elif [ -n "${VAULT_CACERT:-}" ] && [ -f "${VAULT_CACERT}" ]; then
        curl_opts+=(--cacert "${VAULT_CACERT}")
    fi
    body=$(curl "${curl_opts[@]}" -w '\n%{http_code}' \
        "${vault_addr%/}/v1/sys/health" 2>/dev/null || true)
    code=$(printf '%s' "$body" | tail -n1)
    body=$(printf '%s' "$body" | sed '$d')
    if [ -z "$code" ] || [ "$code" = "000" ]; then
        echo "unreachable"
        return 0
    fi
    if printf '%s' "$body" | grep -q '"sealed":true'; then
        echo "sealed"
        return 0
    fi
    if printf '%s' "$body" | grep -q '"initialized":false'; then
        echo "not_initialized"
        return 0
    fi
    if printf '%s' "$body" | grep -q '"performance_standby":true'; then
        echo "performance_standby"
        return 0
    fi
    if printf '%s' "$body" | grep -q '"standby":true'; then
        echo "standby"
        return 0
    fi
    echo "ok"
}

if [ "$mode" = "status" ]; then
    state=$(health_state)
    echo "vault-unseal: vault: $state"
    case "$state" in
        sealed|not_initialized) exit 1 ;;
        unreachable) exit 1 ;;
        *) exit 0 ;;
    esac
fi

# The key path is validated before it is opened: a file inside the checkout is
# refused, so an accidental commit is caught at the door.
if ! identity_guard --key-file "$key_file"; then
    echo "vault-unseal: refusing to read '$key_file'" >&2
    echo "vault-unseal: keep the unseal keys in the private credential store or /tmp" >&2
    exit 1
fi

state=$(health_state)
if [ "$dry_run" = "1" ]; then
    # A dry run answers "what would this do", so it does not need Vault to be
    # reachable and it never reads the binary.
    threshold="${VAULT_UNSEAL_THRESHOLD:-3}"
    if ! [[ "$threshold" =~ ^[1-9][0-9]*$ ]]; then
        echo "vault-unseal: VAULT_UNSEAL_THRESHOLD must be a positive integer" >&2
        exit 2
    fi
    mapfile -t dry_keys < <(
        sed -E 's/^[[:space:]]*[^=]*([Uu][Nn][Ss][Ee][Aa][Ll])[^=]*=[[:space:]]*//' "$key_file" \
            | grep -E '^[A-Za-z0-9+/=]{20,}$'
    )
    echo "vault-unseal: dry run; vault: $state; '$key_file' holds ${#dry_keys[@]} key(s), threshold $threshold"
    exit 0
fi

case "$state" in
    ok|standby|performance_standby)
        echo "vault-unseal: already unsealed (vault: $state)"
        exit 0
        ;;
    unreachable)
        echo "vault-unseal: no answer from $vault_addr; start the service first" >&2
        exit 1
        ;;
    not_initialized)
        echo "vault-unseal: the store is not initialized; run the installer, not this script" >&2
        exit 1
        ;;
esac

vault_bin=$(find_vault_bin) || {
    echo "vault-unseal: no vault/bao binary found; set VAULT_BIN" >&2
    exit 1
}

threshold="${VAULT_UNSEAL_THRESHOLD:-3}"
if ! [[ "$threshold" =~ ^[1-9][0-9]*$ ]]; then
    echo "vault-unseal: VAULT_UNSEAL_THRESHOLD must be a positive integer" >&2
    exit 2
fi

# One key per line. Accepted forms: `Vault_Unseal_Key_1=<b64>`,
# `VAULT_UNSEAL_KEY_1=<key>` and a bare key on its own line. The name is
# stripped, then only values that look like a key survive; a path
# (`VAULT_UNSEAL_KEYS_FILE=/opt/...`) never does. Values are never echoed; the
# counter is the only progress shown.
mapfile -t keys < <(
    sed -E 's/^[[:space:]]*[^=]*([Uu][Nn][Ss][Ee][Aa][Ll])[^=]*=[[:space:]]*//' "$key_file" \
        | grep -E '^[A-Za-z0-9+/=]{20,}$' \
        | head -n "$threshold"
)

if [ "${#keys[@]}" -lt "$threshold" ]; then
    echo "vault-unseal: '$key_file' holds ${#keys[@]} usable key(s), need $threshold" >&2
    exit 1
fi

submitted=0
for key in "${keys[@]}"; do
    if "$vault_bin" operator unseal "$key" >/dev/null 2>&1; then
        submitted=$((submitted + 1))
        echo "vault-unseal: key $submitted/$threshold accepted"
    else
        echo "vault-unseal: key $((submitted + 1)) rejected; check the file order" >&2
    fi
    unset key
done

state=$(health_state)
echo "vault-unseal: vault: $state"
case "$state" in
    ok|standby|performance_standby)
        echo "vault-unseal: unseal complete; restart botserver so the pool can be built"
        exit 0
        ;;
    *)
        echo "vault-unseal: still $state after $submitted key(s); see the runbook" >&2
        exit 1
        ;;
esac
