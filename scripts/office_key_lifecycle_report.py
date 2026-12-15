#!/usr/bin/env python3
"""Rows and reports for the #3721 key-lifecycle verifier."""

from __future__ import annotations

import copy
import json
import subprocess
from pathlib import Path
from typing import Any

from office_key_lifecycle_core import (
    CONTROL_EVIDENCE,
    DEFAULT_EVIDENCE,
    FAIL,
    GAP,
    ISSUE,
    PASS,
    REQUIRED_CHECKS,
    ROOT,
    SOURCE_MARKERS,
    SUPPORT,
    UNRUN,
    EvidenceError,
)
from office_key_lifecycle_drill import DrillResult, run_drill
from office_key_lifecycle_validate import validate_control, validate_evidence


def detect_build(root: Path = ROOT) -> dict[str, Any]:
    """Read the checkout's revision and dirty state without network access."""
    def git(*args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["git", "-C", str(root), *args],
            capture_output=True,
            text=True,
            timeout=15,
        )

    try:
        revision_proc = git("rev-parse", "--short=12", "HEAD")
        revision = revision_proc.stdout.strip() if revision_proc.returncode == 0 else ""
        status_proc = git("status", "--porcelain")
        dirty = bool(status_proc.stdout.strip()) if status_proc.returncode == 0 else None
    except (OSError, subprocess.SubprocessError):
        revision, dirty = "", None
    return {"revision": revision or "unknown", "dirty": dirty}


def source_contract(root: Path = ROOT) -> tuple[str, str]:
    missing: list[str] = []
    checked = 0
    for relative, markers in SOURCE_MARKERS.items():
        path = root / relative
        try:
            text = path.read_text(encoding="utf-8", errors="ignore")
        except OSError as error:
            missing.append(f"{relative}: unreadable ({error})")
            continue
        checked += 1
        for marker in markers:
            if marker not in text:
                missing.append(f"{relative}: missing marker {marker!r}")
    if missing:
        return FAIL, "; ".join(missing)
    return SUPPORT, f"{checked} source file(s) carry the key lifecycle markers; not executed (cargo out of scope)"


def rows_for(
    run: bool,
    drill: DrillResult | None,
    evidence_path: Path,
    control_path: Path,
    build: dict[str, Any],
    root: Path,
    strict_match: bool,
) -> list[dict[str, str]]:
    rows: list[dict[str, str]] = []
    checks = {item["id"]: item for item in (drill.checks if drill else [])}
    for check_id in REQUIRED_CHECKS:
        if not run:
            rows.append(
                {
                    "id": check_id,
                    "title": f"drill check {check_id}",
                    "status": UNRUN,
                    "detail": "not executed (pass --run to execute the offline drill)",
                }
            )
            continue
        item = checks.get(check_id)
        if item is None:
            rows.append(
                {
                    "id": check_id,
                    "title": f"drill check {check_id}",
                    "status": FAIL,
                    "detail": "the drill did not report this required check",
                }
            )
        else:
            rows.append(
                {
                    "id": check_id,
                    "title": f"drill check {check_id}",
                    "status": item["status"],
                    "detail": item["detail"],
                }
            )

    if not run:
        rows.append(
            {
                "id": "evidence.machine-transcript",
                "title": "persisted key-lifecycle transcript",
                "status": UNRUN,
                "detail": f"not checked; run --run with {evidence_path}",
            }
        )
        rows.append(
            {
                "id": "control.reviewed-record-3727",
                "title": "reviewed #3727 control record",
                "status": UNRUN,
                "detail": f"not checked; run --run with {control_path}",
            }
        )
    else:
        evidence: dict[str, Any] | None = None
        if not evidence_path.is_file():
            rows.append(
                {
                    "id": "evidence.machine-transcript",
                    "title": "persisted key-lifecycle transcript",
                    "status": GAP,
                    "detail": f"missing evidence record {evidence_path}; run --run --write-evidence <path>",
                }
            )
        else:
            try:
                loaded = json.loads(evidence_path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError) as error:
                rows.append(
                    {
                        "id": "evidence.machine-transcript",
                        "title": "persisted key-lifecycle transcript",
                        "status": GAP,
                        "detail": f"evidence record is unreadable: {error}",
                    }
                )
            else:
                status, detail = validate_evidence(loaded, build, drill if strict_match else None)
                rows.append(
                    {
                        "id": "evidence.machine-transcript",
                        "title": "persisted key-lifecycle transcript",
                        "status": status,
                        "detail": detail,
                    }
                )
                if isinstance(loaded, dict):
                    evidence = loaded

        if not control_path.is_file():
            rows.append(
                {
                    "id": "control.reviewed-record-3727",
                    "title": "reviewed #3727 control record",
                    "status": GAP,
                    "detail": f"missing control record {control_path}; this script does not manufacture it",
                }
            )
        else:
            try:
                control = json.loads(control_path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError) as error:
                rows.append(
                    {
                        "id": "control.reviewed-record-3727",
                        "title": "reviewed #3727 control record",
                        "status": GAP,
                        "detail": f"control record is unreadable: {error}",
                    }
                )
            else:
                status, detail = validate_control(control, build, evidence)
                rows.append(
                    {
                        "id": "control.reviewed-record-3727",
                        "title": "reviewed #3727 control record",
                        "status": status,
                        "detail": detail,
                    }
                )

    status, detail = source_contract(root)
    rows.append(
        {
            "id": "source.rust-contract",
            "title": "shipped Rust key-lifecycle markers",
            "status": status,
            "detail": detail,
        }
    )
    rows.append(
        {
            "id": "shipped.runtime",
            "title": "shipped Rust implementation executed",
            "status": SUPPORT,
            "detail": (
                "not executed: cargo and browser are out of scope; the drill proves the model, "
                "not the binary. This is a stated limitation, not a pass."
            ),
        }
    )
    return rows


