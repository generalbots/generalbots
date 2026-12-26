# Environment Variables 🟡 BETA

The table below lists the names in the `ENV_ALLOWED` contract. Other values
belong to one of four places, depending on their purpose. Use
**Vault** for credentials, **Settings** for the operator's choices, the
**installer** for the stack and its service endpoints, and the **source** for
constants.

The `env_allowlist` command in `scripts/botcheck/src/bin/quality-tools.rs`
checks Rust environment reads against that contract and the legacy baseline.

## The allowlist

| Variable | Owner | Why it cannot move | First read |
|---|---|---|---|
| `VAULT_ADDR` | Vault | Where Vault is. The process cannot ask Vault where Vault is; the installer writes it into `.env` and it is inherited by the `vault` child processes. | `botserver/src/main_body.rs` |
| `VAULT_TOKEN` | Vault | A nonempty token takes precedence over the token file. | `botserver/crates/botcoresecrets/src/token_source.rs` |
| `VAULT_TOKEN_FILE` | Vault | Path of the token file the installer generates so the token is never written into `.env`. | `botserver/crates/botcoresecrets/src/token_source.rs` |
| `VAULT_CACERT` | Vault | Path to the CA bundle that verifies Vault itself, so it cannot be stored inside Vault. | `botserver/crates/botcorepkg/src/installer_vault/credentials.rs` |
| `VAULT_SKIP_VERIFY` | Vault (development only) | TLS bypass for a self-signed local Vault. A value that configures the connection to Vault cannot live in Vault. | `botserver/crates/botcoresecrets/src/manager.rs` |
| `RUST_LOG` | Logging | The tracing filter is installed before the stack, the Vault client or the Settings store exist. | `botserver/src/main_body.rs` |
| `LOG_LEVEL` | Logging | Read by the BotModels Python service at import time, before its own configuration load. Rust does not read it. | `botmodels/src/core/logging.py` |
| `BOTSERVER_STACK_PATH` | Installer | Root of the stack (`conf/`, `data/`, certificates). Every other path resolves from it, so a stack cannot describe its own location. | `botserver/src/main_body.rs` |
| `GB_STACK_PATH` | Installer | Legacy alias of the stack root, still accepted by the path resolver for installs produced before the rename. | `botserver/crates/botcorebot/src/utils.rs` |
| `GB_SERVICES_ON` | Installer | Which services to provision, decided before a product file or config row exists — for example re-enabling `directory` on a GB Lite install. | `botserver/crates/botcore/src/product/services.rs` |
| `GB_DESKTOP_MODE` | Installer | Selects the product file and the secret backend before either is loaded, so it is a launcher flag rather than a setting. | `botapp/src/desktop/wizard/paths.rs` |
| `GB_ROOTLESS_WEB` | Installer | Launcher mode for the rootless web stack. Bootstrap reads it before Vault is available so it can start Vault and seed PostgreSQL without root. | `botserver/crates/botcore/src/bootstrap/bootstrap_manager/install.rs` |
| `AGENT_INCUS_BIN` | Installer / desktop agent | Manual or installer-provided Incus wrapper used by the desktop agent runtime. It is operational launcher wiring, not a test-only switch. | `botapp/src/desktop/agent_runtime/detect.rs`, `botapp/src/desktop/sidecar/agent_env.rs` |
| `GB_LLM_LOCAL_SLOTS` | Local engine | The engine's real `--parallel`. The launcher exports it and both the admission gate and the startup guard read it back to prove the two agree (#3279, #3284); a disagreement is a startup refusal. | `botserver/crates/botllm/src/local/startup_guard.rs` |
| `GB_LLM_LOCAL_PROFILE` | Local engine | Service or desktop capacity policy, needed on a host that has no product file yet. | `botserver/crates/botsettings/src/on_device_ai/engine_guard_startup.rs` |
| `GB_TEST_RIG` | Test rig | Off-screen switch for the desktop shell. Test code is exempt from the guard, but this read sits in a release path. | `botapp/src/desktop/splash.rs` |

`VAULT_CACHE_TTL` is also read (`botserver/crates/botcoresecrets/src/manager.rs`,
default 300 s) and still appears in `botserver/.env.example`, but it is not part
of the contract: it sits on the guard's shrink-only baseline, so setting it
works and setting a new name does not.

