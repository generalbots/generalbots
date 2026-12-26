
## Test layout and naming

Regression tests live in `scripts/botcheck/tests/<area>.rs` entry targets with
modules under `tests/regressions/<area>/<behavior>.rs` (or a feature folder
`tests/regressions/<area>/<behavior>/` with an explicit root file). Filenames
and test target names use `<area>/<behavior>`, never issue numbers or batch
numbers. Issue numbers stay in `//!` doc comments (`//! Regression coverage for #NNNN ...`)
and in `issues: &[...]` metadata. To add a test, add it to the matching area
target; a new area needs an owner note in this README. `check-*` and `*-tools`
binaries are tools, not feature tests.

Areas: `office`, `business`, `apps-ui`, `vibe` (plus `platform` when needed).

Run the layout guard: `cargo run --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-test-layout -- --check`
(the guard also accepts `--self-test`).
# Botcheck

Run at the General Bots checkout root. This Cargo workspace is independent of
the server, Tauri and BotModels. The runner needs Rust, a C compiler for
QuickJS, and Git. Stage the pinned dependencies once before disconnecting.

```sh
cargo fetch --locked --manifest-path scripts/botcheck/Cargo.toml
cargo build --offline --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features runner --bin botcheck
export PATH="$PWD/scripts/botcheck/target/debug:$PATH"
botcheck list --json
botcheck test settings.model-key
botcheck test chat
botcheck test --changed
botcheck test --all --json
botcheck test --all --shard 2/4 --json
botcheck offline-inventory --json
botcheck guard
```

If you set `CARGO_TARGET_DIR`, use its debug directory instead. GitHub and
Forgejo run `bash scripts/botcheck/ci.sh`. Only the initial fetch needs a
registry. The script tests both Rust packages and checks the registered cases,
app manifest, CSV contract and runtime baseline. It never starts the product.

## Reading results

`--all` means every registered offline case. The report separately counts
pending files. They include helpers and live tests and do not count as passes.
`--changed` reads staged, unstaged and untracked inputs. A shared input, an
unknown path or a clean checkout selects every registered case. Use the
process exit status directly. Piping through a display filter can hide errors.

