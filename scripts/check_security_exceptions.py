#!/usr/bin/env python3
"""#3579 — every automated security exception has an owner and an expiry.

A suppression without an accountable person is an undocumented risk, and one
without a date is permanent. This gate checks every register that can silence
an automated finding:

* `scripts/osv_allowlist.txt` and `scripts/osv_allowlist_npm.txt` — the OSV
  advisory allowlists. Each entry must carry `owner=<alias>` and
  `expires=YYYY-MM-DD` before the trailing comment.
* `scripts/advisory_waivers.toml` — the drafter's waiver register
  (`approver` + `expires`).
* `security/policy/waivers.json` — the advisory waiver register
  (`approver` + `expires`).

Rules (all fail closed):

1. An exception must name an owner/approver (a team alias or role, never a
   credential).
2. It must carry an ISO expiry date.
3. The expiry must not be in the past. An expired exception is no longer a
   suppression: re-triage it, refresh the date, or delete the entry.
4. Duplicate advisory IDs in one allowlist are refused, because the first
   entry would silently win.

Dates are evaluated against the caller-supplied `--today` (default: the
system date) so the check is reproducible offline.

Usage
-----
    python3 scripts/check_security_exceptions.py
    python3 scripts/check_security_exceptions.py --today 2026-12-13
    python3 scripts/check_security_exceptions.py --self-test

Exit codes: 0 clean, 1 invalid/expired exception, 2 unreadable input.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
import tomllib
from dataclasses import dataclass
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OSV_ALLOWLISTS = (
    Path("scripts/osv_allowlist.txt"),
    Path("scripts/osv_allowlist_npm.txt"),
)
TOML_WAIVERS = Path("scripts/advisory_waivers.toml")
JSON_WAIVERS = Path("security/policy/waivers.json")
DENY_TOML = Path("deny.toml")
OWNER_TOKEN = re.compile(r"\bowner=([^\s,;]+)")
EXPIRES_TOKEN = re.compile(r"\bexpires=(\d{4}-\d{2}-\d{2})\b")
ISO_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
TOKEN = re.compile(r"^(?P<key>[a-z_]+)=(?P<value>\S+)$")


@dataclass(frozen=True)
class ExceptionRecord:
    source: str
    identifier: str
    owner: str
    expires: date
    reason: str


def parse_allowlist(path: Path) -> tuple[list[ExceptionRecord], list[str]]:
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    if not path.is_file():
        return [], [f"{path}: file is missing"]
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        identifier = parts[0]
        if identifier in seen:
            errors.append(f"{path}:{lineno}: duplicate advisory id {identifier}")
            continue
        seen.add(identifier)
        fields: dict[str, str] = {}
        for part in parts[1:]:
            match = TOKEN.match(part)
            if match:
                fields[match.group("key")] = match.group("value")
        owner = fields.get("owner", "")
        expires_raw = fields.get("expires", "")
        reason = raw.split("#", 1)[1].strip() if "#" in raw else ""
        if not owner:
            errors.append(f"{path}:{lineno}: {identifier} has no owner=<alias>")
        if not ISO_DATE.match(expires_raw):
            errors.append(
                f"{path}:{lineno}: {identifier} needs expires=YYYY-MM-DD"
            )
            continue
        try:
            expires = date.fromisoformat(expires_raw)
        except ValueError:
            errors.append(f"{path}:{lineno}: {identifier} has an invalid date {expires_raw}")
            continue
        records.append(
            ExceptionRecord(str(path), identifier, owner, expires, reason)
        )
    return records, errors


def parse_toml_waivers(path: Path) -> tuple[list[ExceptionRecord], list[str]]:
    if not path.is_file():
        return [], [f"{path}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{path}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(data.get("waiver") or [], start=1):
        identifier = str(raw.get("id") or "").strip()
        owner = str(raw.get("approver") or "").strip()
        expires_raw = str(raw.get("expires") or "").strip()
        reason = str(raw.get("reason") or "").strip()
        if not identifier:
            errors.append(f"{path}: waiver #{index} has no id")
            continue
        if not owner:
            errors.append(f"{path}: waiver {identifier} has no approver")
        if not ISO_DATE.match(expires_raw):
            errors.append(f"{path}: waiver {identifier} needs an ISO expires date")
            continue
        try:
            records.append(
                ExceptionRecord(
                    str(path), identifier, owner, date.fromisoformat(expires_raw), reason
                )
            )
        except ValueError:
            errors.append(f"{path}: waiver {identifier} has an invalid expires date")
    return records, errors


def parse_json_waivers(path: Path) -> tuple[list[ExceptionRecord], list[str]]:
    if not path.is_file():
        return [], [f"{path}: file is missing"]
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [], [f"{path}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(data.get("waivers") or [], start=1):
        identifier = str(raw.get("advisory") or "").strip()
        owner = str(raw.get("approver") or "").strip()
        expires_raw = str(raw.get("expires") or "").strip()
        reason = str(raw.get("reason") or "").strip()
        if not identifier:
            errors.append(f"{path}: waiver #{index} has no advisory id")
            continue
        if not owner:
            errors.append(f"{path}: waiver {identifier} has no approver")
        if not ISO_DATE.match(expires_raw):
            errors.append(f"{path}: waiver {identifier} needs an ISO expires date")
            continue
        try:
            records.append(
                ExceptionRecord(
                    str(path), identifier, owner, date.fromisoformat(expires_raw), reason
                )
            )
        except ValueError:
            errors.append(f"{path}: waiver {identifier} has an invalid expires date")
    return records, errors


def parse_deny_toml(path: Path) -> tuple[list[ExceptionRecord], list[str]]:
    """cargo-deny has no owner/expiry fields, so the reason carries the tokens.

    The blocking Rust gate is `[advisories].ignore` in `deny.toml`; a reason
    without `owner=`/`expires=` is the same undocumented, permanent exception
    the other registers refuse.
    """
    if not path.is_file():
        return [], [f"{path}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{path}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(
        (data.get("advisories") or {}).get("ignore") or [], start=1
    ):
        if not isinstance(raw, dict):
            errors.append(f"{path}: ignore #{index} is not a table")
            continue
        identifier = str(raw.get("id") or "").strip()
        reason = str(raw.get("reason") or "")
        if not identifier:
            errors.append(f"{path}: ignore #{index} has no id")
            continue
        owner_match = OWNER_TOKEN.search(reason)
        expires_match = EXPIRES_TOKEN.search(reason)
        if owner_match is None:
            errors.append(f"{path}: {identifier} reason has no owner=<alias>")
            continue
        if expires_match is None:
            errors.append(f"{path}: {identifier} reason needs expires=YYYY-MM-DD")
            continue
        try:
            records.append(
                ExceptionRecord(
                    str(path),
                    identifier,
                    owner_match.group(1),
                    date.fromisoformat(expires_match.group(1)),
                    reason,
                )
            )
        except ValueError:
            errors.append(f"{path}: {identifier} has an invalid expires date")
    return records, errors


def check(root: Path, today: date) -> tuple[list[ExceptionRecord], list[str]]:
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for relative in OSV_ALLOWLISTS:
        parsed, problems = parse_allowlist(root / relative)
        records.extend(parsed)
        errors.extend(problems)
    for relative, parser in (
        (TOML_WAIVERS, parse_toml_waivers),
        (JSON_WAIVERS, parse_json_waivers),
        (DENY_TOML, parse_deny_toml),
    ):
        parsed, problems = parser(root / relative)
        records.extend(parsed)
        errors.extend(problems)
    for record in records:
        if record.expires < today:
            errors.append(
                f"{record.source}: {record.identifier} expired on "
                f"{record.expires.isoformat()} (owner {record.owner}); "
                "re-triage, refresh or delete the exception"
            )
    return records, errors


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "scripts").mkdir()
        (root / "security/policy").mkdir(parents=True)

        def write(relative: str, body: str) -> None:
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(body, encoding="utf-8")

        deny = (
            '[advisories]\nignore = [{id = "RUSTSEC-2020-0001", reason = '
            '"unmaintained owner=@security-team expires=2027-01-01"}]\n'
        )

        def expect(label: str, body: str, needle: str | None, today: str = "2026-12-13") -> None:
            write("scripts/osv_allowlist.txt", body)
            write("scripts/osv_allowlist_npm.txt", "")
            write("deny.toml", deny)
            write(
                "scripts/advisory_waivers.toml",
                '[[waiver]]\nid = "RUSTSEC-2024-0001"\nreason = "r"\n'
                'approver = "@security-team"\nexpires = "2027-01-01"\n',
            )
            write(
                "security/policy/waivers.json",
                json.dumps(
                    {
                        "waivers": [
                            {
                                "package": "p",
                                "advisory": "CVE-2026-0001",
                                "approver": "security-owner",
                                "expires": "2027-01-01",
                                "reason": "r",
                            }
                        ]
                    }
                ),
            )
            records, errors = check(root, date.fromisoformat(today))
            if needle is None:
                if errors:
                    raise AssertionError(f"{label} should pass: {errors}")
                if not records:
                    raise AssertionError(f"{label} parsed no records")
            elif not any(needle in error for error in errors):
                raise AssertionError(f"{label} should fail with {needle!r}: {errors}")

        expect(
            "owned and dated entry",
            "RUSTSEC-2024-0001 owner=@security-team expires=2027-01-01  # reachability\n",
            None,
        )
        expect(
            "missing owner",
            "RUSTSEC-2024-0001 expires=2027-01-01\n",
            "has no owner",
        )
        expect(
            "missing expiry",
            "RUSTSEC-2024-0001 owner=@security-team\n",
            "needs expires",
        )
        expect(
            "expired entry",
            "RUSTSEC-2024-0001 owner=@security-team expires=2026-12-12\n",
            "expired on 2026-12-12",
        )
        expect(
            "duplicate id",
            "RUSTSEC-2024-0001 owner=@a expires=2027-01-01\n"
            "RUSTSEC-2024-0001 owner=@b expires=2027-01-01\n",
            "duplicate advisory id",
        )
        expect(
            "empty npm baseline still parses",
            "",
            None,
        )

        # deny.toml entries are checked through their free-text reason.
        write("deny.toml", '[advisories]\nignore = [{id = "RUSTSEC-2020-0002", reason = "unmaintained"}]\n')
        _, deny_errors = check(root, date.fromisoformat("2026-12-13"))
        if not any("reason has no owner" in error for error in deny_errors):
            raise AssertionError(f"deny ignore without owner should fail: {deny_errors}")
        write(
            "deny.toml",
            '[advisories]\nignore = [{id = "RUSTSEC-2020-0003", reason = '
            '"unmaintained owner=@security-team expires=2026-01-01"}]\n',
        )
        _, expired_errors = check(root, date.fromisoformat("2026-12-13"))
        if not any("expired on 2026-01-01" in error for error in expired_errors):
            raise AssertionError(f"expired deny ignore should fail: {expired_errors}")

    print("check_security_exceptions: self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT, help="repository root")
    parser.add_argument("--today", default=None, help="ISO date used for expiry checks")
    parser.add_argument("--self-test", action="store_true", help="prove the gate fails closed")
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    try:
        today = date.fromisoformat(args.today) if args.today else date.today()
    except ValueError:
        print(f"error: --today must be YYYY-MM-DD, got {args.today!r}", file=sys.stderr)
        return 2

    try:
        records, errors = check(args.root, today)
    except OSError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    for error in errors:
        print(f"::error::{error}", file=sys.stderr)
    if errors:
        print(
            f"{len(errors)} invalid security exception(s); every suppression needs an owner and a future expiry",
            file=sys.stderr,
        )
        return 1

    owners = sorted({record.owner for record in records})
    print(
        f"ok: {len(records)} security exception(s) owned by {', '.join(owners) or 'nobody'} "
        f"and not expired as of {today.isoformat()}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
