#!/usr/bin/env bash
# PreToolUse hook for Claude Code — refuses destructive shell commands.
#
# Claude Code runs this before every Bash tool call, passing the tool input as
# JSON on stdin (`{"tool_name":"Bash","tool_input":{"command":"…"}}`). A
# non-zero exit aborts the call and shows the reason to the agent.
#
# The reviewed rule engine lives in the standalone Rust botcheck package
# (`scripts/botcheck/src/bin/pre-tool-use.rs`). This wrapper runs the built
# binary when present, otherwise builds/runs it offline through Cargo. If no
# Rust toolchain or binary is available it fails closed.
#
# Exit codes: 0 allow, 2 block (Claude Code shows stderr and skips the call).

set -euo pipefail

repo="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
target="${CARGO_TARGET_DIR:-$repo/scripts/botcheck/target}"

for candidate in "${BOTCHECK_PRE_TOOL_USE:-}" "$target/debug/pre-tool-use" "$repo/scripts/botcheck/target/debug/pre-tool-use"; do
  if [ -n "$candidate" ] && [ -x "$candidate" ]; then
    exec "$candidate" "$@"
  fi
done

if command -v cargo >/dev/null 2>&1; then
  exec cargo run --quiet --offline --locked \
    --manifest-path "$repo/scripts/botcheck/Cargo.toml" \
    --no-default-features --features tools --bin pre-tool-use -- "$@"
fi

echo "pre-tool-use: pre-tool-use binary is not built and cargo is unavailable; refusing the call" >&2
exit 2
