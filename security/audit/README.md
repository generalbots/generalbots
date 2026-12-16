# Dependency audit coverage inventory (#4164)

This directory makes the packaged-dependency audit surface reviewable **by
input and by product**. It records which tracked manifests, lockfiles,
requirements files and packaging profiles exist, who owns each one, which
blocking gate consumes it, and how weekly updates are meant to arrive.

It is deliberately not an advisory list: advisory identifiers, affected
versions, reachability arguments and incident notes stay in the established
private process (`deny.toml`, `scripts/osv_allowlist*.txt`, `SECURITY.md` and
the advisory tree). The generated coverage report is sanitized and contains
only counts, owners and policy decisions.

## Files

| Path | Purpose |
|---|---|
| `dependency-inventory.json` | Reviewed input, product, owner, audit-policy and update-policy inventory. |
| `dependency-inventory.schema.json` | JSON Schema (2020-12) for the inventory. |
| `coverage-report.schema.json` | JSON Schema for the sanitized coverage summary emitted by the checker. |
| `coverage-report.example.json` | Sanitized example summary (subset of dispositions) for the schema; generated output carries all inputs. |
| `../../scripts/botcheck/src/bin/check-dependency-audit.rs` | Offline Rust checker: inventory, standalone manifests, wheelhouse/profile and workflow input reconciliation, report writer, self-test. |
| `../../scripts/botcheck/src/bin/check-supply-chain-gates.rs` | Existing GitHub/Forgejo parity gate, extended to compare normalized scanner arguments across both hosts and both advisory-draft workflows. |
| `../../scripts/botcheck/src/audit_inputs.rs` | Shared shell-argument normalizer: ignores comments, joins line continuations, and compares actual argument multisets regardless of argument order. |

## Reviewed snapshot

At revision `0ab7e8e9e0f1657e3f42f82ef148f78257259bfc` (2026-12-16):

- **30 reviewed inputs** plus **2 approved fixture-only manifests** counted
  separately (example `.gbai` workflow metadata in `bottemplates/bots/ai/`).
- By ecosystem (reviewed only): cargo **15**, npm **9**, pip **6**.
- By purpose (reviewed only): runtime **6**, optional **2**, build **8**,
  template **5**, test **2**, vendored **7**. The test-only
  `botmodels/requirements-test.txt` profile (#4168) has an explicit excluded
  disposition; it never enters the shipped pythonbox or wheelhouse.
- Workspace members under the root `Cargo.toml` are grouped under `Cargo.lock`
  rather than counted as separate products. Standalone workspaces are listed
  separately: `desktop/windows/incus-wsl`, `scripts/botcheck`,
  `scripts/botcheck/static-server`; detached/standalone contexts
  `botdevice`, `fuzz`, `3rdparty/*` and the templates/skills sources each have
  an explicit disposition.
- The Windows helper currently has **no external dependencies**; if either it
  or `scripts/botcheck/static-server` gains its first external dependency, the
  dependency-profile check fails closed until the inventory is reviewed.

### Packaged Python profiles

| Profile | Requirements file | Default | Notes |
|---|---|---|---|
| `base` | `botmodels/requirements.txt` | yes | Whole-file `pip-audit` semantics from #2675 (no `==` grep, no `--no-deps`/`--disable-pip`). |
| `barcode` | `botmodels/requirements-barcode.txt` | no | Optional extra selected by `install.sh` only when `libzbar` is present or `--with barcode`; still part of the offline wheelhouse CPU tier and explicitly audited. |
| `jupyter` | `botmodels/requirements-jupyter.txt` | no | Optional notebook extra; single source copied into **both** Linux and Windows pythonbox bundles; not part of the offline wheelhouse. |

`botmodels/scripts/wheelhouse.py` is the checked-in packaging definition for
the CPU tier. The checker verifies that its `REQUIREMENTS` tuple matches the
declared `["base", "barcode"]` profile, keeps `jupyter` out of the default
wheelhouse, and (when a `wheelhouse-manifest.json` is supplied with
`--wheelhouse-manifest`) compares the resolved platform/wheel inventory with
the declared profile, including Linux/Windows platform tags and the CPU-only
no-CUDA invariant. Base installations and the existing vendored-JS checksum
manifest (`botui/ui/suite/js/vendor/vendored-js.toml`) are unchanged.

### Audit/update policy model

- `audit_policy` lists the blocking gates that must consume the input:
  `cargo-deny`, `osv-rust`, `osv-npm`, `pip-audit`. An empty list is allowed
  only for a deliberately excluded input and requires `rationale` +
  `review_reference` + `owner`.
- `update_policy: dependabot` requires a matching `(package-ecosystem,
  directory)` entry in `.github/dependabot.yml`; every Dependabot cargo/npm/pip
  entry must be claimed by at least one inventory input. The docs npm input is
  explicitly owned at `/botbook/site`; the nested botui vendor lockfile has its
  own npm entry; the checker tool lockfiles are owned at `/scripts/botcheck`.
- `update_policy: excluded` requires a rationale, owner and review reference.
  No blanket ignores are introduced and the offline inventory check never
  installs dependencies or accesses the network.
- Existing exception review (`check-security-exceptions`, dated allowlists,
  `deny.toml`) is untouched.

## Workflow input reconciliation

Both security workflows (GitHub + Forgejo) and both advisory-draft workflows
are parsed by the shared normalizer. For every `osv-scanner` invocation the
actual repeated `--lockfile` argument list is compared with the reviewed
inventory; for every `pip-audit` invocation the repeated `--requirement`
argument list is compared. Consequences:

- Removing a path from **one** host or from **one draft workflow** fails and
  names that workflow and the missing path, even when the tool command still
  appears on both hosts.
- Argument reordering and backslash line wrapping preserve equality.
- A comment containing a path cannot satisfy the check because shell comments
  are stripped before tokenization.
- Duplicate or extra arguments are detected because comparison uses the
  actual argument multiset, not substring search.
- Host-specific SARIF/artifact/reporting steps and existing fail conditions are
  preserved.

The reviewed input sets are: OSV Rust `Cargo.lock`; OSV npm
`botui/package-lock.json`, `botui/ui/suite/js/vendor/package-lock.json`,
`botbook/site/package-lock.json`; Python `botmodels/requirements.txt`,
`botmodels/requirements-barcode.txt`, `botmodels/requirements-jupyter.txt`.

## Running the offline check

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin check-dependency-audit -- \
  --report /tmp/dependency-audit-coverage.json

cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin check-supply-chain-gates
```

Both workflows run the self-test first in `workflow-lint`. The report contains
counts per ecosystem and purpose, fixture-only inputs separately, the reviewed
revision, missing owner decisions, profile declarations and sanitized
dispositions. Do not attach scanner output, advisory ids or affected versions
to the coverage summary; those stay in the established private process.
