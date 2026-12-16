#!/usr/bin/env python3
"""Fail-closed validation of the #3721 machine transcript and control record."""

from __future__ import annotations

import re
from typing import Any

from office_key_lifecycle_core import (
    ARTIFACT_TYPES,
    CONTROL_SCHEMA,
    FAIL,
    GAP,
    ISSUE,
    PASS,
    REQUIRED_CHECKS,
    REQUIRED_OPS,
    SCHEMA,
    SECRET_FIELD_NAMES,
    SHA256_RE,
    Journal,
    _all_keys,
    parse_iso,
)


def _evidence_shape(data: Any) -> tuple[list[str], list[str]]:
    gaps: list[str] = []
    fails: list[str] = []
    if not isinstance(data, dict):
        return ["evidence must be a JSON object"], fails
    if data.get("schema") != SCHEMA:
        gaps.append(f"schema must be {SCHEMA!r}")
    if data.get("issue") != ISSUE:
        gaps.append(f"issue must be {ISSUE}")
    if data.get("measured") is not True:
        gaps.append("measured must be true")
    if not isinstance(data.get("control"), str) or not data["control"].strip():
        gaps.append("control must name the protected artifact lifecycle")
    run_id = data.get("run_id")
    if not isinstance(run_id, str) or not re.fullmatch(r"[0-9a-f-]{36}", run_id):
        gaps.append("run_id must be a UUID")
    try:
        parse_iso(str(data.get("generated_at", "")))
    except ValueError:
        gaps.append("generated_at must be an ISO-8601 UTC timestamp")

    build = data.get("build")
    if not isinstance(build, dict):
        gaps.append("build must be an object")
    else:
        if not isinstance(build.get("revision"), str) or not build["revision"].strip() or build["revision"] == "unknown":
            gaps.append("build.revision must name the evaluated build")
        if build.get("dirty") is not False:
            gaps.append("build.dirty must be false")
    if data.get("status") != PASS:
        fails.append(f"status is {data.get('status')!r}, not 'pass'")

    artifacts = data.get("artifacts")
    if not isinstance(artifacts, list) or not artifacts:
        gaps.append("artifacts must be a non-empty list")
    else:
        kinds = {item.get("kind") for item in artifacts if isinstance(item, dict)}
        if not set(ARTIFACT_TYPES).issubset(kinds):
            gaps.append("artifacts must cover DOCX, XLSX and PPTX")
        for item in artifacts:
            if not isinstance(item, dict):
                gaps.append("artifact entries must be objects")
                continue
            for field_name in ("id", "kind", "dek_id", "plaintext_sha256", "ciphertext_sha256"):
                if not isinstance(item.get(field_name), str) or not item[field_name]:
                    gaps.append(f"artifact missing {field_name}")
            for field_name in ("plaintext_sha256", "ciphertext_sha256"):
                if not SHA256_RE.match(str(item.get(field_name, ""))):
                    gaps.append(f"artifact {field_name} is not a SHA-256 digest")

    keys = data.get("keys")
    if not isinstance(keys, list) or not keys:
        gaps.append("keys must describe generated and retired keys")
    else:
        purposes = {item.get("purpose") for item in keys if isinstance(item, dict)}
        if not {"kek", "dek"}.issubset(purposes):
            gaps.append("keys must include KEK and DEK metadata")
        if not any(isinstance(item, dict) and item.get("state") == "retired" for item in keys):
            gaps.append("keys must record the retired key tombstones")
        for item in keys:
            if not isinstance(item, dict):
                continue
            if item.get("state") == "retired" and item.get("material_destroyed") is not True:
                gaps.append("every retired key must record material_destroyed=true")

    operations = data.get("operations")
    journal = data.get("journal")
    if not isinstance(operations, list) or not operations:
        gaps.append("operations must contain the executed journal")
    else:
        problems = Journal("1970-01-01T00:00:00Z").verify(operations)
        gaps.extend(f"journal: {problem}" for problem in problems)
        ops = {entry.get("op") for entry in operations if isinstance(entry, dict)}
        missing = sorted(set(REQUIRED_OPS) - ops)
        if missing:
            gaps.append(f"operations missing: {', '.join(missing)}")
        refused = [
            entry
            for entry in operations
            if isinstance(entry, dict)
            and entry.get("op") == "retire"
            and entry.get("result") == "refused"
        ]
        if len(refused) < 2:
            gaps.append("operations must record at least two refused retirements")
        if not isinstance(journal, dict):
            gaps.append("journal must be an object")
        else:
            if journal.get("entries") != len(operations):
                gaps.append("journal.entries must match the operation count")
            head = operations[-1].get("digest") if isinstance(operations[-1], dict) else None
            if journal.get("head") != head:
                gaps.append("journal.head must be the last operation digest")
            if journal.get("verified") is not True:
                gaps.append("journal.verified must be true")

    checks = data.get("checks")
    if not isinstance(checks, list) or not checks:
        gaps.append("checks must contain the drill results")
    else:
        ids = {item.get("id") for item in checks if isinstance(item, dict)}
        missing_checks = sorted(set(REQUIRED_CHECKS) - ids)
        if missing_checks:
            gaps.append(f"checks missing: {', '.join(missing_checks)}")
        for item in checks:
            if isinstance(item, dict) and item.get("status") != PASS:
                fails.append(f"check {item.get('id')} is {item.get('status')!r}")

    if not isinstance(data.get("evidence_ref"), str) or not data["evidence_ref"].startswith(
        ("private:", "restricted:", "repo:")
    ):
        gaps.append("evidence_ref must start with private:, restricted: or repo:")

    for key in _all_keys(data):
        if key in SECRET_FIELD_NAMES:
            gaps.append(f"evidence must not contain a {key!r} field")
    return gaps, fails


