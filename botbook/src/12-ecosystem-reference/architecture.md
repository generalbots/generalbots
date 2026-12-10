# Testing Architecture 🟡 BETA

This chapter is historical. The test framework it diagrammed — a fixed
execution layer, a mocked harness and a temporary stack — has been replaced by
the test tree and gates the repository uses today:

| Layer | Where | Command |
|---|---|---|
| Unit tests | inline `#[cfg(test)]` and crate `tests/` | `cargo test -p <crate>` |
| Binary-crate units | botserver has no lib target | `cargo test -p botserver --bin botserver` |
| Integration | `bottest/tests/{unit,integration,e2e}` | `cargo test -p bottest` |
| Tenant isolation | `bottest/tests/integration/tenant_isolation.rs` | `cargo test -p bottest --features integration tenant_isolation` |
| Browser UAT | Chrome CDP against the live app | per-issue evidence run |
| Model evaluation | `boteval` | CI only (`ci.yml` → `evaluate`) |

The current descriptions are in
[Testing strategy](./testing.md),
[End-to-end testing](./e2e-testing.md),
[Unit coverage](./unit-coverage.md) and
[CI/CD integration](./ci-cd.md). The ASCII diagram and the
`bottest/tests/unit/` path map that this chapter used to carry are retired;
they described a harness the tree no longer has.

## See also

- [Testing](./testing.md)
- [End-to-end testing](./e2e-testing.md)
- [Unit test coverage](./unit-coverage.md)
- [CI/CD integration](./ci-cd.md)
