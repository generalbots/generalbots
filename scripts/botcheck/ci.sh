#!/usr/bin/env bash
# Run from the checkout root. The fetch step only stages the pinned dependencies.
set -euo pipefail
manifest=scripts/botcheck/Cargo.toml
server=scripts/botcheck/static-server/Cargo.toml
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/scripts/botcheck/target}"
cargo fetch --locked --manifest-path "$manifest"
export CARGO_NET_OFFLINE=true
cargo test --offline --locked --manifest-path "$server"
cargo test --offline --locked --manifest-path "$manifest" --no-fail-fast
cargo build --offline --locked --manifest-path "$manifest" --bins
tools="$CARGO_TARGET_DIR/debug"
"$tools/check-app-manifest"
"$tools/check-test-layout" --self-test
"$tools/check-test-layout" --check
"$tools/check-project-csv-contract"
"$tools/check-rust-only-tooling" --self-test
"$tools/check-rust-only-tooling"
"$tools/pre-tool-use" --self-test
"$tools/botcheck" guard
"$tools/botcheck" test --all --json
