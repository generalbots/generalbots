"""Model and validators for automated security exceptions (#3579).

The repository silences automated security findings in several registers:

* dependency advisories — `scripts/osv_allowlist.txt`,
  `scripts/osv_allowlist_npm.txt`, the advisory waiver registers and the
  `[advisories].ignore` reasons in `deny.toml`;
* security directives — `scripts/security_directives_exemptions.toml`
  (IMP-07 rate limiting / IMP-08 CSRF);
* security headers — `scripts/security_headers_allowlist.txt` (IMP-09).

Every entry is an exception, so every entry must be auditable:

    scope=<check> owner=<alias> category=<reason category>
    reviewed=YYYY-MM-DD expires=YYYY-MM-DD
    evidence=<compensating control> ticket=<#issue|url>

`scope` is the check that may honour the exception.  A record in the Rust OSV
register that declares `scope=osv-npm` is refused: an exception is never
portable between checks.  The trailing comment (or the register's `reason`
field) is the public justification; a sensitive justification can live in the
private register (`security/policy/security_exceptions_private.toml`) and is
loaded on top of the public record but never printed.

The same rules apply to the workflow's `pip-audit --ignore-vuln` IDs: a
suppression in CI needs a matching waiver record, so it cannot drift away from
its owner and expiry.

Dates are evaluated against a caller-supplied `today`, so tests are
reproducible with a controllable clock.
"""

from __future__ import annotations

import json
import re
import tomllib
from dataclasses import dataclass, replace
from datetime import date
from pathlib import Path

ALLOWLISTS = (
    (Path("scripts/osv_allowlist.txt"), "osv-rust"),
    (Path("scripts/osv_allowlist_npm.txt"), "osv-npm"),
)
TOML_WAIVERS = (Path("scripts/advisory_waivers.toml"), "advisory-drafter")
JSON_WAIVERS = (Path("security/policy/waivers.json"), "advisory-drafter")
DENY_TOML = (Path("deny.toml"), "cargo-deny")
DIRECTIVES = (Path("scripts/security_directives_exemptions.toml"), "security-directives")
HEADERS = (Path("scripts/security_headers_allowlist.txt"), "security-headers")
WORKFLOWS = (
    Path(".github/workflows/security.yml"),
    Path(".forgejo/workflows/security.yml"),
)
PRIVATE_REGISTER = Path("security/policy/security_exceptions_private.toml")

REQUIRED_FIELDS = (
    "scope",
    "owner",
    "category",
    "reviewed",
    "expires",
    "evidence",
    "ticket",
)
OPTIONAL_FIELDS = ("decision",)
CATEGORIES = frozenset(
    {
        "accepted-risk",
        "build-time-only",
        "compensating-control",
        "dev-only",
        "false-positive",
        "not-shipped",
        "stale-history",
        "test-fixture",
        "unmaintained",
        "unsound",
    }
)
DECISIONS = frozenset({"renew", "remove"})
ISO_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
TOKEN = re.compile(r"^(?P<key>[a-z_]+)=(?P<value>\S+)$")
TICKET = re.compile(r"^(#\d+|https?://\S+)$")
IGNORE_VULN = re.compile(r"--ignore-vuln\s+([A-Za-z0-9_.-]+)")


@dataclass(frozen=True)
class ExceptionRecord:
    """One active, owned and dated suppression."""

    source: str
    check: str
    identifier: str
    owner: str
    category: str
    reviewed: date
    expires: date
    evidence: str
    ticket: str
    justification: str
    decision: str = ""


@dataclass(frozen=True)
class Upcoming:
    """An exception that needs an explicit renewal or removal decision."""

    check: str
    identifier: str
    owner: str
    expires: date
    days_left: int
    decision: str


@dataclass(frozen=True)
class ReviewAction:
    """The actionable failure for an expired exception."""

    source: str
    check: str
    identifier: str
    owner: str
    expires: date

    def render(self) -> str:
        return (
            f"{self.source}: {self.identifier} expired on "
            f"{self.expires.isoformat()} (owner {self.owner}); review action: "
            "re-triage, explicitly renew the date, or remove the exception"
        )

    def as_dict(self) -> dict[str, str]:
        return {
            "source": self.source,
            "check": self.check,
            "id": self.identifier,
            "owner": self.owner,
            "expires": self.expires.isoformat(),
            "action": "renew-or-remove",
        }


