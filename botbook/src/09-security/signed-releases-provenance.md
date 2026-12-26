# Signed Releases, SBOM and SLSA Provenance 🟡 BETA

A product release (`vMAJOR.MINOR.PATCH`) carries a verifiable software identity
only for the assets in `MANIFEST.json` and only after release supply-chain
verification completes. Build/publish (`.github/workflows/release.yml`) first
verifies the exact assembled bytes against `TESTED.json`, `MANIFEST.json`, the
tag, commit, ref, repository and CI run, then publishes the product release.
The `Release supply chain` workflow
(`.github/workflows/release-provenance.yml`) runs on `release: published`,
downloads and re-verifies those bytes, generates the source SBOM and SLSA v1.0
provenance statement, signs every manifest asset plus `MANIFEST.json`,
`SHA256SUMS`, the source SBOM and the SLSA provenance with keyless
Sigstore/cosign, and only then uploads the trust material. If the final
verification step disagrees, it returns the release to draft; an earlier
failure aborts before trust material is attached, so the release has no trust
material and is not verified.

Mobile artifacts are built and published separately in a
`<version>-mobile` pre-release (unsigned iOS IPA, debug-signed Android APK/AAB,
`SHA256SUMS-mobile`); they are not in the product release `MANIFEST.json`, have
no product release cosign bundles or SLSA provenance, and need their own
evidence record. Other independently distributed editions or component releases
likewise do not inherit the product release's evidence.

## What is published next to the assets

Two inventories are produced at different stages and answer different
questions:

| Stage | File | Purpose |
|------|------|---------|
| Build/publish (`release.yml`) | `MANIFEST.json` | Every packaged release asset present at manifest assembly, including `TESTED.json`, per-platform checksum files and platform assets, with its SHA-256 and byte size, plus release, commit, ref, CI run id and target metadata. Build-stage `sbom.cyclonedx.json` and `provenance.json` are generated after it and are not manifest subjects. |
| Build/publish (`release.yml`) | `TESTED.json` | The exact versioned Linux installer the release job unpacked and provisioned, its SHA-256, the source commit and CI run, plus the stable Linux tarball alias. The publish gate refuses to promote bytes that do not match it; it is not a tested-build record for non-Linux or other assets. |
| Build/publish (`release.yml`) | `SHA256SUMS` | One command check of the packaged release (`sha256sum -c SHA256SUMS`), covering every manifest asset and the build-stage `sbom.cyclonedx.json` and `provenance.json` appended after manifest assembly; the per-platform `SHA256SUMS-*` files stay attached as manifest assets. `SHA256SUMS` itself has a cosign bundle. |
| Build/publish (`release.yml`) | `sbom.cyclonedx.json` | CycloneDX inventory of the packaged release directory (`syft dir:dist`), generated after `MANIFEST.json`. It is covered by signed `SHA256SUMS` but receives no separate `.sig`/`.pem`/`.bundle`. |
| Build/publish (`release.yml`) | `provenance.json` | Build-stage provenance listing the packaged manifest subjects at the release commit, generated after `MANIFEST.json`. It is covered by signed `SHA256SUMS` but receives no separate `.sig`/`.pem`/`.bundle`; it is not the verification-stage SLSA statement. |
| Verification (`release-provenance.yml`) | `sbom-source.cdx.json` | CycloneDX source SBOM covering Rust (`pkg:cargo/`), JavaScript (`pkg:npm/`) and Python (`pkg:pypi/`) dependencies, including the vendored trees. |
| Verification (`release-provenance.yml`) | `provenance.slsa.json` | in-toto Statement v1 with an SLSA v1.0 predicate: source repository, exact commit, tag, workflow, builder id and CI run invocation id. |
| Verification (`release-provenance.yml`) | `<file>.sig`, `<file>.pem`, `<file>.bundle` | Detached signature, keyless signing certificate and Sigstore bundle for every asset listed in `MANIFEST.json`, plus `MANIFEST.json`, `SHA256SUMS`, `sbom-source.cdx.json` and `provenance.slsa.json`. Build-stage `sbom.cyclonedx.json` and `provenance.json` are not in this sidecar set. |