The catalog is the only dispatch list. Add a stable feature and behavior ID,
source path, input directories, engine and historical issue numbers in
`src/catalog.rs`. Every registered case also has a reviewed `ManifestEntry` with
its category, required fixtures and services, selection rule, expected output,
Node-era replacement, owner, status, required flag and skip/unavailable reason.
`botcheck list --json` includes both tables. Validation rejects missing,
duplicate or orphan manifest rows, empty fields and unexplained skip or
unavailable statuses. A test discovered on disk never becomes executable by
discovery alone. `pending.txt` is empty now that the BotUI JS regression
inventory was migrated to Rust ports under `src/bin/ui-tests-batch-*` (#4175);
those binaries are run directly by `cargo test` in CI. A new required case
must have a runner. The two Chat cases exercise source assertions only. Their
original DOM and rendering checks remain separate.

`botcheck test` accepts an optional deterministic `--shard PART/TOTAL` after
the selector. Shards are zero-based modulo the selected catalog order, so every
selected case runs in exactly one shard and the union accounts for the full
selection. Each worker still runs in a fresh bounded process with a timeout.
The JSON report carries selected, passed, failed, skipped and unavailable
counts, the `required_unmet` case IDs, and per-case status, source, required
flag, duration and sanitized reason. A skipped or unavailable required case
cannot satisfy the check and makes the command exit non-zero.

## Offline regression inventory (#4167)

`scripts/botcheck/offline-inventory/*.tsv` is the reviewed inventory for direct
children of `botui/ui/suite/tests/` matching `issue_*offline*.js`. The #4175
Rust migration retired the Node suites; the remaining rows cover the surviving
QuickJS-driven pilot cases only. The header is
`path`, `classification`, `owner`, `execution`, `parent`, `disposition`. Keep
every row explicit: a new candidate without a row fails `botcheck guard` and
`botcheck offline-inventory`; a missing file, stale path, duplicate row, missing
parent or cyclic parent reference also fails without importing or executing any
test code. New JS test candidates must first be evaluated for a Rust port.

Classifications are `standalone-offline`, `transitive-with-parent`, `helper`,
`browser`, `integration`, `retired-with-replacement` and `pending-review`.
Every row needs an owner and a non-empty disposition. `execution` is a comma
list of `npm`, `ci`, `botcheck:<case-id>` or `none`; scheduled rows must match
their actual package/CI/catalog membership and non-scheduled rows must not name a
runner. The report derives all counts during the check and lists every
npm-only, CI-only and neither-list path so local/CI differences are explained
rather than frozen as constants. `pending.txt` now stays empty after the #4175
migration; the compiled Rust ports are guarded by the Rust tooling checks.

The former standalone pilot cases #3723 (shared-device draft retention), #3866
(Docs startup recovery) and #4137 (Office save receipt scope) were migrated to
Rust regression ports and are no longer npm- or CI-selected JavaScript entries.
`scripts/botcheck/offline-replacements.tsv` records every reviewed
`retired-with-replacement` row as
`former_path`, `replacement_file`, `replacement_test`, `owner`, `disposition`.
The check fails if a replacement file or `fn` marker is missing, a duplicate
former path appears, a retired-with-replacement row has no replacement, or CI
no longer runs the `ui-tests-batch-*.rs` binaries. The report exposes the
derived retired replacement count and paths. The restored JS sources in
`03_retired.tsv` are kept only as references to their compiled Rust ports.
Browser behavior stays a separate UAT claim.

The Settings worker loads the shipped modules, fixtures and test code into a
bounded QuickJS context. `src/settings/comparison.json` records the 48 legacy
assertion names, pass/fail exit statuses and the old-versus-Rust invocation
comparison; tests also run a redirected-endpoint fixture and an incorrect
request-body fixture without exposing diagnostics. The shared UI worker handles
read-only suite fixtures and rejects unsupported APIs. Each selection runs in a
fresh process with a deadline. Neither engine is a security boundary for
arbitrary code. Run only reviewed repository inputs. Live layout and actual
Vault storage require separate evidence.

## Remaining runtime dependencies

`botcheck inventory` prints path, line, category and a fingerprint for each
static match. It checks regular tracked and unignored new files, including
workflows, installers, generated templates and embedded commands. It cannot
prove what a dynamically constructed command or third-party binary will do.
Python source inside `botmodels/` is allowed. Node dependencies there still
count.

`botcheck guard runtimes` rejects additional occurrences beyond the committed
per-path, per-signature counts. Generate a candidate with
`botcheck inventory --json` outside the checkout and review the diff before
lowering `runtime-baseline.json`. Never regenerate it blindly in CI. Some
matches, such as CommonJS exports in browser libraries, need manual review.
`botcheck guard --strict` ignores the baseline and requires both the pending
inventory and runtime findings to be empty.

## Other binaries

Use `cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features FEATURE --bin NAME -- ARGUMENTS` from the repository root.

| Feature | Binaries |
| --- | --- |
| tools | `check-app-manifest`, `check-project-csv-contract`, `offline-payload`, `check-botmodels-tests` |
| audit | `a11y-perf-gate` |

`check-botmodels-tests --self-test` validates the reviewed 13-file/103-definition
BotModels offline CPU profile, its failure/optional-dependency report behavior,
and both CI manifests. The normal `--profile cpu --group all --json` mode runs
pytest over `botmodels/tests/test_*.py` with a bounded time/RSS budget and
sanitized counts only; prepare the pinned test environment with
`bash botmodels/scripts/prepare_test_env.sh`.

The audit still invokes Lighthouse through npm and needs a real browser.
The site tools and their tests live in [BotBook](https://github.com/generalbots/botbook/tree/main/tools). The loopback-only desktop
server has its own dependency-free manifest under `static-server/`.
