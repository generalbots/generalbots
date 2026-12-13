#!/usr/bin/env python3
"""Offline proof harness for the BASIC governance phrases (issue #3567).

``REQUIRE APPROVAL``, ``SIMULATE IMPACT``, ``CHECK CONSTRAINTS`` and
``AUDIT LOG`` are product descriptions, not runtime statements. They were once
advertised by ``get_all_keywords()`` without a registration behind them, so a
script using one produced an opaque "variable not found" or, worse, looked like
an accepted guard. The compiler now rejects them with ``E-BAS-0002`` before any
callback or database write (``botbasic_compiler::unsupported_syntax``).

This module supplies the evidence that static catalog checks cannot give: a
synthetic policy and an in-memory event recorder. It mirrors the real statement
scan and the registered ``approval_*`` predicates, then proves that

* an unsupported phrase is refused with an explicit diagnostic and produces no
  event (no approval, no preview, no audit record);
* a comment is not an approval guard;
* refusal, cancellation, timeout and failure stop dependent work;
* a preview is recorded separately from execution;
* retrying an action does not duplicate its audit record.

No real approval, change or network call is involved. Standard library only.

Usage::

    python3 scripts/basic_governance.py --report   # classify the phrases
    python3 -m unittest scripts.tests.test_basic_governance
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Mapping, Sequence

from basic_statements import statements

REPO = Path(__file__).resolve().parent.parent
UNSUPPORTED = (
    REPO
    / "botserver"
    / "crates"
    / "botbasic_compiler"
    / "src"
    / "unsupported_syntax.rs"
)
DIAGNOSTIC_CODE = "E-BAS-0002"

#: The four governance phrases this issue owns, in catalog order.
GOVERNANCE_PHRASES = (
    "AUDIT LOG",
    "CHECK CONSTRAINTS",
    "REQUIRE APPROVAL",
    "SIMULATE IMPACT",
)

#: Status names the Rust ``ApprovalStatus`` enum serialises to (lowercase,
#: `TimedOut` -> `timedout`). Mirrors `human_approval::to_dynamic`.
APPROVAL_STATUSES = (
    "pending",
    "approved",
    "rejected",
    "timedout",
    "cancelled",
    "escalated",
    "error",
)

_BLOCK = re.compile(r"UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];", re.S)
_PAIR = re.compile(r'\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,?\s*\)', re.S)
_GUARD = re.compile(
    r"^IF\s+APPROVAL_IS_APPROVED\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)", re.I
)


def _clean(value: str) -> str:
    """Collapse the Rust line-continuation backslashes and whitespace."""
    return " ".join(re.sub(r"\\\s+", " ", value).split())


def compiler_statements(path: Path = UNSUPPORTED) -> dict[str, str]:
    """Phrase -> reason, read from the compiler's ``UNAVAILABLE_STATEMENTS``."""
    text = path.read_text(encoding="utf-8", errors="replace")
    block = _BLOCK.search(text)
    if not block:
        return {}
    return {
        _clean(name): _clean(reason)
        for name, reason in _PAIR.findall(block.group(1))
    }


def _is_ident(char: str) -> bool:
    return char.isascii() and (char.isalnum() or char == "_")


def _starts_statement(statement: str, phrase: str) -> bool:
    upper = statement.upper()
    if not upper.startswith(phrase):
        return False
    rest = upper[len(phrase) :]
    return not rest or not _is_ident(rest[0])


@dataclass(frozen=True)
class Diagnostic:
    """Explicit refusal produced before dispatch (mirrors ``BasicError``)."""

    phrase: str
    reason: str
    line: int
    code: str = DIAGNOSTIC_CODE

    def message(self) -> str:
        return (
            f"line {self.line}: `{self.phrase}` is not a registered BASIC "
            f"statement. {self.reason}"
        )


