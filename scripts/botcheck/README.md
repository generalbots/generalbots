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
`src/catalog.rs`. A test discovered on disk never becomes executable by
discovery alone. Remove its exact path from `pending.txt` after reviewing
the port. A new required case must have a runner. Keep legacy coverage active
while comparing results. The two Chat cases exercise source assertions only.
Their original DOM and rendering checks remain separate.

The Settings worker loads the shipped modules, fixtures and test code into a
bounded QuickJS context. The shared UI worker handles read-only suite fixtures
and rejects unsupported APIs. Each selection runs in a fresh process with a
deadline. Neither engine is a security boundary for arbitrary code. Run only
reviewed repository inputs. Live layout and actual Vault storage require
separate evidence.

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
| tools | `check-app-manifest`, `check-project-csv-contract`, `offline-payload` |
| site | `prepare-content`, `fix-routes`, `verify-site` |
| audit | `a11y-perf-gate` |

The audit still invokes Lighthouse through npm and needs a real browser.
BotBook still builds with Astro and Pagefind. The loopback-only desktop
server has its own dependency-free manifest under `static-server/`.
