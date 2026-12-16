#!/usr/bin/env python3
"""Pilot cohort, feature gates and rehearsed rollback for #3775.

The January 2027 pilot is invite-only. This module owns the executable half of
the decision record in ``ops/pilot-cohort.yaml``:

* **validate** — the record is owned, unexpired, pinned to one build, capped at
  20 nominated accounts, and every enabled feature has a PASS proof on that
  same build;
* **admit / gate** — evaluate the server-side admission decision and each
  feature gate against fresh signals, failing closed on a stale sample, a
  mismatched build, an exhausted ceiling or an unresolved integrity incident;
* **rollback --dry-run** — produce the rehearsal plan that stops admissions,
  drains sessions, pauses feature gates, reconciles every acknowledged write
  and returns to the last known compatible build. It never deletes or
  overwrites accepted work and never changes production state.

The config is the flat dotted-key subset parsed by ``slo_common`` so the gate
has no third-party dependency.

Usage::

    python3 scripts/pilot_cohort.py validate
    python3 scripts/pilot_cohort.py admit --build <sha> --fresh --within-limits
    python3 scripts/pilot_cohort.py gate --feature docs --build <sha>
    python3 scripts/pilot_cohort.py rollback --dry-run --state ops/pilot-state.json
    python3 scripts/pilot_cohort.py --self-test

Exit codes: 0 pass, 1 a gate/validation failure, 2 unusable input.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any
from uuid import UUID

from slo_common import ROOT, parse_simple_yaml

DEFAULT_CONFIG = ROOT / "ops" / "pilot-cohort.yaml"

# The issue proposes up to 20 nominated accounts. This is a hard ceiling: the
# config cannot raise it, and an admission cannot cross it.
MAX_COHORT_ACCOUNTS = 20

STATUSES = ("proposed", "approved", "active", "paused", "rolled-back")
MANDATORY_PROOFS = (
    "writes_recovery",
    "drive_desktop",
    "office",
    "mobile",
    "enterprise_ops",
    "security",
)
FEATURES = {
    "docs": "office",
    "sheets": "office",
    "slides": "office",
    "project": "office",
    "mail": "office",
    "drive": "drive_desktop",
    "desktop": "drive_desktop",
    "mobile_android": "mobile",
    "mobile_ios": "mobile",
    "xrm": "enterprise_ops",
}
PROOF_STATES = ("pass", "fail", "missing")
RESTRICTED_PREFIXES = ("private:", "restricted:")
ACCOUNT_RE = re.compile(r"^[a-z0-9][a-z0-9-]{2,63}$")
FULL_SHA_RE = re.compile(r"^[0-9a-f]{40}$")
DIGEST_RE = re.compile(r"^sha256:[0-9a-f]{64}$")

# Fixed clock for the shipped rehearsal/self-test. Operations pass --now so an
# expired decision is rejected against the real clock.
REHEARSAL_NOW = datetime(2026, 12, 14, 23, 0, tzinfo=timezone.utc)


class PilotConfigError(ValueError):
    """The decision record or rollback state cannot be used."""

    def __init__(self, problems: list[str]) -> None:
        self.problems = problems
        super().__init__("; ".join(problems))


@dataclass(frozen=True)
class Decision:
    allowed: bool
    reason: str


@dataclass(frozen=True)
class Signals:
    """Freshness and observed load supplied by the admission path."""

    build_sha: str = ""
    fresh: bool = False
    within_limits: bool = False
    unresolved_integrity_incident: bool = False
    admitted: int = 0
    concurrent_sessions: int = 0
    concurrent_editors: int = 0
    ai_turns: int = 0


def text(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def integer(value: Any, minimum: int = 0) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= minimum


def moment(value: Any) -> datetime | None:
    if not isinstance(value, str):
        return None
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.astimezone(timezone.utc)


def restricted(value: Any) -> bool:
    return text(value) and value.strip().startswith(RESTRICTED_PREFIXES)


def full_sha(value: Any) -> bool:
    return isinstance(value, str) and bool(FULL_SHA_RE.match(value))


def load_config(path: Path | str = DEFAULT_CONFIG) -> dict[str, Any]:
    source = Path(path)
    try:
        raw = source.read_text(encoding="utf-8")
    except OSError as error:
        raise PilotConfigError([f"cannot read {source}: {error}"]) from error
    try:
        config = parse_simple_yaml(raw)
    except ValueError as error:
        raise PilotConfigError([f"{source}: {error}"]) from error
    if not isinstance(config, dict):
        raise PilotConfigError([f"{source}: the decision record must be a mapping"])
    return config


def _proof(config: dict[str, Any], lane: str, field: str, default: Any = None) -> Any:
    return config.get(f"proof.{lane}.{field}", default)


def _feature(config: dict[str, Any], feature: str, field: str, default: Any = None) -> Any:
    return config.get(f"feature.{feature}.{field}", default)


def enabled_features(config: dict[str, Any]) -> list[str]:
    return sorted(name for name in FEATURES if _feature(config, name, "enabled") is True)


def validate(
    config: dict[str, Any],
    now: datetime | None = None,
    root: Path = ROOT,
) -> list[str]:
    """Every reason the pilot record is not safe to admit or gate on."""
    now = now or datetime.now(timezone.utc)
    problems: list[str] = []

    if config.get("version") != 1:
        problems.append("version must be 1")
    if config.get("issue") != 3775:
        problems.append("issue must be 3775")
    status = config.get("status")
    if status not in STATUSES:
        problems.append(f"status must be one of {', '.join(STATUSES)}")
    for key in ("pilot", "owner", "decision_maker", "technical_owner", "on_call_backup"):
        if not text(config.get(key)):
            problems.append(f"{key} is required")

    approved = moment(config.get("approved_at"))
    expires = moment(config.get("expires_at"))
    if approved is None:
        problems.append("approved_at must be an ISO-8601 timestamp")
    if expires is None:
        problems.append("expires_at must be an ISO-8601 timestamp")
    elif expires <= now:
        problems.append(f"pilot decision expired at {config.get('expires_at')}")
    if approved is not None and expires is not None and approved >= expires:
        problems.append("approved_at must be before expires_at")
    if approved is not None and approved > now + timedelta(hours=24):
        problems.append("approved_at is in the future")

    for key in ("observation_window_hours", "approval_interval_hours"):
        if not integer(config.get(key), 1):
            problems.append(f"{key} must be a positive integer")

    build_sha = config.get("build.sha")
    if not full_sha(build_sha):
        problems.append("build.sha must be a full 40-character commit SHA")
    digest = config.get("build.image_digest")
    if not (isinstance(digest, str) and DIGEST_RE.match(digest)):
        problems.append("build.image_digest must be sha256:<64 lowercase hex>")
    if not text(config.get("build.config_revision")):
        problems.append("build.config_revision is required")

    max_accounts = config.get("cohort.max_accounts")
    if not integer(max_accounts, 1):
        problems.append("cohort.max_accounts must be a positive integer")
    elif max_accounts > MAX_COHORT_ACCOUNTS:
        problems.append(
            f"cohort.max_accounts {max_accounts} exceeds the hard cap "
            f"of {MAX_COHORT_ACCOUNTS}"
        )

    ceilings = {}
    for key in (
        "cohort.max_concurrent_sessions",
        "cohort.max_concurrent_editors",
        "cohort.max_ai_turns",
    ):
        value = config.get(key)
        if not integer(value, 1):
            problems.append(f"{key} must be a positive integer")
        else:
            ceilings[key] = value
    if (
        "cohort.max_concurrent_sessions" in ceilings
        and "cohort.max_concurrent_editors" in ceilings
        and ceilings["cohort.max_concurrent_editors"]
        > ceilings["cohort.max_concurrent_sessions"]
    ):
        problems.append(
            "cohort.max_concurrent_editors cannot exceed "
            "cohort.max_concurrent_sessions"
        )

    accounts = config.get("cohort.accounts")
    if not isinstance(accounts, list):
        problems.append("cohort.accounts must be a list")
    else:
        if integer(max_accounts, 1) and len(accounts) > max_accounts:
            problems.append(
                f"cohort.accounts has {len(accounts)} entries, "
                f"above cohort.max_accounts {max_accounts}"
            )
        seen: set[str] = set()
        for index, account in enumerate(accounts):
            if not text(account) or not ACCOUNT_RE.match(account):
                problems.append(f"cohort.accounts[{index}] must be an opaque account id")
                continue
            if account in seen:
                problems.append(f"cohort.accounts[{index}] `{account}` is duplicated")
            seen.add(account)
        if len(seen) != len(accounts):
            problems.append("cohort.accounts contains duplicate ids")

    admitted = config.get("cohort.admitted")
    if not integer(admitted, 0):
        problems.append("cohort.admitted must be a non-negative integer")
    elif integer(max_accounts, 1) and admitted > max_accounts:
        problems.append("cohort.admitted exceeds cohort.max_accounts")
    elif isinstance(accounts, list) and admitted > len(accounts):
        problems.append("cohort.admitted exceeds the nominated cohort")

    admissions_open = config.get("cohort.admissions_open")
    if not isinstance(admissions_open, bool):
        problems.append("cohort.admissions_open must be true or false")
        admissions_open = False

    for lane in MANDATORY_PROOFS:
        state = _proof(config, lane, "state")
        if state not in PROOF_STATES:
            problems.append(f"proof.{lane}.state must be one of {', '.join(PROOF_STATES)}")
            continue
        proof_build = _proof(config, lane, "build")
        if state == "pass" and proof_build != build_sha:
            problems.append(f"proof.{lane}.build must match build.sha for a PASS")
        elif proof_build is not None and proof_build != build_sha:
            problems.append(f"proof.{lane}.build does not match build.sha")
        if state == "pass":
            if not restricted(_proof(config, lane, "evidence")):
                problems.append(
                    f"proof.{lane}.evidence must be a private: or restricted: reference"
                )
            if not text(_proof(config, lane, "approved_by")):
                problems.append(f"proof.{lane}.approved_by is required for a PASS")
            verified = moment(_proof(config, lane, "verified_at"))
            if verified is None:
                problems.append(f"proof.{lane}.verified_at must be an ISO-8601 timestamp")
            elif verified > now + timedelta(hours=24):
                problems.append(f"proof.{lane}.verified_at is in the future")
        if status in ("approved", "active") and state != "pass":
            problems.append(
                f"proof.{lane}.state is {state}; an approved pilot requires PASS"
            )

    known = set(FEATURES)
    for key in config:
        match = re.fullmatch(r"feature\.([^.]+)\.enabled", key)
        if match and match.group(1) not in known:
            problems.append(f"unknown feature gate `{match.group(1)}`")
    for name, lane in FEATURES.items():
        enabled = _feature(config, name, "enabled")
        requested = _feature(config, name, "requested")
        declared_lane = _feature(config, name, "lane")
        if not isinstance(enabled, bool):
            problems.append(f"feature.{name}.enabled must be true or false")
        if not isinstance(requested, bool):
            problems.append(f"feature.{name}.requested must be true or false")
        if declared_lane != lane:
            problems.append(f"feature.{name}.lane must be `{lane}`")
        if enabled is not True:
            continue
        if requested is not True:
            problems.append(f"feature.{name} cannot be enabled without being requested")
        if status not in ("approved", "active"):
            problems.append(f"feature.{name} cannot be enabled while status is {status}")
        if _proof(config, lane, "state") != "pass":
            problems.append(
                f"feature.{name} is enabled without a PASS proof for lane `{lane}`"
            )
        proof_build = _proof(config, lane, "build")
        if proof_build is not None and proof_build != build_sha:
            problems.append(
                f"feature.{name} proof is pinned to {proof_build}, not build.sha"
            )

    if status in ("proposed", "paused", "rolled-back"):
        if admissions_open:
            problems.append(f"cohort.admissions_open must be false while status is {status}")
    if status == "proposed" and admitted not in (0, None):
        problems.append("cohort.admitted must be 0 while status is proposed")
    if status == "rolled-back" and enabled_features(config):
        problems.append("no feature gate may remain enabled after a rollback")

    last_good = config.get("rollback.last_known_good_sha")
    if not full_sha(last_good):
        problems.append("rollback.last_known_good_sha must be a full 40-character SHA")
    elif last_good == build_sha:
        problems.append("rollback.last_known_good_sha must differ from build.sha")

    for key in ("rollback.runbook", "rollback.drain_runbook"):
        relative = config.get(key)
        if not text(relative):
            problems.append(f"{key} is required")
        elif not (root / relative).is_file():
            problems.append(f"{key} `{relative}` does not exist")

    rehearsed = moment(config.get("rollback.rehearsed_at"))
    window = config.get("rollback.rehearsal_window_days")
    if not integer(window, 1):
        problems.append("rollback.rehearsal_window_days must be a positive integer")
    if rehearsed is None:
        problems.append("rollback.rehearsed_at must be an ISO-8601 timestamp")
    else:
        if rehearsed > now + timedelta(hours=24):
            problems.append("rollback.rehearsed_at is in the future")
        elif integer(window, 1) and now - rehearsed > timedelta(days=window):
            problems.append(
                f"rollback rehearsal is stale; rerun {config.get('rollback.rehearsal_command')}"
            )
    if config.get("rollback.rehearsal_state") != "pass":
        problems.append("rollback.rehearsal_state must be pass")
    if not restricted(config.get("rollback.rehearsal_evidence")):
        problems.append(
            "rollback.rehearsal_evidence must be a private: or restricted: reference"
        )
    rehearsal_command = config.get("rollback.rehearsal_command")
    if not text(rehearsal_command):
        problems.append("rollback.rehearsal_command is required")
    elif "rollback" not in rehearsal_command or "--dry-run" not in rehearsal_command:
        problems.append(
            "rollback.rehearsal_command must invoke the rollback dry-run"
        )

    return problems


def _valid_or_denied(config: dict[str, Any], now: datetime) -> Decision | None:
    problems = validate(config, now)
    if problems:
        return Decision(False, f"configuration-invalid: {problems[0]}")
    return None


def admit(config: dict[str, Any], signals: Signals, now: datetime | None = None) -> Decision:
    """Server-side admission decision; every uncertainty keeps the door closed."""
    now = now or datetime.now(timezone.utc)
    denied = _valid_or_denied(config, now)
    if denied is not None:
        return denied
    status = config.get("status")
    if status not in ("approved", "active"):
        return Decision(False, "decision-not-active")
    if config.get("cohort.admissions_open") is not True:
        return Decision(False, "admissions-closed")
    if signals.build_sha != config.get("build.sha"):
        return Decision(False, "build-mismatch")
    if signals.unresolved_integrity_incident:
        return Decision(False, "integrity-incident")
    if not signals.fresh:
        return Decision(False, "signals-stale")
    if not signals.within_limits:
        return Decision(False, "outside-approved-limits")
    if signals.admitted >= config.get("cohort.max_accounts"):
        return Decision(False, "cohort-full")
    if signals.concurrent_sessions >= config.get("cohort.max_concurrent_sessions"):
        return Decision(False, "session-ceiling")
    if signals.concurrent_editors >= config.get("cohort.max_concurrent_editors"):
        return Decision(False, "editor-ceiling")
    if signals.ai_turns >= config.get("cohort.max_ai_turns"):
        return Decision(False, "ai-ceiling")
    return Decision(True, "admitted")


def feature_decision(
    config: dict[str, Any],
    feature: str,
    signals: Signals | None = None,
    now: datetime | None = None,
) -> Decision:
    """One feature gate; an enabled flag is not enough without proof."""
    now = now or datetime.now(timezone.utc)
    if feature not in FEATURES:
        return Decision(False, "unknown-feature")
    denied = _valid_or_denied(config, now)
    if denied is not None:
        return denied
    if config.get("status") not in ("approved", "active"):
        return Decision(False, "decision-not-active")
    if _feature(config, feature, "enabled") is not True:
        return Decision(False, "feature-disabled")
    lane = FEATURES[feature]
    if _proof(config, lane, "state") != "pass":
        return Decision(False, f"proof-missing:{lane}")
    proof_build = _proof(config, lane, "build")
    if proof_build is not None and proof_build != config.get("build.sha"):
        return Decision(False, "proof-build-mismatch")
    if signals is not None:
        if signals.build_sha != config.get("build.sha"):
            return Decision(False, "build-mismatch")
        if signals.unresolved_integrity_incident:
            return Decision(False, "integrity-incident")
        if not signals.fresh:
            return Decision(False, "signals-stale")
    return Decision(True, "enabled")


def _normalise_state(config: dict[str, Any], state: dict[str, Any]) -> dict[str, Any]:
    if not isinstance(state, dict):
        raise PilotConfigError(["rollback state must be a JSON object"])
    admissions_open = state.get("admissions_open", False)
    if not isinstance(admissions_open, bool):
        raise PilotConfigError(["state.admissions_open must be true or false"])
    features = state.get("features", {})
    if not isinstance(features, dict) or not all(
        isinstance(name, str) and isinstance(enabled, bool)
        for name, enabled in features.items()
    ):
        raise PilotConfigError(["state.features must map feature names to booleans"])
    sessions = state.get("active_sessions", [])
    writes = state.get("accepted_writes", [])
    if not isinstance(sessions, list) or not all(isinstance(item, dict) for item in sessions):
        raise PilotConfigError(["state.active_sessions must be a list of objects"])
    if not isinstance(writes, list) or not all(isinstance(item, dict) for item in writes):
        raise PilotConfigError(["state.accepted_writes must be a list of objects"])
    build_sha = state.get("build_sha") or config.get("build.sha")
    if not full_sha(build_sha):
        raise PilotConfigError(["state.build_sha must be a full 40-character SHA"])
    return {
        "admissions_open": admissions_open,
        "features": features,
        "sessions": sessions,
        "writes": writes,
        "build_sha": build_sha,
    }


def rollback_plan(
    config: dict[str, Any],
    state: dict[str, Any] | None = None,
    now: datetime | None = None,
) -> dict[str, Any]:
    """Pure rehearsal plan; no filesystem, database or process is touched.

    Accepted writes are always preserved. A non-durable acknowledged write is
    surfaced as a reconciliation gap instead of being deleted or rewritten.
    """
    now = now or datetime.now(timezone.utc)
    problems = validate(config, now)
    if problems:
        raise PilotConfigError(problems)
    data = _normalise_state(config, state or {})
    target = config.get("rollback.last_known_good_sha")
    sessions = data["sessions"]
    writes = data["writes"]

    sequences: list[int] = []
    for entry in sessions:
        value = entry.get("accepted_sequence")
        if integer(value, 0):
            sequences.append(value)
    for entry in writes:
        value = entry.get("sequence")
        if integer(value, 0):
            sequences.append(value)
    cutoff = max(sequences, default=0)

    steps: list[dict[str, Any]] = []

    def step(action: str, changed: bool, **detail: Any) -> None:
        steps.append({"action": action, "changed": changed, **detail})

    step(
        "close-admissions",
        data["admissions_open"],
        detail=(
            "Set admissions_open=false before the drain so no new account or "
            "session enters the cohort."
        ),
    )

    enabled = sorted(name for name, on in data["features"].items() if on)
    if enabled:
        for feature in enabled:
            step(
                "pause-feature",
                True,
                feature=feature,
                detail="Switch the gate off; in-flight work is drained below.",
            )
    else:
        step("pause-features", False, detail="No feature gate is on; nothing to pause.")

    if sessions:
        for entry in sorted(
            sessions,
            key=lambda item: (item.get("accepted_sequence", 0), str(item.get("id", ""))),
        ):
            step(
                "drain-session",
                True,
                session=entry.get("id"),
                through_sequence=entry.get("accepted_sequence"),
                detail=(
                    "Stop accepting new work for this session, wait for its "
                    "acknowledged work through the cutoff, then close it."
                ),
            )
    else:
        step("drain-sessions", False, detail="No active pilot session to drain.")

    gaps: list[str] = []
    for entry in sorted(writes, key=lambda item: (item.get("sequence", 0), str(item.get("id", "")))):
        identifier = entry.get("id")
        durable = entry.get("durable") is True
        if not durable:
            gaps.append(str(identifier))
        step(
            "verify-write" if durable else "reconcile-gap",
            not durable,
            write=identifier,
            sequence=entry.get("sequence"),
            document=entry.get("document"),
            durable=durable,
            detail=(
                "Read back the acknowledged write and keep it in place; never "
                "delete or overwrite accepted work."
                if durable
                else "Acknowledged work is not proven durable; preserve it and "
                "escalate the gap before declaring the rollback complete."
            ),
        )
    if not writes:
        step("reconcile-writes", False, detail="No acknowledged write to reconcile.")

    step(
        "rollback-build",
        data["build_sha"] != target,
        source_build=data["build_sha"],
        target_build=target,
        detail=(
            "Return to the last known compatible application build. Database "
            "migrations are not rolled back; check the deploy runbook first."
        ),
    )

    checks = [
        "admissions_open is false",
        "every feature gate is off",
        "no pilot session remains active",
        "every acknowledged write is still present",
        "no acknowledged write was recreated or overwritten",
        "the running build equals rollback.last_known_good_sha",
    ]
    if gaps:
        checks.append("reconciliation gaps are reported, not silently dropped")
    step("verify", False, checks=checks, cutoff_sequence=cutoff)

    return {
        "dry_run": True,
        "ready": not gaps,
        "cutoff_sequence": cutoff,
        "source_build": data["build_sha"],
        "target_build": target,
        "cohort_max_accounts": config.get("cohort.max_accounts"),
        "accepted_writes": [entry.get("id") for entry in writes],
        "preserved_writes": [entry.get("id") for entry in writes],
        "reconcile_gaps": gaps,
        "steps": steps,
    }


# --------------------------------------------------------------------------
# Self-test: prove the record and the rollback fail closed.
# --------------------------------------------------------------------------
def rehearsal_config(base: dict[str, Any]) -> dict[str, Any]:
    """A synthetic approved record used only by --self-test and the tests."""
    config = dict(base)
    config["status"] = "approved"
    config["cohort.admissions_open"] = True
    config["cohort.admitted"] = 5
    for lane in MANDATORY_PROOFS:
        config[f"proof.{lane}.state"] = "pass"
        config[f"proof.{lane}.evidence"] = f"private:pilot/proofs/{lane}"
        config[f"proof.{lane}.approved_by"] = "security-lead"
        config[f"proof.{lane}.build"] = config["build.sha"]
        config[f"proof.{lane}.verified_at"] = "2026-12-14T10:00:00Z"
    config["feature.docs.enabled"] = True
    config["feature.sheets.enabled"] = True
    return config


def self_test() -> int:
    try:
        base = load_config(DEFAULT_CONFIG)
    except PilotConfigError as error:
        print(f"self-test: cannot load config: {error}", file=sys.stderr)
        return 1
    problems: list[str] = []
    now = REHEARSAL_NOW

    if validate(base, now):
        problems.append(f"shipped record is invalid: {validate(base, now)}")
    if enabled_features(base):
        problems.append("shipped proposed record enables a feature")
    if base.get("cohort.admissions_open") is not False:
        problems.append("shipped proposed record opens admissions")

    approved = rehearsal_config(base)
    if validate(approved, now):
        problems.append(f"synthetic approved record is invalid: {validate(approved, now)}")
    signals = Signals(
        build_sha=approved["build.sha"],
        fresh=True,
        within_limits=True,
        admitted=5,
        concurrent_sessions=7,
        concurrent_editors=2,
        ai_turns=1,
    )
    if not admit(approved, signals, now).allowed:
        problems.append("fresh in-ceiling admission was denied")
    if not feature_decision(approved, "docs", signals, now).allowed:
        problems.append("docs gate denied despite PASS proof")

    over_cap = dict(approved)
    over_cap["cohort.max_accounts"] = MAX_COHORT_ACCOUNTS + 1
    if not any("hard cap" in problem for problem in validate(over_cap, now)):
        problems.append("raised account cap was not rejected")

    too_many = dict(approved)
    too_many["cohort.accounts"] = [f"pilot-account-{index:02d}" for index in range(21)]
    if not any("above cohort.max_accounts" in problem for problem in validate(too_many, now)):
        problems.append("over-full cohort was not rejected")

    gate_off = dict(approved)
    gate_off["feature.docs.enabled"] = True
    gate_off["proof.office.state"] = "missing"
    if not any("without a PASS proof" in problem for problem in validate(gate_off, now)):
        problems.append("enabled feature without proof was not rejected")

    if admit(
        approved,
        Signals(
            build_sha=approved["build.sha"],
            fresh=False,
            within_limits=True,
            admitted=5,
        ),
        now,
    ).allowed:
        problems.append("stale signals admitted a new account")

    if admit(
        approved,
        Signals(
            build_sha="0" * 40,
            fresh=True,
            within_limits=True,
            admitted=5,
        ),
        now,
    ).allowed:
        problems.append("mismatched build admitted a new account")

    expired = now + timedelta(days=400)
    if not any("expired" in problem for problem in validate(approved, expired)):
        problems.append("expired pilot decision was accepted")

    stale = dict(approved)
    stale["rollback.rehearsed_at"] = "2026-01-01T00:00:00Z"
    if not any("stale" in problem for problem in validate(stale, now)):
        problems.append("stale rollback rehearsal was accepted")

    state = {
        "admissions_open": True,
        "features": {"docs": True, "sheets": True},
        "active_sessions": [
            {"id": "session-1", "accepted_sequence": 41},
            {"id": "session-2", "accepted_sequence": 42},
        ],
        "accepted_writes": [
            {"id": "write-1", "sequence": 40, "durable": True, "document": "doc-a"},
            {"id": "write-2", "sequence": 42, "durable": False, "document": "doc-b"},
        ],
        "build_sha": approved["build.sha"],
    }
    plan = rollback_plan(approved, state, now)
    if plan["cutoff_sequence"] != 42:
        problems.append("rollback cutoff did not capture the accepted sequence")
    if plan["preserved_writes"] != ["write-1", "write-2"]:
        problems.append("rollback did not preserve every acknowledged write")
    if plan["reconcile_gaps"] != ["write-2"]:
        problems.append("non-durable acknowledged write was not surfaced")
    if plan["ready"]:
        problems.append("rollback was declared ready with a reconciliation gap")
    action_names = " ".join(step["action"] for step in plan["steps"]).lower()
    if any(word in action_names for word in ("delete", "overwrite", "drop", "truncate")):
        problems.append("rollback plan contains a destructive action")
    if not any("never delete or overwrite" in (step.get("detail") or "").lower() for step in plan["steps"]):
        problems.append("rollback plan does not state that accepted work is preserved")
    if not any(step["action"] == "rollback-build" and step["target_build"] == approved["rollback.last_known_good_sha"] for step in plan["steps"]):
        problems.append("rollback did not target the last known good build")

    closed = {
        "admissions_open": False,
        "features": {},
        "active_sessions": [],
        "accepted_writes": state["accepted_writes"],
        "build_sha": approved["rollback.last_known_good_sha"],
    }
    second = rollback_plan(approved, closed, now)
    changed = {
        step["action"]
        for step in second["steps"]
        if step["changed"] and step["action"] in {"close-admissions", "pause-feature", "rollback-build"}
    }
    if changed:
        problems.append(f"rollback is not idempotent: {sorted(changed)} still change state")

    runtime = {
        "sha": approved["build.sha"],
        "image_digest": approved["build.image_digest"],
        "config_revision": approved["build.config_revision"],
        "observed_at": (now - timedelta(seconds=5)).isoformat(),
        "within_limits": True,
        "unresolved_integrity_incident": False,
        "concurrent_sessions": 1,
        "concurrent_editors": 1,
        "ai_turns": 0,
        "max_inflight_handlers_per_replica": 4,
        "max_inflight_handlers_deployment": 8,
        "accounts": {
            approved["cohort.accounts"][index]: f"00000000-0000-4000-8000-{index:012d}"
            for index in range(approved["cohort.admitted"])
        },
        "routes": [
            {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
            {"feature": "slides", "method": "GET", "path": "/api/slides/:id"},
            {"feature": "sheets", "method": "POST", "path": "/api/sheet/:id/save"},
        ],
    }
    try:
        policy = runtime_policy(approved, runtime, now)
    except PilotConfigError as error:
        problems.append(f"synthetic runtime policy was refused: {error}")
    else:
        if [(route["method"], route["path"]) for route in policy["routes"]] != [
            ("GET", "/api/docs/:id"),
            ("POST", "/api/sheet/:id/save"),
        ]:
            problems.append("runtime policy admitted a disabled feature route")
        issued = moment(policy["issued_at"])
        expires = moment(policy["expires_at"])
        if issued is None or expires is None or not 0 < (expires - issued).total_seconds() <= 60:
            problems.append("runtime policy is not short-lived")
        stale = dict(runtime)
        stale["observed_at"] = (now - timedelta(minutes=5)).isoformat()
        try:
            runtime_policy(approved, stale, now)
        except PilotConfigError:
            pass
        else:
            problems.append("stale deployment sample produced a runtime policy")

    if problems:
        for problem in problems:
            print(f"self-test: {problem}", file=sys.stderr)
        return 1
    print(
        "pilot cohort self-test: cap, gates, expiry and dry-run rollback fail closed"
    )
    return 0


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------
def _print_decision(decision: Decision) -> int:
    verdict = "ALLOW" if decision.allowed else "DENY"
    print(f"{verdict} {decision.reason}")
    return 0 if decision.allowed else 1


def _load_state(path: str | None) -> dict[str, Any]:
    if path is None:
        return {}
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except OSError as error:
        raise PilotConfigError([f"cannot read state {path}: {error}"]) from error
    except json.JSONDecodeError as error:
        raise PilotConfigError([f"{path}: {error}"]) from error
    if not isinstance(data, dict):
        raise PilotConfigError([f"{path}: state must be a JSON object"])
    return data


RUNTIME_POLICY_TTL = timedelta(seconds=60)
RUNTIME_METHODS = {"GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"}


def runtime_policy(
    config: dict[str, Any], state: dict[str, Any], now: datetime,
) -> dict[str, Any]:
    """Project an approved decision and measured deployment state for botserver.

    The operator supplies private account-to-UUID bindings for the admitted
    cohort and the reviewed route matrix. Use the router's exact path template,
    such as /api/docs/:id, rather than a prefix or guessed route alias.
    """
    problems = validate(config, now)
    if problems:
        raise PilotConfigError(problems)
    if config["status"] not in ("approved", "active") or not config["cohort.admissions_open"]:
        raise PilotConfigError(["pilot admissions are closed"])
    approved_at = moment(config["approved_at"])
    expires_at = moment(config["expires_at"])
    rehearsed_at = moment(config["rollback.rehearsed_at"])
    if approved_at is None or expires_at is None or rehearsed_at is None:
        raise PilotConfigError(["missing approval or rehearsal time"])
    approval_end = approved_at + timedelta(hours=config["approval_interval_hours"])
    rehearsal_end = rehearsed_at + timedelta(days=config["rollback.rehearsal_window_days"])
    if now < approved_at or now < rehearsed_at or now >= min(approval_end, rehearsal_end):
        raise PilotConfigError(["approval or rehearsal is not current"])
    for lane in MANDATORY_PROOFS:
        verified = moment(_proof(config, lane, "verified_at"))
        if verified is None or verified > now:
            raise PilotConfigError([f"proof {lane} has not been verified"])

    for field in ("sha", "image_digest", "config_revision"):
        if state.get(field) != config[f"build.{field}"]:
            raise PilotConfigError([f"deployment {field} does not match the decision"])
    observed = moment(state.get("observed_at"))
    if observed is None or observed > now or now >= observed + RUNTIME_POLICY_TTL:
        raise PilotConfigError(["deployment signal sample is stale or invalid"])
    if state.get("within_limits") is not True or state.get("unresolved_integrity_incident") is not False:
        raise PilotConfigError(["deployment signals do not permit pilot admissions"])
    for key, ceiling in (
        ("concurrent_sessions", "max_concurrent_sessions"),
        ("concurrent_editors", "max_concurrent_editors"),
        ("ai_turns", "max_ai_turns"),
    ):
        count = state.get(key)
        if not integer(count) or count >= config[f"cohort.{ceiling}"]:
            raise PilotConfigError([f"{key} is missing or reached its ceiling"])

    handler_limit = state.get("max_inflight_handlers_per_replica")
    deployment_limit = state.get("max_inflight_handlers_deployment")
    if not integer(deployment_limit) or not 1 <= deployment_limit <= 128:
        raise PilotConfigError(["max_inflight_handlers_deployment must be between 1 and 128"])
    if not integer(handler_limit) or not 1 <= handler_limit <= deployment_limit:
        raise PilotConfigError(["max_inflight_handlers_per_replica must be within the deployment cap"])

    accounts = state.get("accounts")
    if not isinstance(accounts, dict) or not accounts:
        raise PilotConfigError(["an enrolled pilot roster is required"])
    if len(accounts) != config["cohort.admitted"] or not accounts.keys() <= set(config["cohort.accounts"]):
        raise PilotConfigError(["enrolled accounts must match the approved count and nominations"])
    try:
        enrolled = {UUID(value) for value in accounts.values() if isinstance(value, str)}
    except ValueError as error:
        raise PilotConfigError(["invalid enrolled user UUID"]) from error
    if len(enrolled) != len(accounts) or any(user.int == 0 for user in enrolled):
        raise PilotConfigError(["each enrolled account requires a distinct non-nil user UUID"])

    routes = state.get("routes")
    if not isinstance(routes, list):
        raise PilotConfigError(["a reviewed feature route matrix is required"])
    allowed = []
    seen = set()
    for entry in routes:
        if not isinstance(entry, dict) or set(entry) != {"feature", "method", "path"}:
            raise PilotConfigError(["each feature route needs a feature, method and path"])
        feature, method, path = entry["feature"], entry["method"], entry["path"]
        if not all(isinstance(item, str) for item in (feature, method, path)):
            raise PilotConfigError(["route matrix fields must be strings"])
        if (feature not in FEATURES or method not in RUNTIME_METHODS
                or not path.startswith("/") or any(char in path for char in "?#*")
                or any(char.isspace() for char in path)):
            raise PilotConfigError(["invalid feature route or wildcard path"])
        if (method, path) in seen:
            raise PilotConfigError(["duplicate route in feature matrix"])
        seen.add((method, path))
        if config[f"feature.{feature}.enabled"] is True:
            if config[f"feature.{feature}.requested"] is not True:
                raise PilotConfigError([f"enabled feature {feature} was not requested"])
            allowed.append({"method": method, "path": path})

    return {
        "version": 1,
        "build": config["build.sha"],
        "image_digest": config["build.image_digest"],
        "config_revision": config["build.config_revision"],
        "issued_at": now.isoformat(),
        "expires_at": min(
            expires_at, approval_end, rehearsal_end, observed + RUNTIME_POLICY_TTL,
        ).isoformat(),
        "max_accounts": config["cohort.max_accounts"],
        "max_inflight_handlers_per_replica": handler_limit,
        "max_inflight_handlers_deployment": deployment_limit,
        "accounts": sorted(str(user) for user in enrolled),
        "routes": allowed,
    }


def _render_plan(plan: dict[str, Any]) -> None:
    print(
        f"rollback dry-run: cutoff sequence {plan['cutoff_sequence']}, "
        f"{plan['source_build']} -> {plan['target_build']}"
    )
    for index, step in enumerate(plan["steps"], start=1):
        flag = "apply" if step["changed"] else "keep "
        detail = step.get("detail") or ""
        target = step.get("feature") or step.get("session") or step.get("write") or ""
        suffix = f" [{target}]" if target else ""
        print(f"  {index:2d}. {flag} {step['action']}{suffix} — {detail}")
    if plan["reconcile_gaps"]:
        print(
            "  reconciliation gaps (preserved, escalated): "
            + ", ".join(plan["reconcile_gaps"])
        )
        print("  REHEARSAL BLOCKED: acknowledged work did not reconcile.")
    else:
        print("  REHEARSAL PASS: accepted work is preserved and reconciled.")
    print("  no state was changed: this is a rehearsal.")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Pilot cohort, feature gates and rehearsed rollback (#3775)"
    )
    parser.add_argument("--config", default=str(DEFAULT_CONFIG))
    parser.add_argument("--now", help="ISO-8601 clock override for rehearsals")
    parser.add_argument("--self-test", action="store_true", help="prove the gate fails closed")
    parser.add_argument("--json", action="store_true", help="JSON output for plans/decisions")
    sub = parser.add_subparsers(dest="command")

    sub.add_parser("validate", help="validate the decision record")
    runtime_parser = sub.add_parser("runtime-policy", help="emit an expiring botserver policy")
    runtime_parser.add_argument("--state", required=True, help="trusted deployment sample and roster JSON")

    admit_parser = sub.add_parser("admit", help="evaluate the cohort admission gate")
    admit_parser.add_argument("--json", action="store_true", default=argparse.SUPPRESS)
    admit_parser.add_argument("--build", default="")
    admit_parser.add_argument("--fresh", action="store_true")
    admit_parser.add_argument("--within-limits", action="store_true")
    admit_parser.add_argument("--integrity-incident", action="store_true")
    admit_parser.add_argument("--admitted", type=int, default=0)
    admit_parser.add_argument("--sessions", type=int, default=0)
    admit_parser.add_argument("--editors", type=int, default=0)
    admit_parser.add_argument("--ai-turns", type=int, default=0)

    gate_parser = sub.add_parser("gate", help="evaluate one feature gate")
    gate_parser.add_argument("--json", action="store_true", default=argparse.SUPPRESS)
    gate_parser.add_argument("--feature", required=True, choices=sorted(FEATURES))
    gate_parser.add_argument("--build", default=None)
    gate_parser.add_argument("--fresh", action="store_true")
    gate_parser.add_argument("--integrity-incident", action="store_true")

    rollback_parser = sub.add_parser("rollback", help="rehearse the rollback plan")
    rollback_parser.add_argument("--json", action="store_true", default=argparse.SUPPRESS)
    rollback_parser.add_argument("--dry-run", action="store_true")
    rollback_parser.add_argument("--state", help="JSON snapshot of admissions, features and accepted work")
    rollback_parser.add_argument(
        "--apply",
        action="store_true",
        help="refused: this script intentionally cannot mutate production",
    )

    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()

    try:
        config = load_config(args.config)
    except PilotConfigError as error:
        for problem in error.problems:
            print(problem, file=sys.stderr)
        return 2

    now = moment(args.now) if args.now else None
    if args.now and now is None:
        print("--now must be an ISO-8601 timestamp", file=sys.stderr)
        return 2

    command = args.command or "validate"
    if command == "validate":
        problems = validate(config, now)
        if problems:
            print("pilot cohort validation failed:", file=sys.stderr)
            for problem in problems:
                print(f"  - {problem}", file=sys.stderr)
            return 1
        print(
            "pilot cohort: PASS — "
            f"cap {config.get('cohort.max_accounts')}, "
            f"{len(enabled_features(config))} feature gate(s) enabled, "
            f"rollback rehearsed at {config.get('rollback.rehearsed_at')}"
        )
        return 0

    if command == "runtime-policy":
        if args.now:
            print("--now is not supported for runtime policies", file=sys.stderr)
            return 2
        try:
            policy = runtime_policy(config, _load_state(args.state), datetime.now(timezone.utc))
        except PilotConfigError as error:
            for problem in error.problems:
                print(problem, file=sys.stderr)
            return 1
        print(json.dumps(policy))
        return 0

    if command == "admit":
        decision = admit(
            config,
            Signals(
                build_sha=args.build,
                fresh=args.fresh,
                within_limits=args.within_limits,
                unresolved_integrity_incident=args.integrity_incident,
                admitted=args.admitted,
                concurrent_sessions=args.sessions,
                concurrent_editors=args.editors,
                ai_turns=args.ai_turns,
            ),
            now,
        )
        if args.json:
            print(json.dumps({"allowed": decision.allowed, "reason": decision.reason}))
        return _print_decision(decision)

    if command == "gate":
        signals = None
        if args.build is not None or args.fresh or args.integrity_incident:
            signals = Signals(
                build_sha=args.build or "",
                fresh=args.fresh,
                within_limits=True,
                unresolved_integrity_incident=args.integrity_incident,
            )
        decision = feature_decision(config, args.feature, signals, now)
        if args.json:
            print(
                json.dumps(
                    {
                        "feature": args.feature,
                        "allowed": decision.allowed,
                        "reason": decision.reason,
                    }
                )
            )
        return _print_decision(decision)

    if command == "rollback":
        if args.apply or not args.dry_run:
            print(
                "rollback is dry-run only; pass --dry-run (no production mutation)",
                file=sys.stderr,
            )
            return 2
        try:
            state = _load_state(args.state)
            plan = rollback_plan(config, state, now)
        except PilotConfigError as error:
            for problem in error.problems:
                print(problem, file=sys.stderr)
            return 2
        if args.json:
            print(json.dumps(plan, indent=2, sort_keys=True))
        else:
            _render_plan(plan)
        return 0 if plan["ready"] else 1

    parser.error(f"unknown command: {command}")
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
