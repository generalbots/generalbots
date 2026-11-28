# Immutable Bulletin Mirrors and Always-Available Hosting

Publish the signed advisory bulletin to independent mirrors so a single host failure cannot remove the authoritative record.

*Admin guide · mirror runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Publishing a bulletin, rehearsing break-glass | Mirror directories and signing key available | Build, mirror, verify parity | Every file matches SHA-256 | Restore the previous mirror pointer |

## When to use

Use this runbook after an advisory is published and before readers are pointed at a mirror, or when the primary host is unavailable and a mirror must serve the bulletin.

## Before you start

- `scripts/bulletin_mirror.py` stages the mirror; `scripts/security/verify_mirror.py <mirror-dir>` checks every source file against its copy by SHA-256.
- The signed offline bundle is built with `scripts/security/build_offline_bundle.py`; its `verify` and `check-parity` modes make no network calls.
- A mirror is immutable for a given advisory revision. A correction is a new revision with a new manifest, not an in-place edit.
- Publication authority is defined in [incident response](./incident-response.md); a forum post is never a mirror source.

## Steps

```bash
# 1. Stage the bulletin mirror from the checked-in sources.
python3 scripts/bulletin_mirror.py

# 2. Prove byte-for-byte parity with the source tree.
python3 scripts/security/verify_mirror.py <mirror-dir>

# 3. Build the signed offline bundle for air-gapped readers.
python3 scripts/security/build_offline_bundle.py build \
  --feed-dir /path/to/feed --static-dir security/offline \
  --template security/offline/index.template.html --out /tmp/bundle \
  --source-commit <40-hex-sha>

# 4. Verify it offline, with the signature required.
python3 scripts/security/build_offline_bundle.py verify --bundle /tmp/bundle \
  --expected-revision <sha> --require-signature \
  --verify-command 'gpg --verify {sig} {file}'
```

## Verify

| Check | Command | Pass condition |
|---|---|---|
| Mirror parity | `python3 scripts/security/verify_mirror.py <mirror-dir>` | every file and digest matches |
| Bundle integrity | `build_offline_bundle.py verify` | exit `0` with signature required |
| Bundle parity | `build_offline_bundle.py check-parity` | feed snapshot matches the bundle |
| Independence | read the bulletin from the mirror while the primary is stopped | page renders with the correct title |
| Authority | publication record | signed by the authorised publisher |

## Roll back

🔴 Point readers back to the primary host and restore the previous mirror manifest from version control. Do not delete a signed advisory; issue a correction revision through [incident response](./incident-response.md).

## Related

- [Signed offline advisory bundle](./offline-advisory-bundle.md)
- [Incident response](./incident-response.md)
- [Forum vs. authoritative advisory channel](./forum-advisory-boundary.md)
- [Advisory subscriptions](./advisory-subscriptions.md)