def _split_metadata(text: str) -> tuple[dict[str, str], str]:
    """Separate `key=value` fields from prose, keeping the prose as justification."""
    fields: dict[str, str] = {}
    words: list[str] = []
    for part in text.split():
        match = TOKEN.match(part)
        if match:
            fields[match.group("key")] = match.group("value")
        else:
            words.append(part)
    return fields, " ".join(words).strip()


def _fields(
    source: str, identifier: str, parts: list[str], errors: list[str]
) -> dict[str, str]:
    fields: dict[str, str] = {}
    for part in parts:
        match = TOKEN.match(part)
        if match is None:
            errors.append(f"{source}: {identifier}: unrecognised field {part!r}")
            continue
        key = match.group("key")
        if key not in REQUIRED_FIELDS + OPTIONAL_FIELDS:
            errors.append(f"{source}: {identifier}: unknown field {key}=")
            continue
        if key in fields:
            errors.append(f"{source}: {identifier}: duplicate field {key}=")
            continue
        fields[key] = match.group("value")
    return fields


def _record(
    source: str,
    check: str,
    identifier: str,
    fields: dict[str, str],
    justification: str,
    errors: list[str],
) -> ExceptionRecord | None:
    if not identifier:
        errors.append(f"{source}: an exception needs an identifier")
        return None
    missing = [field for field in REQUIRED_FIELDS if not fields.get(field)]
    if missing:
        errors.append(
            f"{source}: {identifier} missing {', '.join(field + '=' for field in missing)}"
        )
        return None
    scope = fields["scope"]
    if scope != check:
        errors.append(
            f"{source}: {identifier} declares scope={scope} but is registered "
            f"under {check}; an exception applies only to its declared check"
        )
        return None
    try:
        reviewed = date.fromisoformat(fields["reviewed"])
        expires = date.fromisoformat(fields["expires"])
    except ValueError:
        errors.append(
            f"{source}: {identifier} needs ISO reviewed/expires dates "
            "(YYYY-MM-DD)"
        )
        return None
    return ExceptionRecord(
        source=source,
        check=check,
        identifier=identifier,
        owner=fields["owner"],
        category=fields["category"],
        reviewed=reviewed,
        expires=expires,
        evidence=fields["evidence"],
        ticket=fields["ticket"],
        justification=justification,
        decision=fields.get("decision", ""),
    )


