#!/usr/bin/env python3
"""#3579 — every automated security exception has an owner, scope and expiry.

A suppression without an accountable person is an undocumented risk; one
without a scope can silence the wrong check; one without a date is permanent.
This gate validates every register that can silence an automated security
finding:

* dependency advisories — the OSV allowlists, the advisory waiver registers,
  the `[advisories].ignore` reasons in `deny.toml`, and the workflow's
  `pip-audit --ignore-vuln` IDs (which must have a matching waiver);
* security directives — the IMP-07 / IMP-08 exemption register;
* security headers — the IMP-09 allowlist.

Every entry must declare `scope`, `owner`, `category`, `reviewed`, `expires`,
`evidence` and `ticket`, plus a justification (public comment/reason or the
private register).  Dates are checked against `--today`, so the gate is
reproducible offline.

Usage
-----
    python3 scripts/check_security_exceptions.py
    python3 scripts/check_security_exceptions.py --today 2026-12-13
    python3 scripts/check_security_exceptions.py --upcoming-days 90
    python3 scripts/check_security_exceptions.py --report /tmp/exceptions.json
    python3 scripts/check_security_exceptions.py --self-test

Exit codes: 0 clean, 1 invalid/expired/unreviewed exception, 2 unreadable input.
"""

from __future__ import annotations

import argparse
import json
import sys
import tempfile
from datetime import date
from pathlib import Path

import security_exceptions as rules
import security_exception_registers as registers

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_PRIVATE = registers.PRIVATE_REGISTER


def _collect(
    root: Path,
    today: date,
    private: Path | None = None,
    max_review_age_days: int = 365,
    upcoming_days: int = 90,
):
    return registers.collect(
        root,
        today,
        private_path=private,
        max_review_age_days=max_review_age_days,
        upcoming_days=upcoming_days,
    )