def diagnose(
    source: str,
    phrases: Sequence[str] | None = None,
    reasons: Mapping[str, str] | None = None,
) -> Diagnostic | None:
    """First unsupported governance statement in ``source``, if any.

    Comments and quoted text are masked by :func:`basic_statements.statements`,
    so ``' REQUIRE APPROVAL`` and ``TALK "AUDIT LOG"`` never become statements.
    """
    wanted = phrases if phrases is not None else GOVERNANCE_PHRASES
    wanted = tuple(" ".join(phrase.upper().split()) for phrase in wanted)
    lookup = reasons if reasons is not None else compiler_statements()
    for number, line in enumerate(source.splitlines(), 1):
        for statement in statements(line):
            for phrase in wanted:
                if _starts_statement(statement, phrase):
                    reason = lookup.get(phrase) or (
                        "this phrase has no registration and no runtime dispatch"
                    )
                    return Diagnostic(phrase=phrase, reason=reason, line=number)
    return None


def approval_guards(source: str) -> set[str]:
    """Request variables guarded by an executable ``IF approval_is_approved``.

    A comment that mentions approval, or a string literal, contributes nothing:
    ``statements`` only returns executable text.
    """
    guarded: set[str] = set()
    for line in source.splitlines():
        for statement in statements(line):
            match = _GUARD.match(statement)
            if match:
                guarded.add(match.group(1))
    return guarded


def approval_map(
    status: str,
    decision: str = "pending",
    decided_by: str = "",
    comments: str = "",
) -> dict[str, str]:
    """A synthetic approval request in the shape ``to_dynamic`` produces."""
    return {
        "status": status,
        "decision": decision,
        "decided_by": decided_by,
        "comments": comments,
    }


# --- Registered functions (botbasic_ai::human_approval::to_dynamic) ---------


def approval_is_approved(request: Mapping[str, str]) -> bool:
    return request.get("status") == "approved"


def approval_is_rejected(request: Mapping[str, str]) -> bool:
    return request.get("status") == "rejected"


def approval_is_pending(request: Mapping[str, str]) -> bool:
    return request.get("status") == "pending"


def approval_is_timed_out(request: Mapping[str, str]) -> bool:
    return request.get("status") == "timedout"


def approval_decision(request: Mapping[str, str]) -> str:
    return request.get("decision") or "pending"


@dataclass
class GovernancePolicy:
    """Synthetic policy: no database, no approver, no external service."""

    approvals: dict[str, dict[str, str]] = field(default_factory=dict)
    constraints: dict[str, str] = field(default_factory=dict)

    def request(self, name: str) -> dict[str, str]:
        return self.approvals.get(name, approval_map("pending"))

    def constraint(self, name: str) -> str:
        return self.constraints.get(name, "unknown")


@dataclass(frozen=True)
class Event:
    action_id: str
    kind: str
    detail: str = ""


class EventRecorder:
    """In-memory ledger with one record per ``(action, kind)`` pair.

    Retrying an action is idempotent: the second attempt cannot append a second
    execution or audit event for the same key.
    """

    def __init__(self) -> None:
        self.events: list[Event] = []
        self._keys: set[tuple[str, str]] = set()

    def record(self, action_id: str, kind: str, detail: str = "") -> bool:
        key = (action_id, kind)
        if key in self._keys:
            return False
        self._keys.add(key)
        self.events.append(Event(action_id, kind, detail))
        return True

    def of(self, kind: str) -> list[Event]:
        return [event for event in self.events if event.kind == kind]


@dataclass(frozen=True)
class Action:
    """One synthetic operation in a governed plan."""

    id: str
    label: str
    approval: str | None = None
    constraint: str | None = None
    preview: bool = False
    depends_on: tuple[str, ...] = ()


@dataclass(frozen=True)
class Outcome:
    executed: tuple[str, ...] = ()
    previewed: tuple[str, ...] = ()
    refused: tuple[tuple[str, str], ...] = ()
    blocked: tuple[tuple[str, str], ...] = ()


def execute(action: Action, recorder: EventRecorder) -> bool:
    """Run one action and audit it once; returns False on an idempotent retry."""
    recorded = recorder.record(action.id, "executed", action.label)
    if recorded:
        recorder.record(action.id, "audit", "success")
    return recorded


