#!/usr/bin/env bash
# Build the fresh UI WASM modules shipped by CI deployment packaging (#4828/#4837).
# Requires the wasm32-unknown-unknown Rust target; the caller owns toolchain setup.
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-dist/ui-wasm}
mkdir -p "$out"
out=$(realpath "$out")

cargo build --locked -p botooxml --target wasm32-unknown-unknown \
  --no-default-features --lib --release
cp target/wasm32-unknown-unknown/release/botooxml.wasm "$out/botooxml.wasm"
sh botui/ui/suite/sheet/js/build-input.sh "$out/sheet-input.wasm"

test -s "$out/botooxml.wasm"
test -s "$out/sheet-input.wasm"
node botserver/crates/botooxml/scripts/wasm_runtime_smoke.js "$out/botooxml.wasm"
node botui/ui/suite/sheet/tests/issue_4837_sheet_input_wasm_smoke.js "$out/sheet-input.wasm"
echo "ui-wasm: OK ($out/botooxml.wasm, $out/sheet-input.wasm)"
