# Forum vs. Authoritative Advisory Channel 🟡 BETA

Publish security facts only through the signed bulletin; treat forum posts as discussion, never as an authoritative advisory.

*Admin guide · publication authority runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| A claim appears in a forum, a draft or a mirror | Advisory source and mirror scripts present | Draft, validate, mirror, check | Published IDs match the source | Unpublish the mirror entry and correct the source |

## When to use

Use this runbook when someone reports a vulnerability in a forum, when a draft advisory is ready, or when a forum claim conflicts with the published bulletin.

## Before you start

- The canonical advisory source is `botlib/src/security/advisory/data/advisories.json`; drafts are rendered with `scripts/advisory_draft_render.py` and checked with `scripts/validate_advisory.py`.
- `scripts/published_advisories.txt` records what is published. The mirror is checked with `scripts/bulletin_mirror.py` and `scripts/security/verify_mirror.py`.
- A forum category description and pinned post must point to the authoritative channel; moderation does not create advisory authority.

## Steps

```bash
# 1. Validate the draft advisory before any publication step.
python3 scripts/validate_advisory.py security/advisories/<GBSA-ID>.md

# 2. Render the draft from the canonical source.
python3 scripts/advisory_draft_render.py

# 3. Mirror the published set, then prove byte-for-byte parity.
python3 scripts/bulletin_mirror.py
python3 scripts/security/verify_mirror.py <mirror-dir>

# 4. Confirm the forum category points readers to the bulletin, and move a
#    conflicting claim to the authoritative thread instead of editing history.
```

## Verify

| Check | Command | Pass condition |
|---|---|---|
| Draft | `python3 scripts/validate_advisory.py <file>` | exit `0` |
| Published set | `scripts/published_advisories.txt` | ID present only after publication |
| Mirror | `python3 scripts/security/verify_mirror.py <mirror-dir>` | every file and SHA-256 matches |
| Forum pointer | category description / pinned post | names the authoritative channel |

## Roll back

🔴 Remove the mirror entry and restore `published_advisories.txt` from version control, then correct the canonical advisory. A published-but-wrong fact is handled by [incident response](./incident-response.md) and [publication authority](./incident-response.md), not by a forum edit.

## Related

- [Incident response](./incident-response.md)
- [Immutable bulletin mirrors](./immutable-bulletin-mirrors.md)
- [Signed offline advisory bundle](./offline-advisory-bundle.md)
- [OSV, VEX and NVD advisory sync](./advisory-feeds-osv-nvd.md)
