#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
prefix="${GB_LOCAL_PREFIX:-$PWD/.local}"
export CARGO_HOME="${CARGO_HOME:-$prefix/cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$prefix/rustup}"
export PATH="$CARGO_HOME/bin:$PATH"
if ps -eo stat=,comm= | awk '$1 !~ /^Z/ && ($2 == "cargo" || $2 == "rustc") { found=1 } END { exit !found }'; then
  echo "Another Rust build is active; run this after it exits." >&2
  exit 1
fi
cargo test -p botslides-core
cargo build -p botslides-core --bin preview
cargo build -p botslides-core --lib --target wasm32-unknown-unknown
install -m 644 "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/debug/botslides_core.wasm" \
  botui/ui/suite/slides/slides-core.wasm
node scripts/test-slides-core-parity.js \
  "${CARGO_TARGET_DIR:-target}/debug/preview" botui/ui/suite/slides/slides-core.wasm
