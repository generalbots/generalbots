# Security Auditing 🟡 BETA

An audit is evidence, not a checklist of scanners. This page names the checks
the repository actually runs and the evidence each produces. The Ops edition's
**Compliance and audit** chapter owns the control mapping.

## The gates

| Gate | Evidence |
|---|---|
| `cargo-deny` against a pinned advisory database | dependency/licence decision, reproducible per run |
| OSV enrichment | advisory coverage for the Rust graph |
| full-history secret scan | no credential in the current tree or history |
| `pip-audit` | BotModels' Python dependencies |
| SPDX SBOM | the component and package inventory shipped with a release |
| `scripts/check_component_checksums.py` | every binary and GGUF matches the digest in `3rdparty.toml` |
| `scripts/check_third_party_licenses.py` | each component names its licence and source |
| workflow pinning | every GitHub Action is pinned to a commit SHA |

A new advisory fails the security workflow unless it is accepted with a date in
`deny.toml`. `ops-tools verify_release_artifact` binds the staged bytes to
`TESTED.json`, `MANIFEST.json`, `SHA256SUMS` and the release identity;
`ops-tools release_supply_chain verify` checks the manifest assets, SBOM
ecosystem coverage and provenance subjects/commit/run fields, and
`release-provenance.yml` signs the product release assets listed in
`MANIFEST.json` plus `MANIFEST.json`, `SHA256SUMS`, the source SBOM and SLSA
provenance keyless. Its final verification step fails closed and returns the
release to draft when the chain disagrees. Native OS package signatures and the
separate mobile pre-release are not covered by those cosign bundles; see
[`signed-releases-provenance.md`](../09-security/signed-releases-provenance.md)
for the per-asset evidence record, limitations and verification commands.
`ops-tools release_evidence --fixtures-dir security/assurance/fixtures`
validates the committed synthetic records and packaging declarations offline;
it does not perform link availability checks or invoke cosign.

## What the platform does not do

- **Encryption at rest** — no TDE, no LUKS mapping, no SSE/KMS registration in
  the shipped image. Encrypt the volume and the backups at the storage layer.
- **Automated backups** — backup is the operator's script, verified by a
  restore drill; see [Backup and recovery](./backup-recovery.md).
- **A SIEM** — proxy, database, directory and application logs are produced;
  aggregating and retaining them is the operator's job.
- **Forced MFA** — the directory supports TOTP and SSO; nothing forces
  enrolment.

## Field-level encryption

Exactly five surfaces are encrypted in the application: message history,
session content, attendance content, external Drive content and personal
memory. The key material lives in `secret/gbo/encryption`; a restore that does
not include it cannot read those columns.

## Secrets and rotation

Service credentials live in Vault/OpenBao under `secret/gbo/*`; `.env` holds
only `VAULT_*`. `botserver rotate-secret <component>` rotates one service
(`tables`, `drive`, `cache`, `email`, `directory`, `encryption`, `jwt`);
`rotate-secrets --all` is the incident path and prints the manual updates it
cannot perform. Rotate a leaked credential first, then investigate.

## Reporting a vulnerability

Do not open a public issue with a working exploit. Send the report privately
and include the affected version/commit, the reproduction and the impact. A
leaked credential that grants tenant-data access is SEV1: rotate first, then
notify.

## See also

- [Component reference](./component-reference.md) — pins, digests, platform variants
- [Backup and recovery](./backup-recovery.md) — restore evidence
- [Troubleshooting](./troubleshooting.md) — service and migration failures
