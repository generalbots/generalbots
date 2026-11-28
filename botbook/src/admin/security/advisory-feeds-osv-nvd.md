# OSV, VEX and NVD advisory sync

Generate and validate the machine-readable security feeds from the one canonical advisory source, and hand the CVE payload to a human publisher.

*Admin guide · advisory feed runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Publishing a security advisory | Source bundle present, scripts runnable offline | `generate`, then `check`, then `emit-submission` | One-to-one ID parity, self-test clean | Discard generated output; restore the source commit |

## When to use

Use this runbook after an advisory is accepted into `botlib/src/security/advisory/data/advisories.json` and the CSAF, OSV and VEX surfaces must be regenerated from it.

## Before you start

- The generators are `scripts/security/csaf_sync.py` and `scripts/security/osv_sync.py`; both render from the same canonical source, so a hand-edited feed is always wrong.
- Outputs are `security/osv/` (records plus `index.json`) and `security/vex/` (statements plus `index.json`); `check` proves one-to-one ID parity.
- NVD/CVE submission is a documented handoff: `emit-submission` writes a payload for a human or CI to post. It does not publish by itself.
- Run everything from the repository root with the system Python standard library; no network is needed to generate or check.

## Steps

```bash
# 1. Regenerate the CSAF records from the canonical advisory source.
python3 scripts/security/csaf_sync.py generate

# 2. Regenerate the OSV records and OpenVEX statements.
python3 scripts/security/osv_sync.py generate

# 3. Prove the two feeds agree with the source.
python3 scripts/security/csaf_sync.py check
python3 scripts/security/osv_sync.py check

# 4. Write the CVE submission payload to a staging directory (no publish).
python3 scripts/security/osv_sync.py emit-submission --out /tmp/osv-queue

# 5. Exercise the checker itself before trusting a clean result.
python3 scripts/security/osv_sync.py --self-test
```

## Verify

| Check | Command | Pass condition |
|---|---|---|
| CSAF parity | `python3 scripts/security/csaf_sync.py check` | exit `0` |
| OSV/VEX parity | `python3 scripts/security/osv_sync.py check` | exit `0` |
| Checker health | `python3 scripts/security/osv_sync.py --self-test` | exit `0` |
| Submission staged | `ls /tmp/osv-queue` | payload present, nothing posted |

## Roll back

🔴 Discard the generated directories and restore them from the source commit; never hand-edit a generated record. If a payload was already posted, follow [incident response](./incident-response.md) and the [publication boundary](./forum-advisory-boundary.md) for correction authority.

## Related

- [Immutable bulletin mirrors](./immutable-bulletin-mirrors.md)
- [Signed offline advisory bundle](./offline-advisory-bundle.md)
- [Advisory subscriptions](./advisory-subscriptions.md)
- [CVE issuance strategy](./cve-issuance-strategy.md)
- [Incident response](./incident-response.md)
