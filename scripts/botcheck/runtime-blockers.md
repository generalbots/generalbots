# Runtime migration blockers (#4175)

This file records the remaining non-BotModels runtime dependencies that are
still visible in the reviewed tree. A blocker is not an exemption: each row
names the feature that must keep working and the condition for retiring the
legacy path.

| Area | Remaining dependency | Why it is still present | Retire when |
| --- | --- | --- | --- |
| Accessibility gate | `lighthouse@13` fetched with `npx` by `src/bin/a11y_perf_gate/browser.rs` | The `.github/scripts/a11y_perf_gate.mjs` port is complete and removed, including thresholds, CDP discovery and rendered-main checks, but Lighthouse has no verified native distribution in this repository. | A pinned, checksum-verified native audit tool replaces Lighthouse or a supported non-npm distribution with equivalent accessibility/performance gates is staged. |
| BotBook site | `botbook/site` Astro/Pagefind package manifests, lockfile and npm build step | Rust `prepare-content`, `fix-routes` and `verify-site` cover preparation, routes and validation; the static generator and search indexer are not yet native. | A Rust/native site generator and search indexer reproduce the route list, links, search results and deep links, then the npm manifests and CI steps can be removed. |
| Agent CLIs | npm global installs in `botagent/src/claude/login.rs`, `codex/login.rs`, `antigravity/login.rs` and `vm/bootstrap.rs` | No verified native distribution is bundled for these vendor CLIs; disabling them silently is not allowed. | Vendor-native artifacts or native integrations provide the same login, PTY and update behavior. |
| Agent VM images | Python 3/pip and Node/npm installed and invoked by `scripts/build_vm_image.sh`, `botagent/src/vm/bootstrap.rs` and `botdeployment/src/gateway_runtime.rs` | Image profiles still install document/data helpers and vendor CLIs; gateway deployment selects these runtimes for generated projects. | Native image profiles and generated-project runtimes cover document, data and browser profiles without those package installs. |
| Skills and starters | `botskills/research/last30days/scripts/lib/vendor/bird-search` JS and `bottemplates/apps/{node,python}-starter` plus AI workflow manifests | These shipped examples still describe Node/Python apps; existing user projects must not be rewritten automatically. | Working native or browser-only starters replace them and an explicit user-project migration/handoff is documented. |
| BotModels | Python under `botmodels/` only | Python is intentionally confined to the separately installable model service; CPU/offline profile verification remains tracked by #4168. | #4168 closure evidence proves the model service is optional and isolated. |

The pre-tool-use hook no longer appears here: `hooks/pre-tool-use.sh` now wraps
the Rust `pre-tool-use` botcheck binary, with self-tests and fail-closed behavior
when the binary and Cargo are absent.
