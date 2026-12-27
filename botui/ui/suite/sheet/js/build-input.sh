#!/bin/sh
set -eu
cd "$(dirname "$0")"
rustc ../../../../../botserver/crates/botsheet-core/src/engine/input_worker.rs \
  --edition 2021 --target wasm32-unknown-unknown --crate-type cdylib \
  -C opt-level=z -C panic=abort -C strip=symbols -o sheet-input.wasm
chmod a-x sheet-input.wasm
