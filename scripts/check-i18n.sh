#!/usr/bin/env bash
# Single entry point for the locale-catalogue gate (#2088, #2542).
#
# Runs both checks that protect the UI from rendering a raw key:
#   1. content-tools -- i18n_lint --check   catalog hygiene + keys the UI asks
#      for in botui/ui HTML/JS and server-rendered Rust ui_fragments
#   2. content-tools -- i18n_pseudo --check the pseudo-locale generator stays valid
#
# Usage:
#   scripts/check-i18n.sh            # gate (exit 1 on a new violation)
#   scripts/check-i18n.sh --report   # human report only, never fails
#
# CI runs the plain form (.github/workflows/ci.yml, job "i18n catalog gate").
set -euo pipefail

cd "$(dirname "$0")/.."

mode="${1:-}"
if [[ "$mode" == "--report" ]]; then
  cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin content-tools -- i18n_lint
  cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin content-tools -- i18n_pseudo --check
  exit 0
fi

cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin content-tools -- i18n_lint --check
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin content-tools -- i18n_pseudo --check
echo "i18n gate: OK"