def validate_evidence(
    data: Any,
    build: dict[str, Any] | None = None,
    drill: DrillResult | None = None,
) -> tuple[str, str]:
    """Validate a machine transcript. ``drill`` makes stale records a GAP."""
    gaps, fails = _evidence_shape(data)
    if isinstance(data, dict) and build is not None:
        declared = data.get("build") if isinstance(data.get("build"), dict) else {}
        if build.get("revision") in (None, "", "unknown"):
            gaps.append("this checkout has no usable git revision")
        elif declared.get("revision") != build.get("revision"):
            gaps.append(
                f"record build {declared.get('revision')!r} != evaluated build {build.get('revision')!r}"
            )
        if drill is not None:
            current = drill.evidence
            checks = data.get("checks") if isinstance(data.get("checks"), list) else []
            if data.get("run_id") != current.get("run_id"):
                gaps.append("record is from another drill run; re-run with --write-evidence")
            journal = data.get("journal")
            recorded_head = journal.get("head") if isinstance(journal, dict) else None
            if recorded_head != current.get("journal", {}).get("head"):
                gaps.append("record journal head does not match this drill")
            if len(checks) != len(current.get("checks", [])):
                gaps.append("record check count does not match this drill")
    if fails:
        return FAIL, "; ".join(fails)
    if gaps:
        return GAP, "; ".join(gaps)
    return PASS, "machine transcript is complete and self-consistent"


def validate_control(
    data: Any,
    build: dict[str, Any] | None,
    evidence: dict[str, Any] | None,
) -> tuple[str, str]:
    """Validate the reviewed control record against a machine transcript.

    Beyond the #3727 control schema, this requires ``drill_digest`` to equal the
    transcript's journal head and ``method`` to name this verifier. A record that
    merely says ``status: pass`` is an assertion, not evidence that a drill ran.
    """
    gaps: list[str] = []
    fails: list[str] = []
    if not isinstance(data, dict):
        return GAP, "control record must be a JSON object"
    if data.get("schema") != CONTROL_SCHEMA:
        gaps.append(f"schema must be {CONTROL_SCHEMA!r}")
    if data.get("issue") != ISSUE:
        gaps.append(f"issue must be {ISSUE}")
    if not isinstance(data.get("control"), str) or not data["control"].strip():
        gaps.append("control must name the control")
    if not isinstance(data.get("owner"), str) or not data["owner"].strip():
        gaps.append("owner must name the accountable reviewer")
    if not isinstance(data.get("method"), str) or "office_key_lifecycle_3721" not in data["method"]:
        gaps.append("method must name scripts/office_key_lifecycle_3721.py")
    try:
        parse_iso(str(data.get("reviewed_at", "")))
    except ValueError:
        gaps.append("reviewed_at must be an ISO-8601 UTC timestamp")
    if data.get("status") != "pass":
        gaps.append("status must be pass")
    ref = data.get("evidence_ref")
    if not isinstance(ref, str) or not ref.startswith(("private:", "restricted:")):
        gaps.append("control evidence_ref must start with private: or restricted:")
    if not isinstance(data.get("build"), dict):
        gaps.append("build must be an object")
    else:
        revision = data["build"].get("revision")
        if not isinstance(revision, str) or not revision or revision == "unknown":
            gaps.append("build.revision must name the evaluated build")
        elif build is not None and build.get("revision") not in (None, "", "unknown"):
            if revision != build["revision"]:
                gaps.append(f"control build {revision!r} != evaluated build {build['revision']!r}")
        if data["build"].get("dirty") is not False:
            gaps.append("control build.dirty must be false")

    drill_digest = data.get("drill_digest")
    expected = None
    if isinstance(evidence, dict):
        journal = evidence.get("journal")
        if isinstance(journal, dict):
            expected = journal.get("head")
    if not isinstance(drill_digest, str) or not SHA256_RE.match(drill_digest):
        gaps.append("drill_digest must bind the machine transcript's journal head")
    elif expected is not None and drill_digest != expected:
        fails.append("drill_digest does not match the machine transcript")
    elif expected is None:
        gaps.append("drill_digest cannot be checked without a machine transcript")
    if fails:
        return FAIL, "; ".join(fails)
    if gaps:
        return GAP, "; ".join(gaps)
    return PASS, "reviewed control record binds this drill on this build"