Signing is **keyless**: cosign obtains a short-lived certificate from the
GitHub Actions OIDC identity of the workflow. There is no signing key, token
or certificate stored in this repository and no CDN-hosted key material.

Checksum match, tested-build match, artifact signature, provenance, SBOM and
native platform signing are independent claims. A checksum proves byte
identity only; it does not prove that an artifact signature, provenance
statement or OS-level package signature exists. Missing required evidence
leaves that claim unverified rather than transferring evidence from another
asset, release or edition. An asset without a manifest entry and without an
explicit signing entry has no cosign bundle even if its checksum appears in
`SHA256SUMS`.

## Fail closed

Before anything is published, `scripts/verify_release_artifact.py` binds the
staged bytes to `TESTED.json`, the tag, commit, ref, repository and CI run, and
checks that `MANIFEST.json`, `SHA256SUMS` and the staged bytes agree; a
mismatch aborts the publish. After publication the same gate re-checks the
downloaded bytes before any signature is created.

The verification workflow then checks the checksums, the manifest, the SBOM
ecosystem coverage, the provenance subjects/commit/run fields and every cosign
signature. Its final verification step fails closed: on any mismatch it runs
the release back to draft (unpublishes it) and exits non-zero. A failure in an
earlier step (download, re-verification, SBOM/provenance generation or signing)
also exits non-zero but has not yet attached trust material, so the release
remains without signatures, source SBOM or SLSA provenance. A workflow
definition, a file name or a link check is not execution evidence; treat a
release as verified only when the verifier run for the exact release, commit
and asset digests completed successfully and the trust material is attached.

Rollback is promotion of bytes that were already verified once. The same gate
accepts the earlier `MANIFEST.json`, `SHA256SUMS` and `TESTED.json` only while
the bytes still match; a rebuilt artifact cannot inherit the previous approval
because its SHA-256 and `TESTED.json` record diverge. For rollback, select the
evidence record and trust material for the exact earlier product channel, tag,
commit, build run and asset digest being installed; do not reuse the current
candidate's record or verification run. The same evidence record schema can
describe an earlier rollback candidate.

## Per-asset evidence states

Record evidence per product channel, release tag, source commit, build run,
verifier run identity and asset digest. The record also carries platform,
architecture and the expected asset set. Checksum, tested-build match, artifact
signature, provenance, SBOM and native platform signing are separate fields;
one asset's result never transfers to a sibling asset, another digest, commit,
release or edition. Use the same state vocabulary in policy, operator checks
and a release summary:

| State | Meaning |
|-------|---------|
| `verified` | The required check ran and passed for this exact asset digest, commit and release channel. |
| `failed` | The check ran and failed; do not publish or promote that claim. |
| `pending` | The check is expected but has no completed result for this release, such as an attached asset whose verification has not finished. |
| `unavailable` | The evidence cannot be obtained or an expected output was not produced; record the reason rather than treating it as verified. |
| `out_of_scope` | The evidence class or output is explicitly excluded for this channel or asset by product policy or design, with a stated reason. |

A workflow definition, file name or link is not execution evidence. A checksum
only supports the checksum claim; a passing sibling asset does not complete the
set. A checksums-only fixture reports `checksum: verified` and leaves
`tested_build`, `artifact_signature`, `provenance`, `sbom` and
`native_platform_signing` `pending` or `unavailable` with reasons; it cannot
claim that signatures or provenance were verified.

Optional mobile output absent because product policy does not dispatch the
mobile build (for example `MOBILE_SERVER_URL` is unset) is `out_of_scope` with
that reason. Once a mobile build is expected and dispatched, missing output is
not `out_of_scope`: record `unavailable` (not produced, with reason),
`pending` or `failed` from the actual job result.

## Release evidence record (v1.0)

`security/assurance/release-evidence.schema.json` defines the versioned record
and `security/assurance/release-evidence.example.json` is a synthetic partial
example. A record contains:

- `schema`: `generalbots.release-evidence/1.0`.
- Identity keys: `channel` (`product`, `mobile` or `other`), `release_tag`,
  `source_commit`, `repository`, `ref`, `build_run` and `verifier_run`.
