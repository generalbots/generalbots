"""Auditable model for automated security exceptions (#3579).

Every register that can silence an automated finding uses the same record:

    scope=<check> owner=<alias> category=<reason category>
    reviewed=YYYY-MM-DD expires=YYYY-MM-DD
    evidence=<compensating control> ticket=<#issue|url>

`scope` is the check that may honour the exception; a record declaring a
different check is refused.  The public justification is a comment/reason; a
sensitive justification can live in the private register and is never printed.

Dates are evaluated against a caller-supplied `today`, so tests are
reproducible with a controllable clock.  Expired exceptions are not
suppressions: `validate`/`collect` raise an actionable review action.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, replace
from datetime import date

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
TOKEN = re.compile(r"^(?P<key>[a-z_]+)=(?P<value>\S+)$")
TICKET = re.compile(r"^(#\d+|https?://\S+?)[.,;:]?$")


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


def split_metadata(text: str) -> tuple[dict[str, str], str]:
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


def parse_fields(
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


def build_record(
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
            f"{source}: {identifier} needs ISO reviewed/expires dates (YYYY-MM-DD)"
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


def apply_private(
    records: list[ExceptionRecord], private: dict[tuple[str, str], str]
) -> list[ExceptionRecord]:
    """Overlay the private justification without exposing it in public output."""
    return [
        replace(
            record,
            justification=private.get(
                (record.check, record.identifier), record.justification
            ),
        )
        for record in records
    ]


def validate(
    record: ExceptionRecord, today: date, max_review_age_days: int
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


def summary(
    records: list[ExceptionRecord],
    errors: list[str],
    expiring: list[Upcoming],
    upcoming_days: int,
) -> str:
    """Public summary: counts and review status only, never identifiers."""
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
