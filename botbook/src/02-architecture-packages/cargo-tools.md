# Cargo Tools Reference 🟡 BETA

Cargo extensions supply the lint, audit, coverage and dependency checks used around the botserver build.

## Tool map

| Tool | Install | Command | Job |
|---|---|---|---|
| `cargo-fmt` | ships with rustfmt | `cargo fmt --check` | Formatting gate. |
| `cargo-clippy` | ships with clippy | `cargo clippy --workspace -- -D warnings` | Lint gate; zero warnings required by the root `AGENTS.md`. |
| `cargo-audit` | `cargo install cargo-audit` | `cargo audit` | Known vulnerabilities in `Cargo.lock`. |
| `cargo-tree` | built in | `cargo tree --duplicates` | Duplicate dependency audit. |
| `cargo-tarpaulin` | `cargo install cargo-tarpaulin` | `cargo tarpaulin --out Html` | Optional coverage report. |
| `cargo-llvm-cov` | `cargo install cargo-llvm-cov` | `cargo llvm-cov --html` | Alternative coverage report. |
| `cargo-outdated` | `cargo install cargo-outdated` | `cargo outdated --root-deps-only` | Dependency staleness. |
| `cargo-bloat` | `cargo install cargo-bloat` | `cargo bloat --release --crates` | Binary size attribution. |
| `cargo-watch` | `cargo install cargo-watch` | `cargo watch -x check` | Local rebuild loop. |

Run `cargo fmt` and `cargo clippy` before calling a change done. `cargo audit` is a weekly maintenance task, not a per-commit gate. Coverage tools are optional and their thresholds are a project decision, not a fact in the code.

## Quality order

```
format → lint → check → test → audit (weekly)
```

Coverage tools do not replace the guards in `scripts/`; those read the book sources directly.

## Limits

| Claim | Status |
|---|---|
| Coverage threshold | Not asserted; no threshold is defined in the repository for this page. |
| Codecov / CI thresholds | Not asserted; example configurations are not project policy. |
| `--features email` in examples | Wrong; the feature is `mail` (see [Building from Source](./building.md)). |

## Related

- [Building from Source](./building.md) — toolchain, feature bundles and test commands.
- [Testing and Safety Tooling](./testing-safety.md) — safety-specific checks.
- [Dev guide: Quality](../dev/07-quality.md) — the documented guard workflow.
