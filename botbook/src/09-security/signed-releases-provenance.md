# Signed Releases, SBOM and SLSA Provenance 🟡 BETA

Verify a published release by checksum and provenance before installing it; a download alone is not evidence.

*Admin guide · release verification runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Installing a release, auditing the supply chain | Release assets and the matching checksum file | Download, compare SHA-256, check provenance | Every asset matches its published digest | Keep the prior binary and restore it |

## When to use

Use this runbook before replacing an installed binary or desktop package with a downloaded release.

## Before you start

- Release assets are published with checksum files such as `SHA256SUMS-linux`; the release workflow is `.github/workflows/release.yml` and provenance is produced by `.github/workflows/release-provenance.yml`.
- `scripts/release_supply_chain.py` and `scripts/check_supply_chain_gates.py` check that the release pipeline keeps the required evidence; `scripts/check_component_checksums.py` verifies pinned third-party archives.
- Component versions and their SHA-256 digests come from `botserver/3rdparty.toml`; the product version comes from the root `Cargo.toml`.
- Never run a release binary before the checksum comparison passes.

## Steps

```bash
# 1. Download the asset and its checksum file from the same release.
#    Use the release page URL, not an unversioned "latest" redirect you
#    cannot attribute to a commit.

# 2. Verify every published checksum in one pass.
sha256sum -c SHA256SUMS-linux

# 3. Check the supply-chain gates and component checksums in the source tree.
python3 scripts/check_supply_chain_gates.py
python3 scripts/check_component_checksums.py

# 4. Only after all checks pass, install the asset through the documented
#    update path (replace-file, package manager or installer).
```

## Verify

| Check | Command | Pass condition |
|---|---|---|
| Checksums | `sha256sum -c SHA256SUMS-linux` | every listed asset `OK` |
| Supply-chain gates | `python3 scripts/check_supply_chain_gates.py` | exit `0` |
| Component pins | `python3 scripts/check_component_checksums.py` | exit `0` |
| Version | asset name vs root `Cargo.toml` | same version, no stale badge |
| Provenance | release provenance asset | present for that release |

## Roll back

🔴 Restore the previous binary or package from the recorded rollback copy and re-run the table. A checksum mismatch is never bypassed: discard the download and report it through [incident response](./incident-response.md).

## Related

- [Signed offline advisory bundle](./offline-advisory-bundle.md)
- [Deploy and rollback runbook](../10-configuration-deployment/operations/runbook-deploy-rollback.md)
- [Immutable bulletin mirrors](./immutable-bulletin-mirrors.md)
- [Security features](./security-features.md)