## Where everything else lives

| Value | Owner | Where it lives |
|---|---|---|
| Database, cache, Drive/S3, mail, LiveKit, directory (Zitadel), vector DB, ALM, encryption keys | Vault | `gbo/tables`, `gbo/cache`, `gbo/drive`, `gbo/email`, `gbo/meet`, `gbo/directory`, `gbo/vectordb`, `gbo/alm`, `gbo/encryption` |
| LLM provider, model and key | Vault + Settings | Per-bot path under `secret/gbo/`, global fallback `secret/gbo/llm`; the operator changes it in **Settings → Model**, as described in [LLM Configuration](./llm-config.md) |
| Per-bot model, prompt, thresholds, feature switches | Settings, `.gbot`, Integrations | The Settings app for model/knowledge/limits/language/media/agent, `PROMPT*.md` for the answer text, Integrations for provider fields; see [Where Each Setting Lives Now](./config-csv.md) |
| Service endpoints, ports and paths of the local stack | Installer | The stack configuration the first-run installer writes; no operator hand-edits a unit file |
| Agent Mode limits (CPU, memory, idle timeout, snapshot cap), Vibe project caps | Settings / project record | The Agent Mode panel and the Vibe project |
| Timeouts, intervals, batch sizes, caps | Code | Constants next to the code that uses them |

## Legacy fallbacks

Some of the names above are still read from the environment as a fallback while
epic #3241 finishes — Drive credentials in
`botserver/crates/botcore/src/config/from_vault.rs` are one example. Those call
sites are enumerated, file by file, in `scripts/env_allowlist_baseline.txt`; the
list is a ceiling that may only fall, and the guard fails on a new one. A
deployment configures the owner, not the fallback: an environment value that
also exists in Vault is the one that loses.

### Development-only reads and the release proof (#3244)

Names classified as development-only in `quality-tools env_allowlist` are not an
environment contract. Production Rust must either delete the read or use one
of the `botlib::dev_env_value!`, `botlib::dev_env_truthy!` or
`botlib::dev_env_present!` macros. Those macros put the `std::env` read behind
`cfg(debug_assertions)`; their release branch receives no environment value and
always returns the disabled result. A test harness may set a development name
to exercise the debug branch, but a release build cannot be configured by that
name.

The proof is two complementary checks, both required when changing a
development switch:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-dev-env-release
cargo test -p botlib dev_env --lib
```

`--check` rejects a raw production read even if it is added to the shrink-only
baseline; `--self-test` proves that rejection still fires. The `botlib` tests
exercise the release (`debug_build = false`) and debug helper branches,
including the macros, and therefore document the release-proof boundary. This
does not apply to installer-owned wiring such as `GB_ROOTLESS_WEB` or
`AGENT_INCUS_BIN`, which are operational inputs rather than development
switches.

## `.env` files

`botserver/.env.example` carries the Vault connection only, and `.env` itself is
git-ignored. A deployment sets `VAULT_ADDR`, `VAULT_TOKEN` (or a token file) and
`VAULT_CACERT`. See [Secrets Management](./secrets-management.md) for the Vault
layout and the rotation runbook.

## Enforcement

Run the CI checks from the repository root.

```bash
cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin quality-tools -- env_allowlist --check
cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin quality-tools -- env_allowlist --self-test
```

Test code is exempt from the guard, but this read sits in a release path. | `botapp/src/desktop/splash.rs` |

`VAULT_CACHE_TTL` is also read (`botserver/crates/botcoresecrets/src/manager.rs`,
default 300 s) and still appears in `botserver/.env.example`, but it is not part
of the contract: it sits on the guard's shrink-only baseline, so setting it
works and setting a new name does not.

## Where everything else lives

| Value | Owner | Where it lives |
|---|---|---|
| Database, cache, Drive/S3, mail, LiveKit, directory (Zitadel), vector DB, ALM, encryption keys | Vault | `gbo/tables`, `gbo/cache`, `gbo/drive`, `gbo/email`, `gbo/meet`, `gbo/directory`, `gbo/vectordb`, `gbo/alm`, `gbo/encryption` |
| LLM provider, model and key | Vault + Settings | Per-bot path under `secret/gbo/`, global fallback `secret/gbo/llm`; the operator changes it in **Settings → Model**, as described in [LLM Configuration](./llm-config.md) |
| Per-bot model, prompt, thresholds, feature switches | Settings, `.gbot`, Integrations | The Settings app for model/knowledge/limits/language/media/agent, `PROMPT*.md` for the answer text, Integrations for provider fields; see [Where Each Setting Lives Now](./config-csv.md) |
| Service endpoints, ports and paths of the local stack | Installer | The stack configuration the first-run installer writes; no operator hand-edits a unit file |
| Agent Mode limits (CPU, memory, idle timeout, snapshot cap), Vibe project caps | Settings / project record | The Agent Mode panel and the Vibe project |
| Timeouts, intervals, batch sizes, caps | Code | Constants next to the code that uses them |

## Legacy fallbacks

Some of the names above are still read from the environment as a fallback while
epic #3241 finishes — Drive credentials in
`botserver/crates/botcore/src/config/from_vault.rs` are one example. Those call
sites are enumerated, file by file, in `scripts/env_allowlist_baseline.txt`; the
list is a ceiling that may only fall, and the guard fails on a new one. A
deployment configures the owner, not the fallback: an environment value that
also exists in Vault is the one that loses.

### Development-only reads and the release proof (#3244)

Names classified as development-only in `quality-tools env_allowlist` are not an
environment contract. Production Rust must either delete the read or use one
of the `botlib::dev_env_value!`, `botlib::dev_env_truthy!` or
`botlib::dev_env_present!` macros. Those macros put the `std::env` read behind
`cfg(debug_assertions)`; their release branch receives no environment value and
always returns the disabled result. A test harness may set a development name
to exercise the debug branch, but a release build cannot be configured by that
name.

The proof is two complementary checks, both required when changing a
development switch:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-dev-env-release
cargo test -p botlib dev_env --lib
```

