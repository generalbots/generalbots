#!/usr/bin/env bash
# Install and run the complete local development stack through BotServer.
set -eu
cd -- "$(dirname -- "$0")"
case "$#:${1:-}" in
  0:|1:--user) exec ./restart.sh --user ;;
  1:--uat)
    export BOTSERVER_STACK_PATH="$(mktemp -d "${TMPDIR:-/tmp}/gb-uat.XXXXXX")"
    echo "Using fresh UAT stack $BOTSERVER_STACK_PATH"
    exec ./restart.sh --user --uat ;;
  *) echo "Usage: $0 [--user|--uat]" >&2; exit 2 ;;
esac