def self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="gb-security-exceptions-") as tmp:
        root = Path(tmp)
        scripts = root / "scripts"
        policy = root / "security/policy"
        workflows = root / ".github/workflows"
        for directory in (scripts, policy, workflows):
            directory.mkdir(parents=True, exist_ok=True)

        def write(relative: str, body: str) -> None:
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(body, encoding="utf-8")

        def allowline(
            identifier: str = "RUSTSEC-2026-0001",
            scope: str = "osv-rust",
            reviewed: str = "2026-11-19",
            expires: str = "2027-11-19",
            decision: str = "",
            comment: str = "reachability reviewed",
            owner: str = "@security-team",
        ) -> str:
            tokens = [
                f"scope={scope}" if scope else "",
                f"owner={owner}" if owner else "",
                "category=unmaintained",
                f"reviewed={reviewed}" if reviewed else "",
                f"expires={expires}" if expires else "",
                "evidence=SECURITY.md",
                "ticket=https://github.com/generalbots/generalbots/issues/2553",
                f"decision={decision}" if decision else "",
            ]
            return (
                f"{identifier} {' '.join(token for token in tokens if token)}"
                f"  # {comment}\n"
            )

        def baseline() -> None:
            write("scripts/osv_allowlist.txt", allowline())
            write("scripts/osv_allowlist_npm.txt", "")
            write(
                "scripts/advisory_waivers.toml",
                '[[waiver]]\nid = "RUSTSEC-2026-0002"\npackage = "pkg"\n'
                'reason = "unmaintained, build time only"\n'
                'scope = "advisory-drafter"\nowner = "@security-team"\n'
                'category = "build-time-only"\nreviewed = "2026-11-19"\n'
                'expires = "2027-11-19"\n'
                'evidence = "SECURITY.md#accepted-residual-risk"\nticket = "#2553"\n'
                'approver = "@security-team"\n',
            )
            write(
                "security/policy/waivers.json",
                json.dumps(
                    {
                        "waivers": [
                            {
                                "advisory": "CVE-2026-0001",
                                "reason": "example only",
                                "scope": "advisory-drafter",
                                "category": "false-positive",
                                "reviewed": "2026-12-13",
                                "expires": "2027-11-19",
                                "evidence": "SECURITY.md#accepted-residual-risk",
                                "ticket": "#3579",
                                "approver": "security-owner",
                            }
                        ]
                    }
                ),
            )
            write(
                "deny.toml",
                '[advisories]\nignore = [{id = "RUSTSEC-2026-0003", reason = '
                '"unmaintained, build time only. scope=cargo-deny owner=@security-team '
                'category=unmaintained reviewed=2026-11-19 expires=2027-11-19 '
                'evidence=SECURITY.md#accepted-residual-risk '
                'ticket=https://github.com/generalbots/generalbots/issues/2553"}]\n',
            )
            write(
                "scripts/security_directives_exemptions.toml",
                'max_entries = 1\n\n[[exemption]]\n'
                'file = "botserver/src/gateway.rs"\ndirective = "csrf"\n'
                'reason = """Machine caller authenticated by header secret."""\n'
                'evidence = "fn validate_deploy_key"\n'
                'scope = "security-directives"\nowner = "@security-team"\n'
                'category = "compensating-control"\nreviewed = "2026-12-13"\n'
                'expires = "2027-12-13"\nticket = "#2031"\n'
                'routes = ["/deploy"]\n',
            )
            write(
                "scripts/security_headers_allowlist.txt",
                "botserver/src/listen_impl.rs # router arrives already layered; "
                "scope=security-headers owner=@security-team "
                "category=compensating-control reviewed=2026-12-13 "
                "expires=2027-12-13 evidence=run_axum_server::run_axum_server "
                "ticket=#1720\n",
            )
            write(".github/workflows/security.yml", "run: pip-audit\n")
            write(".forgejo/workflows/security.yml", "run: pip-audit\n")

        today = date.fromisoformat("2026-12-13")

        def errors_after(needle: str | None, label: str) -> None:
            records, errors, expiring, actions = _collect(root, today)
            if needle is None:
                if errors:
                    raise AssertionError(f"{label} should pass: {errors}")
                if not records:
                    raise AssertionError(f"{label} parsed no records")
                return
            if not any(needle in error for error in errors):
                raise AssertionError(f"{label} should fail with {needle!r}: {errors}")

        baseline()
        errors_after(None, "owned, scoped and dated exceptions")

        write("scripts/osv_allowlist.txt", allowline(owner=""))
        errors_after("missing owner=", "missing owner")

        write("scripts/osv_allowlist.txt", allowline(comment=""))
        errors_after("no justification", "missing justification")

        write("scripts/osv_allowlist.txt", allowline(scope=""))
        errors_after("missing scope=", "missing scope")

        write("scripts/osv_allowlist.txt", allowline(scope="osv-npm"))
        errors_after("applies only to its declared check", "wrong scope")

        write("scripts/osv_allowlist.txt", allowline(reviewed=""))
        errors_after("missing reviewed=", "missing review date")

        write("scripts/osv_allowlist.txt", allowline(reviewed="2020-01-01"))
        errors_after("review is stale", "stale review")

        write(
            "scripts/osv_allowlist.txt",
            allowline(expires="2026-12-12"),
        )
        _, expired_errors, _, expired_actions = _collect(root, today)
        if not any("expired on 2026-12-12" in error for error in expired_errors):
            raise AssertionError(f"expired exception should fail: {expired_errors}")
        if len(expired_actions) != 1:
            raise AssertionError("expired exception should raise one review action")

        write(
            "scripts/osv_allowlist.txt",
            allowline(expires="2027-01-01"),
        )
        _, upcoming_errors, upcoming_rows, _ = _collect(root, today)
        if upcoming_errors:
            raise AssertionError(f"upcoming exception should not fail: {upcoming_errors}")
        if len(upcoming_rows) != 1 or upcoming_rows[0].decision:
            raise AssertionError(f"upcoming row/decision wrong: {upcoming_rows}")

        write(
            "scripts/osv_allowlist.txt",
            allowline(expires="2027-01-01", decision="renew"),
        )
        _, renewed_errors, renewed_rows, _ = _collect(root, today)
        if renewed_errors or renewed_rows[0].decision != "renew":
            raise AssertionError("explicit renewal decision was not honoured")

        write(
            "scripts/osv_allowlist.txt",
            allowline(expires="2027-01-01", decision="remove"),
        )
        _, removal_errors, removal_rows, _ = _collect(root, today)
        if removal_errors or removal_rows[0].decision != "remove":
            raise AssertionError("explicit removal decision was not honoured")

        write(
            "scripts/osv_allowlist.txt",
            allowline(expires="2027-01-01", decision="maybe"),
        )
        errors_after("decision=maybe", "invalid renewal decision")

        # A private justification satisfies the gate and never leaks into the
        # public summary or report.
        write("scripts/osv_allowlist.txt", allowline(comment=""))
        write(
            "security/policy/security_exceptions_private.toml",
            '[[exception]]\ncheck = "osv-rust"\nid = "RUSTSEC-2026-0001"\n'
            'justification = "private-secret-justification"\n',
        )
        records, private_errors, expiring, actions = _collect(root, today)
        if private_errors:
            raise AssertionError(f"private justification should pass: {private_errors}")
        summary = rules.summary(records, private_errors, expiring, 90)
        rendered = json.dumps(rules.report(today, records, private_errors, expiring, actions, 90))
        if "private-secret-justification" in summary + rendered:
            raise AssertionError("private justification leaked into a public summary")

        # Removal test: deleting the only OSV entry makes the OSV gate refuse
        # the empty allowlist, so a suppressed finding cannot silently pass.
        baseline()
        write("scripts/osv_allowlist.txt", "")
        write(".github/workflows/security.yml", "run: pip-audit --ignore-vuln RUSTSEC-2026-0001\n")
        errors_after("no owned, dated waiver record", "workflow suppression without waiver")

        try:
            import check_osv_allowlist
        except ImportError as error:
            raise AssertionError(f"cannot import the OSV gate for the removal test: {error}")
        try:
            check_osv_allowlist.load_allowlist(root / "scripts/osv_allowlist.txt")
        except ValueError:
            pass
        else:
            raise AssertionError("empty OSV allowlist must fail closed after removal")

    print("check_security_exceptions: self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT, help="repository root")
    parser.add_argument("--today", default=None, help="ISO date used for expiry checks")
    parser.add_argument(
        "--private-register",
        type=Path,
        default=DEFAULT_PRIVATE,
        help=f"private justification register (default: {DEFAULT_PRIVATE})",
    )
    parser.add_argument(
        "--max-review-age-days",
        type=int,
        default=365,
        help="maximum age of the reviewed date (default: 365)",
    )
    parser.add_argument(
        "--upcoming-days",
        type=int,
        default=90,
        help="report exceptions expiring within this many days (default: 90)",
    )
    parser.add_argument(
        "--require-decisions",
        action="store_true",
        help="fail when an upcoming exception has no renew/remove decision",
    )
    parser.add_argument(
        "--report",
        type=Path,
        default=None,
        help="write the maintainer JSON report (counts, ids, review status)",
    )
    parser.add_argument("--verbose", action="store_true", help="print the upcoming table")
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
        records, errors, expiring, actions = _collect(
            args.root,
            today,
            private=args.private_register,
            max_review_age_days=args.max_review_age_days,
            upcoming_days=args.upcoming_days,
        )
    except OSError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    for action in actions:
        print(f"::error title=Expired security exception::{action.render()}", file=sys.stderr)
    for error in errors:
        if error not in {action.render() for action in actions}:
            print(f"::error::{error}", file=sys.stderr)
    if args.require_decisions:
        for entry in expiring:
            if not entry.decision:
                print(
                    "::error title=Missing renewal decision::"
                    f"{entry.check}: {entry.identifier} expires {entry.expires.isoformat()} "
                    "without decision=renew|remove",
                    file=sys.stderr,
                )
                errors.append("missing renewal decision")

    if args.report is not None:
        payload = rules.report(today, records, errors, expiring, actions, args.upcoming_days)
        try:
            args.report.parent.mkdir(parents=True, exist_ok=True)
            args.report.write_text(
                json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8"
            )
        except OSError as error:
            print(f"error: cannot write {args.report}: {error}", file=sys.stderr)
            return 2

    if args.verbose:
        for entry in expiring:
            decision = entry.decision or "undecided"
            print(
                f"upcoming: {entry.check}: {entry.identifier} expires "
                f"{entry.expires.isoformat()} ({entry.days_left} days, {decision})"
            )

    print(rules.summary(records, errors, expiring, args.upcoming_days))
    if errors:
        print(
            f"\n{len(errors)} invalid security exception(s); every suppression "
            "needs a scope, owner, justification, review date and future expiry",
            file=sys.stderr,
        )
        return 1
    print(
        f"ok: {len(records)} exception(s) have a scope, owner, justification and "
        f"future expiry as of {today.isoformat()}; {len(expiring)} expiring soon"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
