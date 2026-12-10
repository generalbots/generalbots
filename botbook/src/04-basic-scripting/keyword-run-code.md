# RUN PYTHON / RUN JAVASCRIPT / RUN BASH 🟡 BETA

These keywords run a short program in a code sandbox and return its output.
There is no `RUN CODE` keyword.

## Syntax

```basic
result = RUN PYTHON "print(2 + 2)"
result = RUN JAVASCRIPT "console.log(1 + 1)"
result = RUN BASH "printf hello"

result = RUN PYTHON WITH FILE "scripts/report.py"
```

`RUN JS` is an alias for `RUN JAVASCRIPT`. The inline form takes one expression;
the `WITH FILE` form takes a path inside the bot's materialized work tree.

## Sandbox

The sandbox runtime is selected by `sandbox-runtime`. The supported values are
`docker` and `firecracker`; an unknown value fails closed. The `process` runtime
runs code directly on the host and is refused unless
`GB_SANDBOX_ALLOW_UNISOLATED_PROCESS=true` is set. Network access is off unless
`sandbox-network` is enabled.

A `RUN` call has a hard 60-second caller deadline, with the sandbox's own
deadline clamped below it so the process group is killed first.

## Example

```basic
code = "print(sum([1, 2, 3]))"
total = RUN PYTHON code
TALK "Total: " + total
```

## Limits

- The result is stdout only. A non-zero exit status is reported as an error.
- There is no Incus runtime here. Documentation that names Incus is wrong; the
  code selects Docker, Firecracker or the explicitly enabled process runtime.
- `WITH FILE` is restricted to the bot's own work tree (current org layout and
  legacy bot-name layout). It cannot read another tenant's files.
- `RUN BASH` is a sandboxed command, not an interactive shell.

Implementation: `botserver/crates/botbasic_ai/src/keywords/code_sandbox/`
(`run_python_keyword.rs`, `execute_file.rs`, `from_bot_config.rs`).

See also [the generated AI reference](./generated/ai.md).