def summarize(rows: list[dict[str, str]]) -> dict[str, Any]:
    counts = {
        "rows": len(rows),
        "pass": sum(row["status"] == PASS for row in rows),
        "fail": sum(row["status"] == FAIL for row in rows),
        "gap": sum(row["status"] == GAP for row in rows),
        "unrun": sum(row["status"] == UNRUN for row in rows),
        "support": sum(row["status"] == SUPPORT for row in rows),
    }
    gaps = [row["id"] for row in rows if row["status"] in (GAP, UNRUN)]
    fails = [row["id"] for row in rows if row["status"] == FAIL]
    if fails:
        result = "FAIL"
    elif gaps:
        result = "NOT PROVEN"
    else:
        result = "PASS"
    return {"counts": counts, "gap_list": gaps, "fail_list": fails, "result": result}


def render_text(report: dict[str, Any]) -> str:
    build = report.get("build", {})
    dirty = {True: "dirty", False: "clean", None: "dirty state unknown"}.get(build.get("dirty"), "unknown")
    drill = report.get("drill")
    lines = [
        f"Protected Office artifact key lifecycle — #{ISSUE}",
        f"build: {build.get('revision', 'unknown')} ({dirty}) | mode: offline (no cargo, no browser, no network)",
        "drill: "
        + (
            f"{drill['passed']}/{drill['checks']} checks passed"
            if drill
            else "not executed (pass --run)"
        ),
        "evidence: " + str(report.get("evidence_path", "?")),
        "control:  " + str(report.get("control_path", "?")),
        "-" * 78,
    ]
    for row in report["rows"]:
        lines.append(f"[{row['status']:<7}] {row['id']}")
        lines.append(f"          {row['detail']}")
    counts = report["counts"]
    lines.append("-" * 78)
    lines.append(
        "SUMMARY: rows={rows} pass={pass} fail={fail} gap={gap} unrun={unrun} support={support}".format(**counts)
    )
    if report["fail_list"]:
        lines.append("FAILS:")
        lines.extend(f"  - {item}" for item in report["fail_list"])
    if report["gap_list"]:
        lines.append("GAPS:")
        lines.extend(f"  - {item}" for item in report["gap_list"])
    lines.append(f"RESULT: {report['result']}")
    return "\n".join(lines)


def evaluate(
    root: Path = ROOT,
    *,
    run: bool = False,
    build: dict[str, Any] | None = None,
    evidence_path: Path | None = None,
    control_path: Path | None = None,
    write_evidence: Path | None = None,
    force: bool = False,
    strict_match: bool = True,
) -> dict[str, Any]:
    root = root.resolve()
    build = build or detect_build(root)
    explicit_evidence = evidence_path is not None
    if evidence_path is not None and not evidence_path.is_absolute():
        evidence_path = root / evidence_path
    if control_path is not None and not control_path.is_absolute():
        control_path = root / control_path
    drill: DrillResult | None = None
    if run:
        drill = run_drill(build)
        if write_evidence is not None:
            write_evidence = write_evidence if write_evidence.is_absolute() else root / write_evidence
            write_evidence_file(write_evidence, drill.evidence, force=force)
    if evidence_path is None:
        evidence_path = write_evidence if (write_evidence is not None and not explicit_evidence) else (root / DEFAULT_EVIDENCE)
    if control_path is None:
        control_path = root / CONTROL_EVIDENCE
    rows = rows_for(run, drill, evidence_path, control_path, build, root, strict_match)
    report = {
        "issue": ISSUE,
        "schema": "office-key-lifecycle-report-v1",
        "mode": "offline" if run else "validate-only",
        "build": copy.deepcopy(build),
        "evidence_path": str(evidence_path),
        "control_path": str(control_path),
        "drill": (
            {
                "checks": len(drill.checks),
                "passed": sum(item["status"] == PASS for item in drill.checks),
                "status": drill.evidence.get("status"),
                "run_id": drill.evidence.get("run_id"),
                "journal_head": drill.evidence.get("journal", {}).get("head"),
            }
            if drill
            else None
        ),
        "rows": rows,
        **summarize(rows),
    }
    return report


def write_evidence_file(path: Path, evidence: dict[str, Any], *, force: bool = False) -> None:
    if path.exists() and not force:
        raise EvidenceError(f"{path} already exists; pass --force to replace evidence")
    path.parent.mkdir(parents=True, exist_ok=True)
    record = copy.deepcopy(evidence)
    try:
        relative = path.resolve().relative_to(ROOT)
        record["evidence_ref"] = f"repo:{relative}"
    except ValueError:
        record["evidence_ref"] = f"private:{path.resolve()}"
    path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n", encoding="utf-8")


