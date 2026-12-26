# Rust test commands

Run Cargo from the repository root. Use `--locked` to keep the workspace lockfile unchanged.

| Scope | Command |
|---|---|
| Discover tests in the shared library | `cargo test --locked -p botlib -- --list` |
| Run a matching group | `cargo test --locked -p botlib -- <name-filter>` |
| Server binary tests | `cargo test --locked -p botserver --bin botserver` |
| List integration tests | `cargo test --locked -p bottest -- --list` |
| Verify workspace test selection | `cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-workspace-tests -- --self-test` |

`--list` enumerates tests without running them. Check the number of matches before interpreting a filtered run. The [workspace layout](./crates.md) identifies the package to select for a given change.