def parse_allowlist(
    path: Path, check: str
) -> tuple[list[ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        identifier = parts[0]
        if identifier in seen:
            errors.append(f"{source}:{lineno}: duplicate advisory id {identifier}")
            continue
        seen.add(identifier)
        fields = _fields(source, identifier, parts[1:], errors)
        justification = raw.split("#", 1)[1].strip() if "#" in raw else ""
        record = _record(source, check, identifier, fields, justification, errors)
        if record is not None:
            records.append(record)
    return records, errors


def parse_toml_waivers(
    path: Path, check: str
) -> tuple[list[ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    for index, raw in enumerate(data.get("waiver") or [], 1):
        identifier = str(raw.get("id") or "").strip()
        if identifier in seen:
            errors.append(f"{source}: duplicate waiver id {identifier}")
            continue
        seen.add(identifier)
        fields = {
            key: str(raw.get(key) or "").strip()
            for key in REQUIRED_FIELDS + OPTIONAL_FIELDS
            if key != "owner"
        }
        fields["owner"] = str(raw.get("approver") or "").strip()
        record = _record(
            source,
            check,
            identifier or f"waiver #{index}",
            fields,
            str(raw.get("reason") or "").strip(),
            errors,
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_json_waivers(
    path: Path, check: str
) -> tuple[list[ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    for index, raw in enumerate(data.get("waivers") or [], 1):
        identifier = str(raw.get("advisory") or "").strip()
        if identifier in seen:
            errors.append(f"{source}: duplicate waiver id {identifier}")
            continue
        seen.add(identifier)
        fields = {
            key: str(raw.get(key) or "").strip()
            for key in REQUIRED_FIELDS + OPTIONAL_FIELDS
            if key != "owner"
        }
        fields["owner"] = str(raw.get("approver") or "").strip()
        record = _record(
            source,
            check,
            identifier or f"waiver #{index}",
            fields,
            str(raw.get("reason") or "").strip(),
            errors,
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_deny(path: Path, check: str) -> tuple[list[ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(
        (data.get("advisories") or {}).get("ignore") or [], 1
    ):
        if not isinstance(raw, dict):
            errors.append(f"{source}: ignore #{index} is not a table")
            continue
        identifier = str(raw.get("id") or "").strip()
        fields, justification = _split_metadata(str(raw.get("reason") or ""))
        record = _record(
            source, check, identifier or f"ignore #{index}", fields, justification, errors
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_directives(
    path: Path, check: str
) -> tuple[list[ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(data.get("exemption") or [], 1):
        identifier = f"{raw.get('directive', '')}:{raw.get('file', '')}".strip(":")
        fields = {
            key: str(raw.get(key) or "").strip()
            for key in REQUIRED_FIELDS + OPTIONAL_FIELDS
        }
        record = _record(
            source,
            check,
            identifier or f"exemption #{index}",
            fields,
            str(raw.get("reason") or "").strip(),
            errors,
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_headers(
    path: Path, check: str
) -> tuple[list[ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        if "#" not in raw:
            errors.append(f"{source}:{lineno}: allowlist entry has no justification")
            continue
        entry, comment = raw.split("#", 1)
        identifier = entry.strip()
        fields, justification = _split_metadata(comment.strip())
        record = _record(source, check, identifier, fields, justification, errors)
        if record is not None:
            records.append(record)
    return records, errors


def parse_private(
    path: Path,
) -> tuple[dict[tuple[str, str], str], list[str]]:
    """Load the private justification register, if the deployment has one."""
    if not path.is_file():
        return {}, []
    source = path.as_posix()
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return {}, [f"{source}: cannot parse: {error}"]
    justifications: dict[tuple[str, str], str] = {}
    errors: list[str] = []
    for index, raw in enumerate(data.get("exception") or [], 1):
        check = str(raw.get("check") or "").strip()
        identifier = str(raw.get("id") or "").strip()
        justification = str(raw.get("justification") or "").strip()
        if not check or not identifier or not justification:
            errors.append(
                f"{source}: private exception #{index} needs check, id and justification"
            )
            continue
        if (check, identifier) in justifications:
            errors.append(f"{source}: duplicate private exception {check}:{identifier}")
            continue
        justifications[(check, identifier)] = justification
    return justifications, errors


def apply_private(
    records: list[ExceptionRecord], private: dict[tuple[str, str], str]
) -> list[ExceptionRecord]:
    return [
        replace(record, justification=private.get((record.check, record.identifier), record.justification))
        for record in records
    ]


def validate(
    record: ExceptionRecord,
    today: date,
    max_review_age_days: int,
) -> list[str]:
    errors: list[str] = []
    if record.category not in CATEGORIES:
        errors.append(
            f"{record.source}: {record.identifier} has unknown category "
            f"{record.category!r}; use one of {', '.join(sorted(CATEGORIES))}"
        )
    if not record.justification:
        errors.append(
            f"{record.source}: {record.identifier} has no justification (public "
            "comment/reason or private register)"
        )
    if not record.evidence:
        errors.append(f"{record.source}: {record.identifier} has no evidence=")
    if not TICKET.match(record.ticket):
        errors.append(
            f"{record.source}: {record.identifier} ticket={record.ticket} must be "
            "#issue or an issue URL"
        )
    if record.decision and record.decision not in DECISIONS:
        errors.append(
            f"{record.source}: {record.identifier} decision={record.decision} must "
            "be renew or remove"
        )
    if record.reviewed > today:
        errors.append(
            f"{record.source}: {record.identifier} has reviewed date "
            f"{record.reviewed.isoformat()} in the future"
        )
    elif (today - record.reviewed).days > max_review_age_days:
        errors.append(
            f"{record.source}: {record.identifier} review is stale: last reviewed "
            f"{record.reviewed.isoformat()} (maximum {max_review_age_days} days)"
        )
    if record.reviewed >= record.expires:
        errors.append(
            f"{record.source}: {record.identifier} must be reviewed before it expires"
        )
    return errors


def upcoming(
    record: ExceptionRecord, today: date, upcoming_days: int
) -> Upcoming | None:
    days_left = (record.expires - today).days
    if record.expires <= today or days_left > upcoming_days:
        return None
    return Upcoming(
        check=record.check,
        identifier=record.identifier,
        owner=record.owner,
        expires=record.expires,
        days_left=days_left,
        decision=record.decision,
    )


def workflow_suppressions(root: Path) -> tuple[set[str], list[str]]:
    """`pip-audit --ignore-vuln <id>` entries are suppressions too."""
    found: set[str] = set()
    errors: list[str] = []
    for relative in WORKFLOWS:
        path = root / relative
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as error:
            errors.append(f"{relative}: cannot read: {error}")
            continue
        found.update(IGNORE_VULN.findall(text))
    return found, errors


def collect(
    root: Path,
    today: date,
    private_path: Path | None = None,
    max_review_age_days: int = 365,
    upcoming_days: int = 90,
) -> tuple[list[ExceptionRecord], list[str], list[Upcoming], list[ReviewAction]]:
    """Parse and validate every register; expired entries fail closed."""
    records: list[ExceptionRecord] = []
    errors: list[str] = []
    parsers = (
        *((path, check, parse_allowlist) for path, check in ALLOWLISTS),
        (*TOML_WAIVERS, parse_toml_waivers),
        (*JSON_WAIVERS, parse_json_waivers),
        (*DENY_TOML, parse_deny),
        (*DIRECTIVES, parse_directives),
        (*HEADERS, parse_headers),
    )
    for path, check, parser in parsers:
        parsed, problems = parser(root / path, check)
        records.extend(parsed)
        errors.extend(problems)

    private, private_errors = parse_private(
        root / (private_path or PRIVATE_REGISTER)
    )
    records = apply_private(records, private)
    errors.extend(private_errors)

    actions: list[ReviewAction] = []
    expiring: list[Upcoming] = []
    for record in records:
        errors.extend(validate(record, today, max_review_age_days))
        if record.expires <= today:
            action = ReviewAction(
                record.source,
                record.check,
                record.identifier,
                record.owner,
                record.expires,
            )
            actions.append(action)
            errors.append(action.render())
            continue
        candidate = upcoming(record, today, upcoming_days)
        if candidate is not None:
            expiring.append(candidate)

    suppressions, workflow_errors = workflow_suppressions(root)
    errors.extend(workflow_errors)
    known = {record.identifier for record in records}
    for identifier in sorted(suppressions - known):
        errors.append(
            f"CI --ignore-vuln {identifier} has no owned, dated waiver record"
        )

    expiring.sort(key=lambda entry: (entry.expires, entry.check, entry.identifier))
    return records, errors, expiring, actions


def summary(
    records: list[ExceptionRecord],
    errors: list[str],
    expiring: list[Upcoming],
    upcoming_days: int,
) -> str:
    checks = sorted({record.check for record in records})
    status = "FAILED" if errors else "ok"
    return (
        f"security exceptions: {len(records)} active across {len(checks)} "
        f"check(s); {len(expiring)} expiring within {upcoming_days} day(s); "
        f"review status: {status}"
    )


def report(
    today: date,
    records: list[ExceptionRecord],
    errors: list[str],
    expiring: list[Upcoming],
    actions: list[ReviewAction],
    upcoming_days: int,
) -> dict:
    """Maintainer report: identifiers and review status, never justifications."""
    return {
        "as_of": today.isoformat(),
        "summary": {
            "active": len(records),
            "checks": sorted({record.check for record in records}),
            "upcoming": len(expiring),
            "upcoming_days": upcoming_days,
            "errors": len(errors),
            "review_status": "failed" if errors else "ok",
        },
        "upcoming": [
            {
                "check": entry.check,
                "id": entry.identifier,
                "owner": entry.owner,
                "expires": entry.expires.isoformat(),
                "days_left": entry.days_left,
                "decision": entry.decision or "undecided",
            }
            for entry in expiring
        ],
        "review_actions": [action.as_dict() for action in actions],
    }