def run(
    actions: Sequence[Action],
    policy: GovernancePolicy,
    recorder: EventRecorder,
) -> Outcome:
    """Evaluate guards, then execute, preview, refuse or block each action."""
    completed: set[str] = set()
    executed: list[str] = []
    previewed: list[str] = []
    refused: list[tuple[str, str]] = []
    blocked: list[tuple[str, str]] = []

    for action in actions:
        missing = next(
            (dep for dep in action.depends_on if dep not in completed), None
        )
        if missing is not None:
            blocked.append((action.id, f"dependency {missing} did not complete"))
            continue
        if action.approval is not None:
            request = policy.request(action.approval)
            if not approval_is_approved(request):
                refused.append(
                    (action.id, f"approval {request.get('status', 'pending')}")
                )
                continue
        if action.constraint is not None:
            state = policy.constraint(action.constraint)
            if state != "ok":
                refused.append((action.id, f"constraint {state}"))
                continue
        if action.preview:
            recorder.record(action.id, "preview", action.label)
            previewed.append(action.id)
            continue
        if execute(action, recorder):
            executed.append(action.id)
        completed.add(action.id)

    return Outcome(
        executed=tuple(executed),
        previewed=tuple(previewed),
        refused=tuple(refused),
        blocked=tuple(blocked),
    )


@dataclass(frozen=True)
class Dispatch:
    """Result of dispatching a source file against the synthetic plan."""

    diagnostic: Diagnostic | None = None
    outcome: Outcome = field(default_factory=Outcome)


def dispatch(
    source: str,
    actions: Sequence[Action],
    policy: GovernancePolicy,
    recorder: EventRecorder,
) -> Dispatch:
    """Refuse before dispatch: an unsupported phrase yields zero events."""
    diagnostic = diagnose(source)
    if diagnostic is not None:
        return Dispatch(diagnostic=diagnostic)
    return Dispatch(outcome=run(actions, policy, recorder))


def report() -> int:
    """Print the classification and catalog status of the four phrases."""
    try:
        from basic_parse import build_inventory
    except ImportError:
        inventory = None
    else:
        inventory = build_inventory()
    reasons = compiler_statements()
    advertised = set()
    unavailable = set()
    usage = {}
    if inventory is not None:
        advertised = {
            " ".join(name.upper().split()) for name in inventory["advertised"]
        }
        unavailable = {
            " ".join(entry["name"].upper().split())
            for entry in inventory["unavailable"]
        }
        usage = inventory["template_usage"]
    print("profile: offline-python (no cargo, no server, no network)")
    print("accepted syntax: approval_is_approved(request) and the other approval_* functions")
    print("refused syntax: the four phrases below, E-BAS-0002 before dispatch")
    print()
    print("| Phrase | Classification | Catalog status | Templates |")
    print("|---|---|---|---|")
    problems: list[str] = []
    for phrase in GOVERNANCE_PHRASES:
        status = []
        status.append("advertised" if phrase in advertised else "not advertised")
        status.append("unavailable" if phrase in unavailable else "not listed")
        reason = reasons.get(phrase, "no compiler diagnostic found")
        if len(reason) > 60:
            reason = reason[:57] + "..."
        print(
            f"| {phrase} | product description ({reason}) | "
            f"{', '.join(status)} | {usage.get(phrase, 0)} |"
        )
        if phrase not in reasons:
            problems.append(f"no compiler diagnostic for {phrase}")
        if phrase in advertised:
            problems.append(f"{phrase} is still advertised by get_all_keywords()")
        if inventory is not None and phrase not in unavailable:
            problems.append(f"{phrase} is not listed as unavailable")
    if problems:
        print()
        for problem in problems:
            print(f"ERROR: {problem}")
        return 1
    print("\nOK: every governance phrase is refused before dispatch and absent from the catalog.")
    return 0


if __name__ == "__main__":
    import sys

    sys.exit(report())
