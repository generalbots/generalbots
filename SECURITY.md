# Security Policy

General Bots is MIT-licensed software that runs multi-tenant bots, LLM tools and
office-document pipelines.

This file states **what must be done and how often**. It deliberately records no
credential values, credential provenance, host addresses, internal paths or scan
history: those belong in the private operator record, not in a public
repository. The continuous work is done by `.github/workflows/security.yml`,
`deny.toml`, `.gitleaks.toml`, `scripts/osv_allowlist.txt` and Dependabot; this
file is the policy they enforce.

---

## Reporting a Vulnerability

Open a private security advisory on GitHub, or write to
**security@generalbots.org**. Do not open a public issue for an unpatched
vulnerability. We aim to acknowledge within three business days.

Include the affected component, a reproduction and the observed impact. Do not
test against customer tenants or third-party hosts; tests against our own
infrastructure follow the rules of engagement in the internal tracker.

## Third-Party Runtime Components

The services botserver provisions on first boot — PostgreSQL, Valkey, OtterIO and
`oc`, Qdrant, Vault, Zitadel, Caddy, Stalwart, LiveKit, llama.cpp — are
pinned in `botserver/3rdparty.toml` by `version`, `url` and `sha256`. That file
is a security boundary: it decides which binaries a user's machine downloads and
then executes. It applies to the server and to the desktop edition alike.

- ✅ **Update a pin as soon as upstream ships a security release**, without
  waiting for a feature reason to touch the file. Review the file monthly and on
  every upstream CVE that names one of these components.
- ✅ Change `url` and `sha256` together, and recompute the checksum from the
  artifact you actually downloaded (`sha256sum <file>`); a checksum carried over
  from a previous release silently disables the verification the provisioner
  performs.
- ✅ Read the upstream release notes before bumping, and record any residual or
  accepted risk in this file — the same way the `accelerate` entry below does —
  instead of leaving it undocumented.
- ✅ Prefer the smallest surface that fixes the issue: bump the component, keep
  the URL on the vendor's own release page, and keep the pinned release
  immutable.
- ❌ Never point a component at `latest`, a branch, or an unpinned URL. A
  floating tag makes the build unreproducible and unreviewable.
- ❌ Never bypass a checksum mismatch. The provisioner aborts on mismatch by
  design; fix the pin, do not work around it.

Desktop components resolved from a cache directory follow the same rule: an
archive is accepted only when its `sha256` matches the manifest.

Advisory review 2026-11-09: Vault 2.2.1 (pinned) postdates and covers
HCSEC-2026-43 / CVE-2026-89322 (ACL deny bypass, fixed in 2.1.2) and
HCSEC-2026-41; Caddy 2.11.9 covers CVE-2026-27590 (RCE, fixed in 2.11.1).
No action required for either; re-verify at the next cadence review or on any
new bulletin naming a pinned component.

---

## Supported Versions

Security fixes land on `main` and are deployed from there. There is no
long-term-support branch; the desktop line receives the same fixes through
`main` merges. The desktop build ships the same Rust workspace, so a Rust
advisory applies to both.

---

## Automated Gates (continuous)

`.github/workflows/security.yml` runs on every push to `main`, every pull
request, daily at 04:41 UTC and on demand. No job compiles the workspace; the
tools are pinned static binaries verified against a checked-in SHA-256, so a
compromised release asset cannot silently become code we run.

The weekly cadence job `.github/workflows/security-cadence.yml` (mirrored in
`.forgejo/workflows/security-cadence.yml`) runs `cargo audit` 0.23.0 against
the same pinned RustSec advisory database and accepted-risk ignore set on
Mondays at 05:23 UTC and on demand. That closes the weekly `cargo audit`
instruction even when the authoring host has no Rust toolchain.

