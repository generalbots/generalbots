#!/usr/bin/env bash
# Provision the Incus CLI inside the bot container so Terminal and Agent Mode
# can reach the host daemon through the `incus-sock` proxy device.
#
# Run as root inside the `bot` container (srv1-bot-deploy pushes and runs this
# before installing the server bundle). Idempotent: once incus-client is
# installed it only verifies the socket and daemon access. No host PTY is used.
set -euo pipefail

socket="${INCUS_SOCKET:-/tmp/incus.sock}"

if ! command -v incus >/dev/null 2>&1; then
    if ! command -v apt-get >/dev/null 2>&1; then
        echo "incus CLI is missing and apt-get is unavailable; install incus-client in the bot container" >&2
        exit 1
    fi
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends incus-client
fi

command -v incus >/dev/null 2>&1 || {
    echo "incus-client installation did not provide the incus CLI on PATH" >&2
    exit 1
}

if [ ! -S "$socket" ]; then
    echo "host Incus socket proxy is missing at $socket" >&2
    echo "Ensure the host default profile has the incus-sock proxy device (register_host / INFRA.md)" >&2
    exit 1
fi

verify() {
    INCUS_SOCKET="$socket" incus version >/dev/null
    INCUS_SOCKET="$socket" incus list --format csv -c n >/dev/null
}

if ! verify 2>/dev/null; then
    detail=$(INCUS_SOCKET="$socket" incus version 2>&1 || true)
    echo "incus CLI cannot reach the host daemon through $socket" >&2
    if [ -n "$detail" ]; then
        echo "$detail" >&2
    fi
    echo "Check that the bot container runs as root and the incus-sock device uses uid=0 gid=0 mode=0660" >&2
    exit 1
fi

echo "Terminal runtime ready: $(command -v incus) via $socket"
