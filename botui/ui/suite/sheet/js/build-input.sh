#!/bin/sh
set -eu
out=${1:-sheet-input.wasm}
case "$out" in
  /*) ;;
  *) out="$(pwd)/$out" ;;
esac
cd "$(dirname "$0")"
rustc ../../../../../botserver/crates/botsheet-core/src/engine/input_worker.rs \
  --edition 2021 --target wasm32-unknown-unknown --crate-type cdylib \
  -C opt-level=z -C panic=abort -C strip=symbols -o "$out"
chmod a-x "$out"
