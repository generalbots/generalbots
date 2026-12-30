#!/usr/bin/env python3
"""Deterministic product-lifecycle plan/certification harness for #4245.

Offline planning mode (default/--dry-run) maps the pinned botsampledocs corpus
to the product lifecycle stages:

    open -> noedit_save -> edit_save -> restart_reopen -> export

The plan is deterministic, contains no secrets, and never marks a stage or
case as verified. Live drivers execute the API/browser CDP contract and submit
their observations with --observations; this script validates hashes, semantic
diffs and manifest edit allowances, then reports one honest per-case outcome:
open_verified, round_trip_verified, protected_read_only, failed or not_run.

Usage:
  python3 scripts/office_corpus_certify.py [--root DIR] [--out FILE]
  python3 scripts/office_corpus_certify.py --observations FILE [--out FILE]

Exit codes: 0 valid plan/report, 1 validation error (including fake pass),
2 usage/unreadable input, 3 --require-all-round-trip not satisfied.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import sys

SCHEMA_VERSION = 1
TOOL = "office-corpus-certify"
ISSUE = 4245
CORPUS = "botsampledocs"
LIFECYCLE_STAGES = ["open", "noedit_save", "edit_save", "restart_reopen", "export"]
OUTCOME_ENUMS = [
    "open_verified",
    "round_trip_verified",
    "protected_read_only",
    "failed",
    "not_run",
]
STAGE_STATUS_ENUMS = [
    "verified",
    "failed",
    "blocked_read_only",
    "not_run",
    "not_applicable",
]
HEX64 = re.compile(r"^[0-9a-f]{64}$")
TOP_KEYS = {"schema_version", "kind", "issue", "corpus", "revision", "driver", "cases"}
DRIVER_KEYS = {"kind", "build_commit"}
CASE_KEYS = {"id", "pristine_after_sha256", "stages"}
STAGE_KEYS = {"status", "evidence"}
EVIDENCE_KEYS = {
    "http_status",
    "product_id",
    "input_sha256",
    "output_sha256",
    "reopened_sha256",
    "observed_deltas",
    "allowance_ok",
    "pristine_unchanged",
    "persisted_matches_edit",
    "format",
    "degraded",
    "refused",
    "write_blocked",
    "original_preserved",
    "failure_kind",
    "error_code",
}
STAGE_REQUIRED_EVIDENCE = {
    "open": [
        "http_status",
        "product_id",
        "input_sha256",
        "output_sha256",
        "observed_deltas",
        "allowance_ok",
        "pristine_unchanged",
    ],
    "noedit_save": [
        "http_status",
        "input_sha256",
        "output_sha256",
        "observed_deltas",
        "allowance_ok",
        "pristine_unchanged",
    ],
    "edit_save": [
        "http_status",
        "input_sha256",
        "output_sha256",
        "observed_deltas",
        "allowance_ok",
        "pristine_unchanged",
    ],
    "restart_reopen": [
        "http_status",
        "input_sha256",
        "output_sha256",
        "observed_deltas",
        "allowance_ok",
        "pristine_unchanged",
        "persisted_matches_edit",
    ],
    "export": [
        "http_status",
        "input_sha256",
        "output_sha256",
        "observed_deltas",
        "allowance_ok",
        "pristine_unchanged",
        "format",
        "degraded",
        "refused",
    ],
}

APP_CONTRACTS = {
    "docx": {
        "app": "docs",
        "route": "/suite/docs/docs.html?id=<product_id>",
        "root_selector": "#docs-app",
        "save_control": "docs toolbar Save/title-blur save control (proper save route)",
        "import": "POST /api/docs/import (multipart field file=<case source>)",
        "load": "GET /api/docs/load?id=<product_id>",
        "save": "POST /api/docs/save with unchanged title/model (autosave allowed only if save completes without refusing or dropping package parts)",
        "edit": "Apply only edit.allowed_deltas (e.g. POST /api/docs/docx/story-patch or editor typing that produces exactly the same token change)",
        "reopen": "GET /api/docs/load?id=<product_id> after service restart/cold browser context",
        "package_capture": "GET /api/docs/export/docx?id=<product_id>",
        "export": "GET /api/docs/export/docx?id=<product_id>; require 2xx, preserved package fidelity (not degraded/refused), and allowed deltas only",
    },
    "xlsx": {
        "app": "sheet",
        "route": "/suite/sheet/sheet.html?id=<product_id>",
        "root_selector": "#sheet-app",
        "save_control": "#saveSheetBtn",
        "import": "POST /api/sheet/import (multipart field file=<case source>)",
        "load": "GET /api/sheet/load?id=<product_id>",
        "save": "POST /api/sheet/save JSON {id:<product_id>, name:<unchanged name>, action:\"save\"}; require success and fidelity != not_written",
        "edit": "Apply only edit.allowed_deltas (e.g. update the recorded cell through POST /api/sheet/cell or the grid, flush, then save)",
        "reopen": "GET /api/sheet/load?id=<product_id> after service restart/cold browser context",
        "package_capture": "POST /api/sheet/export JSON {id:<product_id>, format:\"xlsx\"}",
        "export": "POST /api/sheet/export JSON {id:<product_id>, format:\"xlsx\"}; require 2xx, non-empty XLSX, and allowed deltas only",
    },
    "pptx": {
        "app": "slides",
        "route": "/suite/slides/slides.html?id=<product_id>",
        "root_selector": "#slides-app",
        "save_control": "#slidesSaveBtn",
        "import": "POST /api/slides/import (multipart field file=<case source>)",
        "load": "GET /api/slides/load?id=<product_id>",
        "save": "Ordinary save: require visible #slidesSaveBtn, click it or press Ctrl+S -> POST /api/slides/save JSON {id:<product_id>, name:<unchanged name>} with CSRF header, success=true and fidelity != not_written; missing #slidesSaveBtn fails the stage",
        "edit": "Apply only edit.allowed_deltas (e.g. POST /api/slides/element/update or canvas text edit on slide 2) then ordinary save",
        "reopen": "GET /api/slides/load?id=<product_id> after service restart/cold browser context",
        "package_capture": "POST /api/slides/export JSON {id:<product_id>, format:\"pptx\", revision:<current revision>}",
        "export": "POST /api/slides/export JSON {id:<product_id>, format:\"pptx\", revision:<current revision>}; require 2xx, non-empty PPTX, no degraded/refused fidelity, allowed deltas only",
    },
}
APP_BY_FORMAT = {"docx": "docs", "xlsx": "sheet", "pptx": "slides"}


class CertifyError(Exception):
    pass


def sha256_file(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_json(path: pathlib.Path, label: str):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise CertifyError(f"cannot read {label} ({path}): {error}")
    except json.JSONDecodeError as error:
        raise CertifyError(f"invalid JSON in {label} ({path}): {error}")


def is_int(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def canonical(value) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def allow_observed(observed, allowed) -> bool:
    if not isinstance(observed, list) or not isinstance(allowed, list):
        return False
    if not all(isinstance(item, dict) for item in observed + allowed):
        return False
    return sorted(canonical(item) for item in observed) == sorted(
        canonical(item) for item in allowed
    )


def load_corpus(root: pathlib.Path, manifest_path: pathlib.Path, matrix_path: pathlib.Path):
    manifest = read_json(manifest_path, "manifest")
    matrix = read_json(matrix_path, "matrix")
    if manifest.get("schema_version") != SCHEMA_VERSION:
        raise CertifyError("manifest.schema_version must be 1")
    if manifest.get("corpus") != CORPUS or manifest.get("epic") != ISSUE:
        raise CertifyError("manifest must be corpus botsampledocs with epic 4245")
    if manifest.get("issue") not in (ISSUE, 4246):
        raise CertifyError("manifest.issue must be the #4245/#4246 corpus issue")
    revision = manifest.get("revision")
    if not isinstance(revision, str) or not revision:
        raise CertifyError("manifest.revision is required")
    if matrix.get("schema_version") != SCHEMA_VERSION:
        raise CertifyError("matrix.schema_version must be 1")
    if matrix.get("corpus") != CORPUS or matrix.get("revision") != revision:
        raise CertifyError("matrix corpus/revision must match manifest")
    if matrix.get("issue") != ISSUE:
        raise CertifyError("matrix.issue must be 4245")
    matrix_by_id = {}
    for row in matrix.get("cases", []):
        if isinstance(row, dict) and isinstance(row.get("id"), str):
            matrix_by_id[row["id"]] = row
    cases = []
    seen = set()
    for case in manifest.get("cases", []):
        if not isinstance(case, dict):
            raise CertifyError("manifest.cases entries must be objects")
        cid = case.get("id")
        if not isinstance(cid, str) or not cid:
            raise CertifyError("manifest case missing id")
        if cid in seen:
            raise CertifyError(f"duplicate manifest case id {cid}")
        seen.add(cid)
        fmt = case.get("format")
        if fmt not in APP_CONTRACTS:
            raise CertifyError(f"{cid}: unsupported format {fmt!r}")
        source = case.get("source")
        if not isinstance(source, dict):
            raise CertifyError(f"{cid}: source is missing")
        rel = source.get("local_path")
        sha = source.get("sha256")
        if not isinstance(rel, str) or rel.startswith("/") or ".." in pathlib.PurePosixPath(rel).parts:
            raise CertifyError(f"{cid}: unsafe source.local_path {rel!r}")
        if not isinstance(sha, str) or not HEX64.match(sha):
            raise CertifyError(f"{cid}: invalid source.sha256")
        source_path = root / rel
        if not source_path.is_file():
            raise CertifyError(f"{cid}: missing pinned source {rel}")
        actual = sha256_file(source_path)
        if actual != sha:
            raise CertifyError(f"{cid}: source hash mismatch: expected {sha}, actual {actual}")
        if is_int(source.get("bytes")) and source_path.stat().st_size != source["bytes"]:
            raise CertifyError(f"{cid}: source byte length mismatch")
        row = matrix_by_id.get(cid)
        if row is None:
            raise CertifyError(f"matrix missing case {cid}")
        if row.get("format") != fmt:
            raise CertifyError(f"{cid}: matrix format mismatch")
        if row.get("input_sha256") != sha:
            raise CertifyError(f"{cid}: matrix input_sha256 differs from manifest source pin")
        edit = case.get("edit") if isinstance(case.get("edit"), dict) else {}
        allowed = edit.get("allowed_deltas", [])
        if not isinstance(allowed, list) or not all(isinstance(d, dict) for d in allowed):
            raise CertifyError(f"{cid}: edit.allowed_deltas must be a list of objects")
        applied = edit.get("applied") is True
        if applied and not allowed:
            raise CertifyError(f"{cid}: edited case has no allowed_deltas declaration")
        if not applied and allowed:
            raise CertifyError(f"{cid}: no-edit control must not declare allowed_deltas")
        cases.append(
            {
                "id": cid,
                "format": fmt,
                "app": APP_BY_FORMAT[fmt],
                "role": case.get("role", "unknown"),
                "issues": list(case.get("issues", [])),
                "required_checks": [
                    {"issue": item.get("issue"), "check": item.get("check")}
                    for item in case.get("required_checks", [])
                    if isinstance(item, dict)
                ],
                "source": {
                    "path": rel,
                    "sha256": sha,
                    "bytes": source_path.stat().st_size,
                    "immutable": True,
                },
                "edit": {
                    "applied": applied,
                    "description": edit.get("description", ""),
                    "allowed_deltas": allowed,
                },
                "edit_applicable": applied,
                "matrix": {
                    "result_report": row.get("result_report"),
                    "input_sha256": row.get("input_sha256"),
                    "unmodified_output_sha256": row.get("unmodified_output_sha256"),
                    "edited_output_sha256": row.get("edited_output_sha256"),
                    "role": row.get("role"),
                },
                "manifest_status": case.get("status"),
            }
        )
    if not cases:
        raise CertifyError("manifest contains no cases")
    return manifest, cases


def stage_allowed_deltas(case, stage):
    if stage in ("noedit_save", "open"):
        return []
    return list(case["edit"]["allowed_deltas"]) if case["edit"]["applied"] else []


def build_contract(case, stage):
    app = APP_CONTRACTS[case["format"]]
    cid = case["id"]
    route = app["route"]
    base = {
        "app": app["app"],
        "browser_cdp": [],
        "evidence_required": list(STAGE_REQUIRED_EVIDENCE.get(stage, [])),
        "acceptance": [],
    }
    if stage == "open":
        base["api_requests"] = [app["import"], app["load"]]
        base["browser_cdp"] = [
            f"Navigate shared Chromium tab to {route} using the existing local UAT session",
            f"Assert {app['root_selector']} is visible and no import/load error is shown",
        ]
        base["acceptance"] = [
            "import and load return 2xx",
            "opened package has zero semantic deltas against the pinned source",
            "pristine source hash remains unchanged before/after the case",
        ]
    elif stage == "noedit_save":
        base["api_requests"] = [app["save"], app["package_capture"]]
        base["browser_cdp"] = [
            f"Use {app['save_control']} without changing content",
            "Wait for saved acknowledgement and fail on any error toast/status",
            "Capture the persisted package via the package_capture request",
        ]
        base["acceptance"] = [
            "save completes with 2xx and no not_written/degraded refusal",
            "observed deltas are exactly [] (no semantic delta allowed)",
            "pristine source hash remains unchanged",
        ]
    elif stage == "edit_save":
        if not case["edit_applicable"]:
            base["applicable"] = False
            base["reason"] = (
                "No-edit starter control: edited coverage is assigned to its "
                "target combined case; no edit stage is executed or credited."
            )
            base["api_requests"] = []
            base["browser_cdp"] = []
            base["evidence_required"] = []
            base["acceptance"] = ["Stage is not applicable; must remain not_applicable."]
        else:
            base["api_requests"] = [app["edit"], app["save"], app["package_capture"]]
            base["browser_cdp"] = [
                f"Apply only the manifest allowed edit on {route}",
                f"Trigger {app['save_control']} or equivalent save and wait for saved state",
            ]
            base["acceptance"] = [
                "observed semantic deltas equal edit.allowed_deltas exactly",
                "no unlisted delta is allowed by similarity or percentage",
                "save returns 2xx with non-refused package fidelity",
                "pristine source hash remains unchanged",
            ]
    elif stage == "restart_reopen":
        base["api_requests"] = [app["reopen"], app["package_capture"]]
        base["browser_cdp"] = [
            "Restart the product service or use a cold browser context (new tab/profile state per contract)",
            f"Reopen persisted product id on {route}",
            "Assert the edited content/state is visible and matches the saved edit",
        ]
        base["acceptance"] = [
            "reopen returns 2xx for the same persisted product id",
            "persisted_matches_edit is true; observed deltas remain within allowed deltas",
            "pristine source hash remains unchanged",
        ]
    elif stage == "export":
        base["api_requests"] = [app["export"]]
        base["browser_cdp"] = [
            f"Trigger export from {route} or perform the authenticated export request from the browser tab",
            "Assert the downloaded artifact is non-empty and format matches the case",
        ]
        base["acceptance"] = [
            "export returns 2xx, non-empty bytes and the case format",
            "degraded=false and refused=false for the package fidelity headers",
            "observed deltas equal edit.allowed_deltas (or [] for starter controls)",
            "pristine source hash remains unchanged",
        ]
    else:
        raise CertifyError(f"unknown stage {stage}")
    base["case_id"] = cid
    return base


def base_evidence(case, stage):
    return {
        "input_sha256": case["source"]["sha256"] if stage == "open" else None,
        "output_sha256": None,
        "observed_deltas": None,
        "allowed_deltas": stage_allowed_deltas(case, stage),
        "allowance_ok": None,
        "allowance_checked": False,
        "pristine_unchanged": None,
        "http_status": None,
    }


def build_plan_cases(cases):
    plan_cases = []
    for case in cases:
        stages = []
        for stage in LIFECYCLE_STAGES:
            not_applicable = stage == "edit_save" and not case["edit_applicable"]
            stages.append(
                {
                    "name": stage,
                    "status": "not_applicable" if not_applicable else "not_run",
                    "applicable": not not_applicable,
                    "contract": build_contract(case, stage),
                    "evidence": base_evidence(case, stage),
                    "reason": (
                        "No-edit starter control; edited coverage belongs to target combined case."
                        if not_applicable
                        else "Dry-run plan: live driver has not produced evidence for this stage."
                    ),
                }
            )
        plan_cases.append(
            {
                "id": case["id"],
                "format": case["format"],
                "app": case["app"],
                "role": case["role"],
                "issues": case["issues"],
                "required_checks": case["required_checks"],
                "source": case["source"],
                "edit": case["edit"],
                "reference": case["matrix"],
                "outcome": "not_run",
                "outcome_reason": "Dry-run plan only; no live product API/browser CDP execution has been observed.",
                "certification": {
                    "per_case_only": True,
                    "blanket_certification": False,
                    "desktop_office_certified": False,
                    "product_round_trip_verified": False,
                },
                "hashes": {
                    "pristine_sha256": case["source"]["sha256"],
                    "pristine_after_sha256": None,
                    "pristine_unchanged": None,
                    "open_sha256": None,
                    "noedit_save_sha256": None,
                    "edit_save_sha256": None,
                    "restart_reopen_sha256": None,
                    "export_sha256": None,
                },
                "diff": {
                    "noedit_allowed_deltas": [],
                    "noedit_observed_deltas": None,
                    "noedit_allowance_ok": None,
                    "edit_allowed_deltas": list(case["edit"]["allowed_deltas"])
                    if case["edit"]["applied"]
                    else [],
                    "edit_observed_deltas": None,
                    "edit_allowance_ok": None,
                },
                "stages": stages,
            }
        )
    return plan_cases


def summarize(cases):
    outcomes = {name: 0 for name in OUTCOME_ENUMS}
    statuses = {name: 0 for name in STAGE_STATUS_ENUMS}
    combined = starters = 0
    for case in cases:
        outcomes[case["outcome"]] = outcomes.get(case["outcome"], 0) + 1
        if case["role"] == "combined-complex-case":
            combined += 1
        elif case["role"] == "pinned-starter-no-edit-control":
            starters += 1
        for stage in case["stages"]:
            statuses[stage["status"]] = statuses.get(stage["status"], 0) + 1
    return {
        "cases_total": len(cases),
        "combined_cases_total": combined,
        "starter_controls_total": starters,
        "outcomes": outcomes,
        "stages_verified": statuses.get("verified", 0),
        "stages_failed": statuses.get("failed", 0),
        "stages_blocked_read_only": statuses.get("blocked_read_only", 0),
        "stages_not_run": statuses.get("not_run", 0),
        "stages_not_applicable": statuses.get("not_applicable", 0),
        "blanket_certification": False,
        "desktop_office_certified": False,
    }


def top_document(mode, kind, manifest, cases, extra):
    plan = mode == "dry-run-plan"
    doc = {
        "schema_version": SCHEMA_VERSION,
        "tool": TOOL,
        "kind": kind,
        "mode": mode,
        "deterministic": True,
        "issue": ISSUE,
        "corpus": CORPUS,
        "revision": manifest.get("revision"),
        "scope": "product-api-browser-cdp-lifecycle-only",
        "native_desktop_scope": "not_run_not_claimed",
        "plan_only": plan,
        "live_product_observations": not plan,
        "no_fake_pass": True,
        "secrets_embedded": False,
        "auth_contract": (
            "Reuse the existing local UAT/CDP browser profile session. Never embed "
            "credentials, cookies, CSRF tokens, API tokens or authorization headers "
            "in the plan, observations or report."
        ),
        "lifecycle_stages": list(LIFECYCLE_STAGES),
        "outcome_enums": list(OUTCOME_ENUMS),
        "stage_status_enums": list(STAGE_STATUS_ENUMS),
        "certification": {
            "per_case_only": True,
            "blanket_format_or_percentage_certification": False,
            "desktop_office_certified": False,
            "native_desktop_reopen": "not_run",
            "claim_scope": "plan-only-no-live-execution" if plan else "product-api-browser-cdp-observations-only",
            "statement": (
                "Each case is reported separately. No format-wide or percentage "
                "compatibility claim is made. Microsoft Office desktop reopen is "
                "not run and not claimed. "
                + (
                    "This dry-run plan contains no verified product stages and "
                    "every case outcome is not_run; only a live driver's observed "
                    "evidence may produce open_verified, round_trip_verified, "
                    "protected_read_only or failed."
                    if plan
                    else "Outcomes come only from validated live driver observations; "
                    "validation failures are reported as failed and never promoted to a pass."
                )
            ),
        },
        "cases": cases,
        "summary": summarize(cases),
        "errors": [],
        "ok": True,
    }
    doc.update(extra)
    return doc


def plan_document(root, manifest_path, matrix_path):
    manifest, cases = load_corpus(root, manifest_path, matrix_path)
    plan_cases = build_plan_cases(cases)
    return top_document("dry-run-plan", "product-lifecycle-plan", manifest, plan_cases, {})


def validate_hex(value, label, errors, allow_none=False):
    if allow_none and value is None:
        return None
    if not isinstance(value, str) or not HEX64.match(value):
        errors.append(f"{label}: expected 64-hex sha256")
        return None
    return value


def normalize_stage(case, stage_name, raw, errors):
    if stage_name == "edit_save" and not case["edit_applicable"] and raw is None:
        return {
            "name": stage_name,
            "status": "not_applicable",
            "applicable": False,
            "evidence": {
                "input_sha256": None,
                "output_sha256": None,
                "observed_deltas": None,
                "allowed_deltas": [],
                "allowance_ok": None,
                "allowance_checked": False,
                "pristine_unchanged": None,
                "http_status": None,
            },
        }
    if raw is None:
        return {
            "name": stage_name,
            "status": "not_run",
            "applicable": True,
            "evidence": {
                "input_sha256": None,
                "output_sha256": None,
                "observed_deltas": None,
                "allowed_deltas": stage_allowed_deltas(case, stage_name),
                "allowance_ok": None,
                "allowance_checked": False,
                "pristine_unchanged": None,
                "http_status": None,
            },
        }
    label = f"{case['id']}.{stage_name}"
    if not isinstance(raw, dict):
        errors.append(f"{label}: stage observation must be an object")
        return failed_stage(case, stage_name, "invalid_stage_observation")
    unknown = sorted(set(raw.keys()) - STAGE_KEYS)
    if unknown:
        errors.append(f"{label}: unknown stage keys {unknown}")
    status = raw.get("status")
    if status not in STAGE_STATUS_ENUMS:
        errors.append(f"{label}: invalid stage status {status!r}")
        return failed_stage(case, stage_name, "invalid_stage_status")
    evidence = raw.get("evidence", {})
    if not isinstance(evidence, dict):
        errors.append(f"{label}: evidence must be an object")
        return failed_stage(case, stage_name, "invalid_evidence")
    unknown_evidence = sorted(set(evidence.keys()) - EVIDENCE_KEYS)
    if unknown_evidence:
        errors.append(f"{label}: unknown evidence keys {unknown_evidence}")
        return failed_stage(case, stage_name, "unknown_evidence_key")
    if stage_name == "edit_save" and not case["edit_applicable"]:
        if status not in ("not_applicable", "not_run"):
            errors.append(f"{label}: no-edit control edit_save must stay not_applicable")
            return blocked_stage(case, stage_name, "not_applicable")
        return {
            "name": stage_name,
            "status": "not_applicable",
            "applicable": False,
            "evidence": {
                "input_sha256": None,
                "output_sha256": None,
                "observed_deltas": None,
                "allowed_deltas": [],
                "allowance_ok": None,
                "allowance_checked": False,
                "pristine_unchanged": None,
                "http_status": None,
            },
        }
    allowed = stage_allowed_deltas(case, stage_name)
    if status == "not_applicable":
        errors.append(f"{label}: applicable stage cannot be not_applicable")
        return failed_stage(case, stage_name, "invalid_not_applicable")
    if status == "not_run":
        if evidence:
            errors.append(f"{label}: not_run stage must not carry evidence or hash claims")
            return failed_stage(case, stage_name, "not_run_with_evidence")
        return {
            "name": stage_name,
            "status": "not_run",
            "applicable": True,
            "evidence": {
                "input_sha256": None,
                "output_sha256": None,
                "observed_deltas": None,
                "allowed_deltas": allowed,
                "allowance_ok": None,
                "allowance_checked": False,
                "pristine_unchanged": None,
                "http_status": None,
            },
        }
    if status == "failed":
        failure_kind = evidence.get("failure_kind") or evidence.get("error_code")
        if not isinstance(failure_kind, str) or not failure_kind:
            errors.append(f"{label}: failed stage requires failure_kind")
            return failed_stage(case, stage_name, "missing_failure_kind")
        return {
            "name": stage_name,
            "status": "failed",
            "applicable": True,
            "evidence": {
                "input_sha256": evidence.get("input_sha256"),
                "output_sha256": evidence.get("output_sha256"),
                "observed_deltas": evidence.get("observed_deltas"),
                "allowed_deltas": allowed,
                "allowance_ok": None,
                "allowance_checked": False,
                "pristine_unchanged": evidence.get("pristine_unchanged"),
                "http_status": evidence.get("http_status"),
                "failure_kind": failure_kind,
                "error_code": evidence.get("error_code"),
            },
        }
    if status == "blocked_read_only":
        if (
            evidence.get("write_blocked") is not True
            or evidence.get("original_preserved") is not True
            or evidence.get("pristine_unchanged") is not True
            or not (evidence.get("failure_kind") or evidence.get("error_code"))
        ):
            errors.append(
                f"{label}: blocked_read_only requires write_blocked=true, "
                "original_preserved=true, pristine_unchanged=true and failure_kind"
            )
            return failed_stage(case, stage_name, "invalid_blocked_read_only")
        return {
            "name": stage_name,
            "status": "blocked_read_only",
            "applicable": True,
            "evidence": {
                "input_sha256": evidence.get("input_sha256"),
                "output_sha256": evidence.get("output_sha256"),
                "observed_deltas": evidence.get("observed_deltas"),
                "allowed_deltas": allowed,
                "allowance_ok": None,
                "allowance_checked": False,
                "pristine_unchanged": True,
                "http_status": evidence.get("http_status"),
                "write_blocked": True,
                "original_preserved": True,
                "failure_kind": evidence.get("failure_kind"),
                "error_code": evidence.get("error_code"),
            },
        }
    # status == "verified"
    missing = [key for key in STAGE_REQUIRED_EVIDENCE[stage_name] if key not in evidence]
    if missing:
        errors.append(f"{label}: verified stage missing evidence {missing}")
        return failed_stage(case, stage_name, "missing_verified_evidence")
    stage_errors = []
    http_status = evidence.get("http_status")
    if not is_int(http_status) or not (200 <= http_status < 300):
        stage_errors.append(f"{label}: verified stage requires 2xx http_status")
    if stage_name == "open":
        if not isinstance(evidence.get("product_id"), str) or not evidence["product_id"].strip():
            stage_errors.append(f"{label}: open requires non-empty product_id")
        if evidence.get("input_sha256") != case["source"]["sha256"]:
            stage_errors.append(f"{label}: open input_sha256 must match pinned source")
    input_sha = validate_hex(evidence.get("input_sha256"), f"{label}.input_sha256", stage_errors)
    output_sha = validate_hex(evidence.get("output_sha256"), f"{label}.output_sha256", stage_errors)
    if stage_name == "restart_reopen" and "reopened_sha256" in evidence:
        validate_hex(evidence.get("reopened_sha256"), f"{label}.reopened_sha256", stage_errors)
    observed = evidence.get("observed_deltas")
    allowance_ok = allow_observed(observed, allowed)
    if evidence.get("allowance_ok") is not True:
        stage_errors.append(f"{label}: verified stage must report allowance_ok=true")
    elif not allowance_ok:
        stage_errors.append(f"{label}: observed_deltas exceed manifest edit.allowed_deltas")
    if evidence.get("pristine_unchanged") is not True:
        stage_errors.append(f"{label}: pristine_unchanged must be true")
    if stage_name == "restart_reopen" and evidence.get("persisted_matches_edit") is not True:
        stage_errors.append(f"{label}: restart_reopen requires persisted_matches_edit=true")
    if stage_name == "export":
        if evidence.get("format") != case["format"]:
            stage_errors.append(f"{label}: export format must equal {case['format']}")
        if evidence.get("degraded") is not False or evidence.get("refused") is not False:
            stage_errors.append(f"{label}: export must report degraded=false and refused=false")
    if stage_errors:
        errors.extend(stage_errors)
        return failed_stage(case, stage_name, "invalid_verified_evidence")
    result = {
        "input_sha256": input_sha,
        "output_sha256": output_sha,
        "observed_deltas": observed,
        "allowed_deltas": allowed,
        "allowance_ok": True,
        "allowance_checked": True,
        "pristine_unchanged": True,
        "http_status": http_status,
    }
    for key in (
        "product_id",
        "persisted_matches_edit",
        "format",
        "degraded",
        "refused",
    ):
        if key in evidence:
            result[key] = evidence[key]
    return {"name": stage_name, "status": "verified", "applicable": True, "evidence": result}


def failed_stage(case, stage_name, failure_kind):
    return {
        "name": stage_name,
        "status": "failed",
        "applicable": True,
        "evidence": {
            "input_sha256": None,
            "output_sha256": None,
            "observed_deltas": None,
            "allowed_deltas": stage_allowed_deltas(case, stage_name),
            "allowance_ok": None,
            "allowance_checked": False,
            "pristine_unchanged": None,
            "http_status": None,
            "failure_kind": failure_kind,
        },
    }


def blocked_stage(case, stage_name, reason):
    return {
        "name": stage_name,
        "status": "failed",
        "applicable": True,
        "evidence": {
            "input_sha256": None,
            "output_sha256": None,
            "observed_deltas": None,
            "allowed_deltas": stage_allowed_deltas(case, stage_name),
            "allowance_ok": None,
            "allowance_checked": False,
            "pristine_unchanged": None,
            "http_status": None,
            "failure_kind": reason,
        },
    }


def compute_outcome(case, stages, pristine_after_sha256):
    by_name = {stage["name"]: stage for stage in stages}
    statuses = {stage["name"]: stage["status"] for stage in stages}
    required = [
        name
        for name in LIFECYCLE_STAGES
        if not (name == "edit_save" and not case["edit_applicable"])
    ]
    pristine_ok = pristine_after_sha256 == case["source"]["sha256"]
    if not pristine_ok:
        return "failed", "Pristine pinned source hash changed during the lifecycle."
    if any(status == "failed" for status in statuses.values()):
        first = next(name for name in LIFECYCLE_STAGES if statuses[name] == "failed")
        return "failed", f"Stage {first} failed; no round-trip credit is granted."
    if statuses.get("open") == "verified":
        writes = ["noedit_save"] + (["edit_save"] if case["edit_applicable"] else [])
        if all(statuses.get(name) == "blocked_read_only" for name in writes):
            if all(
                by_name[name]["evidence"].get("pristine_unchanged") is True for name in writes
            ):
                return (
                    "protected_read_only",
                    "Open verified; write stages refused while preserving the pristine original; no round-trip credit.",
                )
        if all(statuses.get(name) == "verified" for name in required):
            return (
                "round_trip_verified",
                "All applicable lifecycle stages verified with declared edit allowances and unchanged pristine source.",
            )
        return (
            "open_verified",
            "Open verified; one or more required later stages are not_run or not yet verified.",
        )
    if any(status in ("verified", "blocked_read_only") for status in statuses.values()):
        return "failed", "A later stage claimed evidence without a verified open stage."
    return "not_run", "No lifecycle stage was executed for this case."


def build_case_report(case, obs_case, errors):
    case_errors = []
    stages = []
    raw_stages = obs_case.get("stages", {}) if isinstance(obs_case, dict) else {}
    if obs_case is not None and not isinstance(raw_stages, dict):
        case_errors.append(f"{case['id']}: stages must be an object keyed by stage name")
        raw_stages = {}
    if isinstance(raw_stages, dict):
        unknown_stages = sorted(set(raw_stages.keys()) - set(LIFECYCLE_STAGES))
        if unknown_stages:
            case_errors.append(f"{case['id']}: unknown stage names {unknown_stages}")
    for stage_name in LIFECYCLE_STAGES:
        raw = raw_stages.get(stage_name) if isinstance(raw_stages, dict) else None
        stage = normalize_stage(case, stage_name, raw, case_errors)
        stage["contract"] = build_contract(case, stage_name)
        stages.append(stage)
    pristine_after = obs_case.get("pristine_after_sha256") if isinstance(obs_case, dict) else None
    if obs_case is not None and (
        not isinstance(pristine_after, str) or not HEX64.match(pristine_after)
    ):
        case_errors.append(f"{case['id']}: pristine_after_sha256 must be 64-hex")
    if pristine_after != case["source"]["sha256"] and any(
        stage["evidence"].get("pristine_unchanged") is True for stage in stages
    ):
        case_errors.append(
            f"{case['id']}: pristine_unchanged=true contradicts pristine_after_sha256"
        )
    if case_errors:
        errors.extend(case_errors)
        outcome, reason = "failed", "Observation validation failed; no pass is credited."
    else:
        outcome, reason = compute_outcome(case, stages, pristine_after)
    by_name = {stage["name"]: stage for stage in stages}
    hashes = {
        "pristine_sha256": case["source"]["sha256"],
        "pristine_after_sha256": pristine_after,
        "pristine_unchanged": pristine_after == case["source"]["sha256"],
    }
    for stage_name in LIFECYCLE_STAGES:
        hashes[f"{stage_name}_sha256"] = by_name[stage_name]["evidence"].get("output_sha256")
    noedit = by_name["noedit_save"]["evidence"]
    edit = by_name["edit_save"]["evidence"]
    report = {
        "id": case["id"],
        "format": case["format"],
        "app": case["app"],
        "role": case["role"],
        "issues": case["issues"],
        "required_checks": case["required_checks"],
        "source": case["source"],
        "edit": case["edit"],
        "reference": case["matrix"],
        "outcome": outcome,
        "outcome_reason": reason,
        "certification": {
            "per_case_only": True,
            "blanket_certification": False,
            "desktop_office_certified": False,
            "product_round_trip_verified": outcome == "round_trip_verified",
        },
        "hashes": hashes,
        "diff": {
            "noedit_allowed_deltas": [],
            "noedit_observed_deltas": noedit.get("observed_deltas"),
            "noedit_allowance_ok": noedit.get("allowance_ok"),
            "edit_allowed_deltas": list(case["edit"]["allowed_deltas"])
            if case["edit"]["applied"]
            else [],
            "edit_observed_deltas": edit.get("observed_deltas"),
            "edit_allowance_ok": edit.get("allowance_ok"),
            "restart_observed_deltas": by_name["restart_reopen"]["evidence"].get(
                "observed_deltas"
            ),
            "export_observed_deltas": by_name["export"]["evidence"].get("observed_deltas"),
        },
        "stages": stages,
    }
    if case_errors:
        report["validation_errors"] = case_errors
    return report


def certify_document(root, manifest_path, matrix_path, observations_path):
    manifest, cases = load_corpus(root, manifest_path, matrix_path)
    obs = read_json(observations_path, "observations")
    errors = []
    if not isinstance(obs, dict):
        raise CertifyError("observations root must be an object")
    unknown_top = sorted(set(obs.keys()) - TOP_KEYS)
    if unknown_top:
        errors.append(f"observations: unknown top-level keys {unknown_top}")
    if obs.get("schema_version") != SCHEMA_VERSION:
        errors.append("observations.schema_version must be 1")
    if obs.get("kind") != "product-lifecycle-observations":
        errors.append("observations.kind must be product-lifecycle-observations")
    if obs.get("issue") != ISSUE:
        errors.append("observations.issue must be 4245")
    if obs.get("corpus") != CORPUS:
        errors.append("observations.corpus must be botsampledocs")
    if obs.get("revision") != manifest.get("revision"):
        errors.append("observations.revision must match manifest revision")
    driver = obs.get("driver")
    if driver is not None and not isinstance(driver, dict):
        errors.append("observations.driver must be an object when present")
        driver = None
    if isinstance(driver, dict):
        unknown_driver = sorted(set(driver.keys()) - DRIVER_KEYS)
        if unknown_driver:
            errors.append(f"observations.driver has unknown keys {unknown_driver}")
        for key, value in list(driver.items()):
            if not isinstance(value, str) or len(value) > 200:
                errors.append(f"observations.driver.{key} must be a short string")
        driver = {key: driver[key] for key in sorted(DRIVER_KEYS & set(driver)) if isinstance(driver[key], str)}
    obs_cases = obs.get("cases")
    if not isinstance(obs_cases, list):
        errors.append("observations.cases must be an array")
        obs_cases = []
    by_id = {}
    for item in obs_cases:
        if not isinstance(item, dict):
            errors.append("observations.cases entries must be objects")
            continue
        unknown_case = sorted(set(item.keys()) - CASE_KEYS)
        if unknown_case:
            errors.append(f"observation case has unknown keys {unknown_case}")
        cid = item.get("id")
        if not isinstance(cid, str) or not cid:
            errors.append("observation case missing id")
            continue
        if cid in by_id:
            errors.append(f"duplicate observation case {cid}")
            continue
        by_id[cid] = item
    manifest_ids = {case["id"] for case in cases}
    for cid in sorted(set(by_id) - manifest_ids):
        errors.append(f"observations: unknown case id {cid}")
    report_cases = []
    for case in cases:
        if case["id"] in by_id:
            report_cases.append(build_case_report(case, by_id[case["id"]], errors))
        else:
            # Missing observation case is honest not_run, with full plan shape.
            plan_case = build_plan_cases([case])[0]
            plan_case["outcome_reason"] = "No live driver observation was supplied for this case."
            # Keep stage evidence fields free of validation claims.
            report_cases.append(plan_case)
    doc = top_document(
        "observed",
        "product-lifecycle-certification-report",
        manifest,
        report_cases,
        {
            "driver": driver if isinstance(driver, dict) else None,
            "errors": errors,
            "ok": not errors,
        },
    )
    return doc


def write_output(doc, out_path):
    encoded = json.dumps(doc, indent=2, ensure_ascii=False) + "\n"
    if out_path:
        try:
            pathlib.Path(out_path).write_text(encoded, encoding="utf-8")
        except OSError as error:
            raise CertifyError(f"cannot write report {out_path}: {error}")
    sys.stdout.write(encoded)


def parse_args(argv):
    parser = argparse.ArgumentParser(
        description="Deterministic #4245 Office corpus product-lifecycle plan/certifier"
    )
    parser.add_argument("--root", default=None, help="repository root (default: parent of scripts/)")
    parser.add_argument("--manifest", default=None, help="manifest JSON path (default: <root>/botsampledocs/manifest.json)")
    parser.add_argument("--matrix", default=None, help="matrix JSON path (default: <root>/botsampledocs/matrix.json)")
    parser.add_argument("--out", "--report", dest="out", default=None, help="write JSON output to FILE")
    parser.add_argument("--dry-run", action="store_true", help="emit the offline plan (default when --observations is absent)")
    parser.add_argument("--observations", default=None, help="live driver observations JSON to validate/certify")
    parser.add_argument("--require-all-round-trip", action="store_true", help="exit 3 unless every case outcome is round_trip_verified")
    args = parser.parse_args(argv)
    if args.observations and args.dry_run:
        parser.error("--observations and --dry-run are mutually exclusive")
    return args


def main(argv=None):
    args = parse_args(sys.argv[1:] if argv is None else argv)
    script_dir = pathlib.Path(__file__).resolve().parent
    root = pathlib.Path(args.root).resolve() if args.root else script_dir.parent
    manifest_path = (
        pathlib.Path(args.manifest).resolve()
        if args.manifest
        else root / "botsampledocs" / "manifest.json"
    )
    matrix_path = (
        pathlib.Path(args.matrix).resolve()
        if args.matrix
        else root / "botsampledocs" / "matrix.json"
    )
    try:
        if args.observations:
            doc = certify_document(
                root, manifest_path, matrix_path, pathlib.Path(args.observations).resolve()
            )
            exit_code = 0 if doc["ok"] else 1
            if exit_code == 0 and args.require_all_round_trip:
                if any(case["outcome"] != "round_trip_verified" for case in doc["cases"]):
                    exit_code = 3
        else:
            doc = plan_document(root, manifest_path, matrix_path)
            exit_code = 0
        write_output(doc, args.out)
        return exit_code
    except CertifyError as error:
        sys.stderr.write(f"office-corpus-certify: {error}\n")
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
