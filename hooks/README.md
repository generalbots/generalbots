# Hooks

Scripts that Claude Code (and compatible agents) run around a tool call. They
are optional: the repository works without them, and nothing in the build reads
this directory.

## `pre-tool-use.sh`

Refuses a `Bash` tool call whose command matches a destructive shape — the
classes that cost work when run by accident: recursive force deletes of an
absolute or home path, `mkfs`, `dd`/redirects into a block device, fork bombs,
`git push --force` without `--force-with-lease`, `git reset --hard`,
`git clean -d/-f/-x`, `checkout -- .`, `branch -d`, shutdowns, `kill -9 -1`,
piping a download into a shell, `incus delete --force`, `DROP DATABASE` and
`DELETE FROM` without a `WHERE`.

### Input and output

Claude Code passes the tool payload as JSON on stdin:

```json
{ "tool_name": "Bash", "tool_input": { "command": "rm -rf /" } }
```

| Exit | Meaning |
|------|---------|
| `0`  | allow the call |
| `2`  | block the call; the reason on stderr is shown to the agent |

Non-`Bash` tools are allowed. A payload that cannot be parsed, or one with no
`command`, is **blocked** — a hook that cannot read the command must not allow
it.

### Wiring it in `.claude/settings.json`

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          { "type": "command", "command": "$CLAUDE_PROJECT_DIR/hooks/pre-tool-use.sh" }
        ]
      }
    ]
  }
}
```

`$CLAUDE_PROJECT_DIR` keeps the path valid on every machine. The wrapper runs
the built Rust `pre-tool-use` binary from `scripts/botcheck/target/debug` (or
`CARGO_TARGET_DIR`, or `BOTCHECK_PRE_TOOL_USE`). When the binary is not built it
runs the standalone botcheck package offline through Cargo; if neither the
binary nor Cargo is available it fails closed with exit 2. Build it explicitly
with:

```bash
cargo build --offline --locked --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin pre-tool-use
cargo run --offline --locked --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin pre-tool-use -- --self-test
```

No Python or Node runtime is required.

### What it does not do

It is a guard against accidents, not a sandbox. A shell can obfuscate a
command (`$(echo cm0K...)`, a script file, an alias). Commands a human really
means to run belong in a terminal, where the hook is not involved.

### Tests

```bash
printf '{"tool_name":"Bash","tool_input":{"command":"rm -rf /"}}' | hooks/pre-tool-use.sh; echo $?   # 2
printf '{"tool_name":"Bash","tool_input":{"command":"ls -la"}}'    | hooks/pre-tool-use.sh; echo $?   # 0
printf 'not json'                                                   | hooks/pre-tool-use.sh; echo $?   # 2
```