- `expected_assets`: name, platform, architecture and whether each asset is
  required.
- `assets`: name, platform, architecture, whether produced, SHA-256 when
  produced, and a `checks` object with independent `checksum`, `tested_build`,
  `artifact_signature`, `provenance`, `sbom` and `native_platform_signing`
  entries. Every check has `state`, `reason` and an optional `reference`.

The schema and example are synthetic and prove no release. A real record is
derived from actual workflow job results and references only sanitized,
redacted metadata or opaque restricted references; it never embeds raw logs,
tokens or tenant data.

### Offline fixture validation

The existing offline verifier exposes a release evidence fixture gate:

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- release_evidence --self-test
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- release_evidence --fixtures-dir security/assurance/fixtures
```

It validates each record against the schema vocabulary, rejects claims whose
reference is the wrong stage or another asset (for example a sibling `.bundle`,
build-stage `provenance.json` instead of `provenance.slsa.json`, or build-stage
`sbom.cyclonedx.json` instead of `sbom-source.cdx.json`), checks
optional mobile absence against required missing output, and checks that the
asset names and stages in the example, fixtures, schema and operator guide
match the declarations in `release.yml`, `release-provenance.yml` and
`mobile-artifacts.yml`. It also verifies that evidence for another channel,
release tag, commit, build run or asset digest cannot be selected for this
record. Link availability checks and cosign signature verification stay
separate: this gate neither fetches release links nor invokes cosign.

| Fixture | Case | Expected summary |
|---------|------|------------------|
| `security/assurance/release-evidence.example.json` | Partial product record with pending sibling | `partial` |
| `security/assurance/fixtures/release-evidence.checksums-only.json` | Checksums only | `partial`, verified claims `checksum` only |
| `security/assurance/fixtures/release-evidence.partial-pending-sibling.json` | Verified sibling and pending MSI | `partial`, MSI pending |
| `security/assurance/fixtures/release-evidence.unsigned-native.json` | Unsigned `.deb` with verified artifact bundle | `complete`, signature `verified` and native signing `unavailable` |
| `security/assurance/fixtures/release-evidence.mobile-absent-by-policy.json` | Optional mobile output absent by product policy | `complete`, mobile checks `out_of_scope` |
| `security/assurance/fixtures/release-evidence.mobile-expected-missing.json` | Mobile channel expected IPA never produced | `partial`, checksum `unavailable` |
| `security/assurance/fixtures/release-evidence.failed-signature.json` | Failed signature verification | `failed` |
| `security/assurance/fixtures/release-evidence.rollback-earlier.json` | Complete earlier rollback candidate | `complete`, same schema and vocabulary |

The sanitized fixture output is committed at
`security/assurance/release-evidence.fixture-output.txt`; it is synthetic and
records no production release, signing operation or CI permission change.

## Sample release summary

These rows are synthetic examples that use the same states and fields as the
record. They are not verification results for a published release.

| Case | Channel / release | Asset and evidence | Decision |
|------|-------------------|--------------------|----------|
| Complete | product `v7.2.2`, commit/run match | Every expected asset: checksum, tested-build (where `TESTED.json` covers it), artifact signature, provenance and SBOM verified or explicitly `out_of_scope` with reason; native signing recorded separately. | Release claims verified for the exact digests; no missing required evidence. |
| Checksums only | product fixture | Checksum `verified`; tested-build, artifact signature, provenance, SBOM and native signing `pending`/`unavailable` with reasons. | Reports checksum only; signatures and provenance unverified. |
| Partial | product `v7.2.2` | Asset A verified; sibling Asset B checksum verified, artifact signature `pending` because verification has not finished; unsigned `.deb` keeps artifact signature `verified` and native signing `unavailable`. | Not complete; Asset B remains pending and never borrows Asset A's result. |
| Failed | product `v7.2.2` | Any required check `failed`, for example a signature mismatch. | Do not publish or promote; final verification returns the release to draft. |
| Rollback | earlier product release fixture, old commit/run/digest | Complete record from the earlier release, same schema and vocabulary. | Use the earlier record and bytes for rollback; keep it distinct from `v7.2.2`; a rebuilt digest cannot inherit it. |
| Mobile absent by policy | product release with `MOBILE_SERVER_URL` unset | Mobile output `out_of_scope` with reason "not dispatched by product policy". | Not a failed verification; mobile has no product cosign claim. |
| Expected mobile missing | mobile channel after dispatch | Expected APK/AAB/IPA not produced: `unavailable`/`failed`/`pending` with the actual job result reason. | Not `out_of_scope`; mobile record incomplete. |

## Native platform signing and mobile outputs

The cosign bundle is an artifact signature, not an OS package signature. The
Windows jobs in `release.yml` and `gblite-release.yml` add Authenticode
signatures with SHA-256 digests and RFC 3161 timestamps to every published
Windows installer and executable, and fail closed when the signing certificate
is unavailable or any signature does not verify. The workflow does not add
Apple Developer ID signatures/notarization to macOS artifacts, or distribution
package signatures to `.deb`/`.rpm` packages. Treat those statuses separately
from the checksum, tested-build record and Sigstore provenance. An unsigned
native package with a verified artifact bundle keeps two distinct statuses:
`artifact_signature: verified` and `native_platform_signing: unavailable`, or
`out_of_scope` only when policy explicitly excludes it, with the reason. The
self-extracting `generalbots` also checks its internal payload digest with
`--verify`; that digest is not a signature.

## Windows Authenticode signing

Windows releases require the repository secrets `WINDOWS_CERT` (base64-encoded
PFX/P12 code-signing certificate and private key) and `WINDOWS_CERT_PASSWORD`.
No private key is committed to the repository. The build workflows reject a
missing or invalid secret before starting the long build, so a tag cannot
publish an unsigned installer.

The pipeline uses three scripts:

- `scripts/windows-import-signing-cert.ps1` validates the PFX, imports it into
  the ephemeral runner's `CurrentUser\My` store, checks private-key, Code
  Signing EKU, validity window and subject, completes in-run PFX cleanup, and
  writes the Tauri `bundle.windows` signing config with the certificate
  thumbprint, SHA-256 digest algorithm and HTTPS RFC 3161 timestamp URL.
- `scripts/windows-sign-artifacts.ps1` signs the final installers and
  executables with `signtool.exe` (`/fd SHA256 /sha1 <thumbprint> /tr <url>
  /td SHA256`) after they are built, then checks each result.
- `scripts/windows-verify-authenticode.ps1` runs `Get-AuthenticodeSignature`
  on every published Windows artifact, requires `Status : Valid`, the expected
  signer thumbprint and a timestamp countersignature, and writes
  `WINDOWS-AUTHENTICODE-EVIDENCE.json` with the SHA-256 and signer/timestamp
  fields for each artifact. The evidence file is published with the release
  and covered by the checksum/manifest chain.

**Ownership, rotation and recovery.** The release manager owns the certificate
and both repository secrets; the security lead approves issuance, rotation and
revocation. Keep the private key in the CA/HSM or signing service's secure
store and export only the release PFX for the secret update. Rotate before the
certificate's `NotAfter` date (or immediately on suspected compromise): issue
the replacement from the CA (or SignPath/open-source signing route), update
`WINDOWS_CERT` and `WINDOWS_CERT_PASSWORD` atomically, run a release
verification to confirm the new thumbprint in the evidence file, then revoke
the old certificate. If the certificate is lost, expired or unavailable, the
release fails closed: do not bypass signing. Restore the key from its secure
backup or issue a replacement, update both secrets, and re-run the release.
Rotate the PFX password whenever the secret is restored or replaced and never
paste certificate material into an issue, log or commit.

`TESTED.json` covers only the first-run Linux installer and its stable alias,
so other assets must not be marked as tested-build matched. Build-stage
`sbom.cyclonedx.json` and `provenance.json` have no per-file cosign bundle;
verify their checksums with `sha256sum -c SHA256SUMS` and authenticate
`SHA256SUMS` with its cosign bundle.

Android artifacts are debug-signed and iOS artifacts are unsigned. When
`MOBILE_SERVER_URL` is unset the mobile build is not dispatched, so mobile
output is out of scope for that release rather than a failed verification.
When a mobile pre-release exists, verify its `SHA256SUMS-mobile` and inspect
the platform signing state independently; that checksum file has no cosign
bundle or SLSA provenance and does not inherit the product release's claims.

## Externally provided components

The Drive helper binaries are not built from this repository. `otterio` and
the `oc` archive are upstream release assets fetched from the internal,
pinned `drive-bin-v4` release. `release.yml` verifies each download against
`SHA256SUMS-drive-bin` before it enters `dist/`; the same bytes then appear in
`MANIFEST.json`, `SHA256SUMS`, the signed assets and the release provenance
subject list. Their upstream source revision and digests are recorded by the
`drive-bin-v4` workflow and release, while the product release record proves
that the packaged copy is the verified copy.


## Verification commands (operators)

Download the release assets into an empty directory, install
[cosign](https://github.com/sigstore/cosign/releases) and run:

```sh
sha256sum -c SHA256SUMS && for f in MANIFEST.json SHA256SUMS $(python3 -c 'import json; print(" ".join(sorted(json.load(open("MANIFEST.json", encoding="utf-8"))["assets"])))') sbom-source.cdx.json provenance.slsa.json; do cosign verify-blob --bundle "$f.bundle" --certificate-oidc-issuer https://token.actions.githubusercontent.com --certificate-identity-regexp '^https://github.com/generalbots/generalbots/\.github/workflows/release-provenance\.yml@refs/tags/.*$' "$f" || exit 1; done && echo VERIFIED
```

`VERIFIED` means every file listed by `SHA256SUMS` matches its published
checksum, including build-stage `sbom.cyclonedx.json` and `provenance.json`,
**and** each manifest asset, `MANIFEST.json`, `SHA256SUMS`, the source SBOM and
the SLSA provenance file carries a signature issued to the release-provenance
workflow by GitHub's OIDC provider. The build-stage files are bound by signed
`SHA256SUMS` but have no separate cosign bundle. The regexp pins the exact
workflow that is allowed to sign our assets; change the owner/repository only
for a fork you control. The command does not verify macOS or Linux native OS
package signatures (see above); verify Windows Authenticode with
`Get-AuthenticodeSignature` (or inspect the published
`WINDOWS-AUTHENTICODE-EVIDENCE.json`), and check a mobile `<version>-mobile`
pre-release separately with `sha256sum -c SHA256SUMS-mobile` plus an
independent platform signing inspection.

To inspect the software identity, run:

```sh
python3 -c 'import json; m=json.load(open("MANIFEST.json", encoding="utf-8")); p=json.load(open("provenance.slsa.json", encoding="utf-8")); print("manifest:", m["release"], m["commit"], m["run_id"]); print("provenance:", p["predicate"]["buildDefinition"]["externalParameters"]["source"]["commit"], p["predicate"]["buildDefinition"]["externalParameters"]["run_id"], p["predicate"]["runDetails"]["metadata"]["invocationId"])'
```

Confirm the manifest release, commit and run match the release you selected,
the provenance commit and run match the manifest, and the provenance subjects
cover the exact asset digests in `MANIFEST.json`.

## Downloads

- Latest SBOM:
  [sbom-source.cdx.json](https://github.com/generalbots/generalbots/releases/latest/download/sbom-source.cdx.json)
- Latest provenance:
  [provenance.slsa.json](https://github.com/generalbots/generalbots/releases/latest/download/provenance.slsa.json)
- Combined checksums:
  [SHA256SUMS](https://github.com/generalbots/generalbots/releases/latest/download/SHA256SUMS)

## Reproducing locally

The offline helper has no third-party dependencies:

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- release_supply_chain --self-test
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- release_supply_chain verify --dir <directory-with-release-assets>
```

It exits non-zero on any mismatch and prints each violation with `::error::`.
The helper checks manifest assets, checksums, sidecar presence, SBOM ecosystem
coverage and provenance fields; it does not replace the cosign signature
verification loop above.