`--check` rejects a raw production read even if it is added to the shrink-only
baseline; `--self-test` proves that rejection still fires. The `botlib` tests
exercise the release (`debug_build = false`) and debug helper branches,
including the macros, and therefore document the release-proof boundary. This
does not apply to installer-owned wiring such as `GB_ROOTLESS_WEB` or
`AGENT_INCUS_BIN`, which are operational inputs rather than development
switches.

## `.env` files

`botserver/.env.example` carries the Vault connection only, and `.env` itself is
git-ignored. A deployment sets `VAULT_ADDR`, `VAULT_TOKEN` (or a token file) and
`VAULT_CACERT`. See [Secrets Management](./secrets-management.md) for the Vault
layout and the rotation runbook.

## Enforcement

```bash
python3 scripts/env_allowlist.py              # report
python3 scripts/env_allowlist.py --check      # exit 1 on a read outside the allowlist
python3 scripts/env_allowlist.py --self-test  # plant a read, assert the check fails
python3 scripts/env_allowlist.py --prune      # refresh the baseline after removing reads
```

`--check` prints the allowlist size, the number of reads scanned and one line per
violation:

```text
env allowlist: 12 names allowed (vault 5, logging 2, installer 4, test 1)
scanned 5225 Rust files (tests and #[cfg(test)] excluded): 678 reads, 84 allowed

violations (1):
  botserver/src/main_body.rs:505: GB_SHOULD_FAIL — new read, not on the allowlist
```

Test code is exempt: files under `tests/`, names ending `_test.rs`,
`_tests.rs` or `tests.rs`, and every item behind `#[cfg(test)]` are not scanned.
`build.rs` is skipped because cargo injects its `CARGO_*` variables at compile
time.

`scripts/env_allowlist_baseline.txt` records the reads that are still being
removed, as `path|NAME|count` rows. It is a **ceiling, not a snapshot**: a count
may fall and never rise, `--prune` drops rows that no longer match, and a new
read of a baselined name in a file fails. The rows are the work of #3242-#3246;
when the file is empty the allowlist above is the whole contract.

## Related

- [Secrets Management](./secrets-management.md) — the Vault paths and the rotation runbook
- [Where Each Setting Lives Now](./config-csv.md) — the owners of the retired `config.csv` keys
- [Imported settings](../02-architecture-packages/gbot.md) — the keys the file carried, for audit
- [LLM Configuration](./llm-config.md) — selecting the provider and model in Settings
- [Installation](../01-getting-started/installation.md) — the installer that writes the stack configuration