| Job | Tool | Blocks on |
|-----|------|-----------|
| `supply-chain` | cargo-deny | vulnerability, yanked crate, license, source |
| `osv` | osv-scanner | any advisory outside `scripts/osv_allowlist.txt` |
| `secrets` | gitleaks | any credential hit in the full history |
| `python` | pip-audit | vulnerability in an exact `botmodels` pin |
| `cargo-audit` (weekly, `security-cadence.yml`) | cargo-audit | vulnerability in `Cargo.lock` outside `deny.toml` ignores |
| `sbom` | syft | — (SPDX inventory artifact, 90 days) |
| `workflow-lint` | actionlint + pinning/checksum scripts | unpinned `uses:`, `pull_request_target`, syntax, an unhashed runtime component |
| `headers` | curl | the six IMP-09 headers on the public origin (advisory) |

Run the same checks locally:

```bash
cargo deny --all-features check advisories bans licenses sources
osv-scanner scan source --lockfile Cargo.lock --format json --output-file /tmp/osv.json
python3 scripts/check_osv_allowlist.py --report /tmp/osv.json
gitleaks git --config .gitleaks.toml --redact --log-opts="--all"
python3 scripts/check_workflow_pinning.py
python3 scripts/check_component_checksums.py
```

### CodeQL (security scanning)

