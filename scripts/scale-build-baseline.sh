#!/usr/bin/env bash
# #4548/#4573 repeatable Cargo timing baseline. Does not modify source files;
# run from the repository root with a dedicated CARGO_TARGET_DIR.
set -euo pipefail

OUT_DIR="${SCALE_BASELINE_OUT:-$HOME/.cache/vibe/tmp/scale-baseline}"
TARGET_DIR="${SCALE_BASELINE_TARGET:-$HOME/.cache/vibe/tmp/scale-target}"
mkdir -p "$OUT_DIR" "$TARGET_DIR"

export CARGO_TARGET_DIR="$TARGET_DIR"

{
  echo "git_sha=$(git rev-parse HEAD)"
  echo "rustc=$(rustc --version 2>/dev/null || echo unavailable)"
  echo "cargo=$(cargo --version 2>/dev/null || echo unavailable)"
  echo "os=$(uname -srmo)"
  echo "cores=$(nproc 2>/dev/null || echo unknown)"
  echo "memory=$(free -m 2>/dev/null | awk '/^Mem:/ {print $2}' || echo unknown)"
  echo "target_dir=$TARGET_DIR"
} > "$OUT_DIR/environment.txt"

cargo metadata --locked --format-version 1 > "$OUT_DIR/metadata.json"
cargo tree --locked -p botserver -e features > "$OUT_DIR/tree-botserver-features.txt"
cargo tree --locked -p botserver -i botcore > "$OUT_DIR/tree-botcore-invert.txt"
cargo tree --locked -d > "$OUT_DIR/tree-duplicates.txt"

for case in \
  "targeted-check:check -p botdocs" \
  "warm-botserver:build -p botserver" \
  "office-worker:check -p botoffice" \
  "realtime-worker:check -p botrealtime-role"
do
  name="${case%%:*}"
  args="${case#*:}"
  /usr/bin/time -v cargo $args --locked --timings 2> "$OUT_DIR/$name.time.txt" \
    > "$OUT_DIR/$name.log" || true
done

echo "baseline written to $OUT_DIR"