Code scanning is produced by the checked-in workflow `.github/workflows/codeql.yml`
(`workflow_dispatch` and version tags only, never per push). GitHub's default
setup is disabled at the repository level (#2000); that file is the only
producer, so two things must stay in it:

- `concurrency: {group: codeql-${{ github.ref }}, cancel-in-progress: true}`
  — `scripts/check_workflow_pinning.py` fails any workflow that runs
  `github/codeql-action/init|analyze` without it.
- `config-file: ./.github/codeql/codeql-config.yml`, which excludes
  `3rdparty/**`. Rust extraction of the whole tree measured 74 minutes
  (4,890 files) and pushed the job past its ceiling before a single query ran
  (run 42628140996); the vendored crates are triaged upstream and cannot be
  patched here.

**Alert streams are not continuous across #2000.** The new workflow reports
under `.github/workflows/codeql.yml:analyze/language:<lang>`, while alerts
raised by the retired default setup live in `/language:<lang>`. GitHub never
re-evaluates the old stream, so those alerts stay `open` even after the code is
fixed. Remedy: fix the source, re-scan with
`gh workflow run codeql.yml --ref main`, then dismiss the orphaned alert as
`mitigated` with the fix commit and the scan id in the comment (worked example:
3006-3011, fixed in `042801e8e`, re-scanned by run `42669575221`).

`CodeQL - Code Quality` (path `dynamic/github-code-quality/codeql`) is a
separate product and runs independently; do not disable it while working on the
security scan.

---

## Security Maintenance Cadence

A policy file alone is not enough: security is the recurring execution of the
actions below. Automation covers the daily and weekly rows; a named operator
owns the monthly, quarterly and annual rows.

| When | Action | Evidence |
|------|--------|----------|
| **Every push / daily** | Security workflow runs (advisories, OSV, secrets, SBOM, workflow pinning, headers). A red gate blocks the merge. | Actions run + Security tab |
| **Weekly** | Triage and merge Dependabot PRs (Cargo, Actions, pip, npm). Read new OSV/advisory entries; accept or fix each. The weekly `security-cadence.yml` job runs `cargo audit`. | Merged PRs, updated `deny.toml`/allowlist, cargo-audit run |
| **Monthly** | Apply OS security updates to every host and container; reboot where a kernel/library update requires it. Review open CodeQL and Dependabot alerts. Re-check the production baseline below. | Patch log, alert counts, baseline output |
| **Quarterly** | Credential review: rotate what can be rotated, verify the rest at the provider, remove unused accounts/keys/tokens. Review Vault policies, identity-provider users and SSH authorized keys. Restore drill for the secrets store and database backup. | Rotation entries, access list, restore test |
| **Annually** | Review this policy, the residual-risk register and the accepted advisory dates. Re-run an authorized external assessment of the public estate. | Updated file + assessment report |
| **Every release** | Build through CI, verify the artifact checksum, keep the SBOM, deploy the same commit that passed the gates. | Release manifest |

If a gate fails, fixing it is the priority; do not merge around it. If a
provider-side rotation is required, the operator performs it first, then updates
Vault, then restarts the consuming service.

---

## Credential Hygiene

- **Never commit a credential.** Documentation and examples always use
  placeholders; real values live only in Vault.
- **Storage:** service credentials live in Vault by service path; per-bot model,
  channel and integration keys live under the bot's Vault path. Operator-only
  material (unseal shares, recovery keys) stays outside the repository with
  mode `0600`.
- **Rotation:** rotate on operator change, suspected exposure, provider
  requirement, or the quarterly review — whichever comes first. Rotate at the
  provider first, then update Vault, then restart the consumer.
- **Verification:** after rotating, prove the old value is dead at the provider
  and the new value works through the real consumer.
- **History rewrite is not a fix.** It breaks every clone and does not remove
  caches, forks or provider logs. Rotate instead and keep history for audit.

Current credential classes and their rotation action:

| Class | Storage | Action |
|-------|---------|--------|
| Vault unseal shares | operator-only, `0600` | `vault operator rekey`, then prove a seal/unseal cycle before destroying the old shares |
| Identity-provider admin/service tokens and client secrets | Vault | rotate in the provider, update consumers, verify the old value is rejected |
| Cloud provider API keys (GCP, Azure) | Vault | revoke the old key, issue a new one, store it in Vault; decommission unused services |
| Messaging channel tokens (WhatsApp, mail) | per-bot Vault | revoke at the provider, issue a new token, verify the webhook/send path |
| Database, cache, object storage | Vault | rotate the password, update the service and the pool, verify health |

---

## Dependency Policy

- `Cargo.lock` is tracked for application crates; library crates do not track it.
- `cargo-deny` audits the union of every shipping feature graph; a
  graph-specific advisory still fails because the union includes it.
- Licenses: MIT project policy. AGPL is acceptable only for bundled binaries
  whose notices are recorded; no GPL-family crate may be linked.
- SBOM: produced in CI and kept as an artifact; never committed.
- Two office-document crates are **vendored** under `3rdparty/` (`docx-rs`,
  `umya-spreadsheet`) as path dependencies. They are unmodified upstream
  sources except for raising their `zip` requirement to 9.x and, in
  `umya-spreadsheet`, adapting one `ZipFile::name()` call to the zip-9
  `Result` return. This keeps a single patched zip in the graph. The vendored
  copies are removed as soon as a stable upstream release accepts zip ≥ 9; the
  removal condition is recorded in each vendored `Cargo.toml`.
- Vendored frontend assets are local (no CDN) and inventoried in the security
  review. An unreferenced library is removed, not kept "just in case".
- Desktop installer payloads are hashed against `botserver/3rdparty.toml`
  before unpacking, on both download paths (local install and the wizard/
  container provisioning). A mismatch aborts the install. A component without a
  pinned hash logs a warning and must be listed in
  `scripts/component_checksums_allowlist.txt`; `GB_REQUIRE_CHECKSUMS=1` makes a
  missing hash fatal, and CI fails on any unacknowledged gap
  (`scripts/check_component_checksums.py`).
- **Build-input provenance.** Every binary CI fetches is verified before it is
  executed or bundled: the six security tools (cargo-deny, osv-scanner,
  gitleaks, syft, actionlint, pip-audit) have literal SHA-256 pins, the vendored
  drive binaries and the BotModels pythonbox are checked against the checksum
  asset published in the same release, and — since the #2001 self-review — so
  are mdBook (literal digest in `ci.yml`) and the relocatable CPython
  interpreter (`SHA256SUMS` from the same python-build-standalone release; a
  missing entry aborts the build). Those two were the last unverified downloads
  in the pipeline.
- **Release signing and provenance.** Product release publishing
  (`release.yml`) first verifies the assembled bytes against `TESTED.json`,
  `MANIFEST.json`, `SHA256SUMS`, the tag, commit and CI run. After publication,
  `.github/workflows/release-provenance.yml` downloads and re-verifies those
  bytes, adds the source SBOM and SLSA v1.0 provenance statement, signs every
  asset listed in `MANIFEST.json` plus `MANIFEST.json`, `SHA256SUMS`, the source
  SBOM and the SLSA provenance with keyless `cosign sign-blob` (GitHub OIDC),
  and uploads the trust material only after verification passes. If the final
  verification step disagrees, it returns the release to draft; an earlier
  failure aborts without trust material. `TESTED.json` records only the
  first-run Linux installer and its alias, and the build-stage
  `sbom.cyclonedx.json` and `provenance.json` are bound by signed `SHA256SUMS`
  rather than per-file cosign bundles. This is artifact signing, not native
  platform signing: Windows Authenticode, Apple notarization and Linux package
  signatures are separate and not applied here. Mobile builds are published in a
  separate `<version>-mobile` pre-release (Android debug-signed, iOS unsigned)
  with `SHA256SUMS-mobile` and are not covered by the product release
  signatures; missing evidence leaves the corresponding claim unverified. The
  per-asset evidence record, state vocabulary and verification commands are in
  `botbook/src/09-security/signed-releases-provenance.md`; its synthetic
  fixtures under `security/assurance/fixtures/` are checked offline by
  `ops-tools release_evidence` without a release download or cosign operation.
  Remaining gaps are tracked in residual risk below.


### Accepted residual risk

Every acceptance carries a reason, a reachability argument and a review date.
The same IDs are mirrored in `deny.toml`, `scripts/osv_allowlist*.txt` and
`scripts/advisory_waivers.toml` so a new
advisory still fails the gate.

| Advisory family | Component | Why accepted | Review |
|-----------------|-----------|--------------|--------|
| glib iterator unsoundness (RUSTSEC-2024-0429) + proc-macro-error (RUSTSEC-2024-0370) | glib/proc-macro-error via Tauri GTK 0.18 on Linux desktop | Desktop-only; no server runtime exposure. Upstream: gtk-rs resumed and gtk 0.19 exists (glib 0.22); removed when Tauri 2.x bumps to gtk 0.19. Tracked in #2553. | 2027-11-06 |
| Unmaintained build-time crates | proc-macro-error, ttf-parser, smartstring, zvariant, zbus_names, zvariant_derive | Build-time macros, Unicode tables, font metrics or the desktop D-Bus stack; no attacker-reachable runtime sink identified. | 2027-11-06 |
| Unmaintained date/time crates (RUSTSEC-2026-0543, RUSTSEC-2026-0555) | chrono, chrono-tz | Used across the workspace for date arithmetic and IANA timezone data. Unmaintained advisory only — no vulnerability, so no exploit path; migration to jiff/time is a separate project. Tracked in #2553. | 2027-11-19 |
| accelerate | Python model tooling | No patched release for the sharded-checkpoint path traversal; only operator-run local tooling, not exposed to end users. | 2027-11-06 |
| css-what 7.0.0 selector parser/serializer advisories (GHSA-2xp8-p559-r942, GHSA-4x64-245j-54h4, GHSA-9j36-46c5-8qff) | `botbook/site` docs build (`svgo` → `css-select` → `css-what`) | Build-only dependency; selectors come from repo-controlled static SVG assets, never untrusted runtime input. Fixed in css-what 8.1.0, not yet reachable through `svgo` 4.1.0 (`css-select` `^6.0.0` → `css-what` `^7.0.0`). | 2027-12-22 |
| domutils 3.2.2 parser traversal advisories (GHSA-42h4-gpjh-8xhf, GHSA-5pwf-qwq7-cwxj, GHSA-f3vc-4w2g-4762, GHSA-pvqx-4ghw-x6gp, GHSA-qx47-vpjg-465w, GHSA-67qx-9g9r-35qr) | `botbook/site` docs build (`svgo` → `css-select` → `domutils`) | Build-only dependency; markup comes from repo-controlled static assets, never untrusted runtime input. Fixed in domutils 4.1.0, not yet reachable through `svgo` 4.1.0 (`css-select` 6.0.0 → `domutils` `^3.2.2`). | 2027-12-22 |
| Pillow ImageMath hardware-exception crash (CVE-2026-137940 / GHSA-rr9w-vmjp-9cg9) | `botmodels` vision/OCR | No fixed Pillow release exists (13.0.0 is latest and `last_affected`). `botmodels` uses `Image.open`/`convert` and OCR paths but never calls `ImageMath` divide/modulo on mode-I images. | 2027-12-22 |
| Unmaintained Windows cache port | Redis-x64-3.0.504 (microsoftarchive) | Desktop-edition Windows payload only; unmaintained upstream, digest now pinned fail-closed in the release build. Replace with a maintained cache strategy or drop before shipping Windows broadly. | 2027-05-09 |
| Unsigned release artifacts | Native OS packages/installers, build-stage metadata without per-file signatures and mobile `<version>-mobile` assets; product release files have post-publish Sigstore signatures | Product release assets listed in `MANIFEST.json`, `MANIFEST.json`, `SHA256SUMS`, the source SBOM and SLSA provenance are signed keyless by `release-provenance.yml`; its final verification step returns the release to draft on mismatch. Build-stage `sbom.cyclonedx.json` and `provenance.json` are covered only through signed `SHA256SUMS`; `TESTED.json` covers only the first-run Linux installer and its alias. Native OS package signing and notarization (Windows Authenticode, Apple notarization, Linux package signatures) and mobile artifacts (Android debug-signed, iOS unsigned, separate pre-release) remain unsigned; `generalbots` carries its own payload digest (`--verify`), not a signature. Candidate fix: platform signing/notarization and signing mobile assets in their build workflow. | 2027-05-09 |
| Ecosystem single-owner crates | syn, quote, proc-macro2, serde (one human owner); ring; jsonwebtoken; reqwest; qdrant-client; zbus; smartstring; tauri (`tauri-bot` account) | crates.io-level concentration, not fixable per consumer: verified via the owners API on 2026-11-09 as part of the #2001 self-review. Mitigation is lockfile pinning, the cargo-deny/OSV gate on every push and dependency-bump PR review; monitor ownership changes at review. A `cargo vet` attestation pass is the candidate future gate. | 2027-05-09 |

Open upgrade clusters (each changes a public API and needs its own regression
pass):

| Cluster | Current | Removed when |
|---------|---------|--------------|
| GTK / Tauri desktop | glib 0.18 | GTK4 track lands |
| Python model tooling | accelerate 1.1.1 | a release carries the fix |

---

## Production Baseline

Re-check these on every monthly review and after any infrastructure change:

- [ ] Six IMP-09 headers present on the public origin.
- [ ] Unauthenticated protected APIs return `401`; no wildcard CORS.
- [ ] Database, cache, object storage, orchestrator and admin ports are not
      reachable from the internet.
- [ ] Secrets store unsealed, audit enabled, unseal material `0600`.
- [ ] Cache requires authentication; database host rules are least-privilege.
- [ ] Containers are not privileged; orchestrator and browser-debug sockets are
      reachable only by their client containers.
- [ ] Every OS package and service binary is on a supported, patched release.
- [ ] Authentication rate limits are active.
- [ ] TLS certificates and DNS records are current.
- [ ] Backups exist and a restore was tested this quarter.

The operator record (private) holds the host inventory, addresses, versions and
per-finding evidence; this repository holds only the policy and the code.

---

## Repository Configuration

- Every remote GitHub Action is pinned to a 40-character commit SHA with a
  version comment, enforced by `scripts/check_workflow_pinning.py`.
- `pull_request_target` is rejected outright.
- Dependabot opens grouped update PRs weekly for Cargo, GitHub Actions, pip and
  npm; security updates are not grouped so they can merge fast.
- `CODEOWNERS` routes security-sensitive paths (security modules, workflows,
  vendored assets, `deny.toml`, `.gitleaks.toml`, this file) to the security
  owners.
- Release artifacts are built by CI and verified by checksum before deploy.

Open repository action: require reviews and passing status checks on `main`,
disallow force-pushes, and enforce signed commits. This is a repository setting,
not code, and needs the maintainers' agreement because it changes the direct-push
workflow.

---

## Independent Review Invitation

The program behind this policy (issue #1717, closed with the supply-chain side
green) did **not** test: physical/social engineering, third-party SaaS
providers, customer tenants, destructive payloads, kernel-level exploits,
post-exploitation forensics, and supply-chain compromise of upstream
dependencies beyond version/advisory level (maintainer ownership,
release-pipeline integrity, typosquatting, transfer history).

Independent researchers and vendors are invited to review the public surface
with that lens in mind. The rules of engagement:

1. Read this file first; report through the private channel above, never in a
   public issue.
2. Findings are acknowledged within three business days and triaged against the
   `#1717` report and the residual-risk register in this file.
3. Reproduction artifacts stay private until a fix ships; a fix and its test
   land before any public write-up.
4. Informational findings (hardening suggestions, dependency hygiene) may be
   discussed publicly after acknowledgment.
5. Duplicates are closed against the existing report or the residual-risk row
   that already covers them, with a pointer to the row.

## Coverage Gaps

- Windows, macOS and alternate-architecture installer checksums must be filled
  before those installers ship.
- Active scanning (DAST) of production is a manual, scheduled exercise by
  design; it is not part of the push gate.
- The authoring host cannot run a full local `cargo check`; compile
  verification is the CI release build.
- Provider-side rotations require operator access and cannot run from CI; the
  quarterly review tracks them.


---

## Coordinated Disclosure (RFC 9116)

The canonical, machine-readable contact record is
[`.well-known/security.txt`](security/.well-known/security.txt) on
`generalbots.org`. The authoritative bulletin is `/security/`; the GitHub forum
is for discussion only and never publishes an advisory first.

### Scope

- **In scope:** this repository (botserver, botui, botapp, botlib and the
  `botserver/crates` workspace), the released Linux/Windows/macOS installers,
  and the first-boot provisioning flow.
- **Out of scope:** customer tenants and their data, third-party SaaS
  providers, physical/social engineering, and findings that require destructive
  payloads against production.

### Timeline

| Stage | Target |
|---|---|
| Acknowledgement | ≤ 3 business days |
| Triage and severity assignment | ≤ 10 business days |
| Fix and advisory draft | Before the embargo ends |
| Public disclosure | 90 days after acknowledgement, unless an extension is agreed in writing with the reporter |

Extensions are granted for fixes that need coordinated deployment across
government estates; record the new date in the advisory timeline. Reporters are
credited in the advisory and in the hall of fame. There is no paid reporting
programme: recognition is the only incentive.

### Encrypted reporting

The `Encryption` entry in `security.txt` names the key-publication URL. Before
the record is deployed, the security owner publishes one stable OpenPGP key at
that URL and records its fingerprint in this section; no key or fingerprint is
invented in the repository. A rotation keeps the old key valid for an
overlapping window and updates the fingerprint here at the same time, so a
report encrypted to either key stays readable. Until the key is published, use
the private GitHub advisory or the mailbox above.

### Bulletin feed

Structured advisories are published as CSAF 2.0 under `security/csaf/`, with a
`changes.csv` index, and mirrored as OSV under `security/osv/`. The editorial
rules and template live in `security/ADVISORY-TEMPLATE.md` and
`security/EDITORIAL-CHECKLIST.md`.
