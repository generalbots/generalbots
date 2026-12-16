#!/usr/bin/env python3
"""Executable release-readiness report for #3727 (Office and SaaS).

The issue asks for a decision record per workload, not a blanket approval. This
runner reads ``ops/office-readiness-3727.yaml`` and turns every row into a
fail-closed status:

``PASS``
    Every required evidence item executed at the claim's evidence class and
    passed. Source-only presence never qualifies.
``FAIL``
    An executed check failed, an artifact breached its recorded threshold, or a
    record says the decision is not ``supported``.
``GAP``
    Evidence is missing, unexecuted, source-only, self-declared unproven, from a
    different build, or an opaque attestation this offline report cannot verify.

No browser and no cargo are invoked. The report records the build it evaluated,
the review baseline named by the issue, the dirty state and the manifest hash,
so evidence from another build cannot be silently reused.

Usage::

    python3 scripts/office_readiness_3727.py                  # validate only
    python3 scripts/office_readiness_3727.py --run             # execute offline checks
    python3 scripts/office_readiness_3727.py --run --json
    python3 scripts/office_readiness_3727.py --run --report /tmp/3727.json

Exit codes: 0 every claim is PASS, 1 any FAIL/GAP, 2 the manifest is unusable.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
DEFAULT_MANIFEST = ROOT / "ops" / "office-readiness-3727.yaml"

PASS, FAIL, GAP, PRESENT, UNRUN = "PASS", "FAIL", "GAP", "PRESENT", "UNRUN"
RANK = {"static": 0, "offline": 1, "browser": 2, "staging": 3, "runtime": 3}
ALLOWED_DECISIONS = ("supported", "limited", "unsupported", "untested")
ARTIFACT_SCHEMAS = ("decision-v1", "control-evidence-v1", "visual-comparison-v1", "capacity-envelope-v1")

# The checklist is fixed by #3727. A manifest that drops, renames or reclasses a
# row is rejected, so a green report cannot be obtained by shrinking the list.
# id -> (section, owners, required evidence class)
REQUIRED_CLAIMS: dict[str, tuple[str, tuple[int, ...], str]] = {
    "correctness-docs-paste": ("correctness", (3724, 3710), "offline"),
    "correctness-slides-generated": ("correctness", (3712,), "offline"),
    "correctness-project-mpp": ("correctness", (3698, 3699), "offline"),
    "correctness-project-xml": ("correctness", (3726,), "runtime"),
    "correctness-sheet-arithmetic": ("correctness", (3714,), "offline"),
    "correctness-office-checks": ("correctness", (3700,), "offline"),
    "workload-xlsx-50mb": ("workload", (3701,), "staging"),
    "workload-sheet-scroll": ("workload", (3702, 3703), "staging"),
    "workload-large-formulas": ("workload", (3704,), "staging"),
    "workload-five-editors": ("workload", (3705,), "staging"),
    "workload-docx-400": ("workload", (3709, 3725, 3710), "staging"),
    "workload-pptx-100": ("workload", (3711, 3713), "staging"),
    "workload-10k-sessions": ("workload", (3715, 3716, 3717), "staging"),
    "chat-composer-3706": ("chat", (3706,), "offline"),
    "chat-options-3707": ("chat", (3707,), "offline"),
    "chat-media-3708": ("chat", (3708,), "offline"),
    "chat-rendered-3677": ("chat", (3677,), "browser"),
    "control-artifact-classification-3718": ("control", (3718,), "staging"),
    "control-presence-metadata-3719": ("control", (3719,), "staging"),
    "control-selection-consent-3720": ("control", (3720,), "staging"),
    "control-recovery-keys-3721": ("control", (3721,), "staging"),
    "control-active-content-3722": ("control", (3722,), "staging"),
    "control-local-retention-3723": ("control", (3723,), "staging"),
    "evidence-decision-records": ("evidence", (3727,), "staging"),
}

MISSING = object()


class ManifestError(ValueError):
    """The manifest cannot be used; never silently default to green."""


# ---------------------------------------------------------------------------
# Loading
# ---------------------------------------------------------------------------
def load_manifest(path: Path = DEFAULT_MANIFEST) -> dict[str, Any]:
    """Load the manifest with PyYAML when available, otherwise the repo subset parser."""
    text = path.read_text(encoding="utf-8")
    try:
        import yaml  # type: ignore[import-not-found]
    except ImportError:
        if str(HERE) not in sys.path:
            sys.path.insert(0, str(HERE))
        from slo_common import parse_simple_yaml

        loaded = parse_simple_yaml(text)
    else:
        loaded = yaml.safe_load(text)
    if not isinstance(loaded, dict):
        raise ManifestError(f"{path}: top level must be a mapping")
    return loaded


def _path_problem(value: Any, label: str) -> str | None:
    if not isinstance(value, str) or not value:
        return f"{label} must be a non-empty relative path"
    path = Path(value)
    if path.is_absolute() or ".." in path.parts:
        return f"{label} must stay inside the repository: {value}"
    return None


def _is_list_of_strings(value: Any) -> bool:
    return isinstance(value, list) and all(isinstance(item, str) for item in value)


def validate_manifest(manifest: dict[str, Any]) -> list[str]:
    """Return every structural/policy problem. An empty list means usable."""
    problems: list[str] = []
    if manifest.get("version") != 1:
        problems.append("version must be 1")
    if manifest.get("issue") != 3727:
        problems.append("issue must be 3727")
    baseline = manifest.get("baseline_revision")
    if not isinstance(baseline, str) or not baseline:
        problems.append("baseline_revision must name the review baseline")

    claims = manifest.get("claims")
    evidence = manifest.get("evidence")
    if not isinstance(claims, list) or not claims:
        problems.append("claims must be a non-empty list")
        return problems
    if not isinstance(evidence, list) or not evidence:
        problems.append("evidence must be a non-empty list")
        return problems

    evidence_ids: set[str] = set()
    for index, spec in enumerate(evidence):
        label = f"evidence[{index}]"
        if not isinstance(spec, dict):
            problems.append(f"{label} must be a mapping")
            continue
        identifier = spec.get("id")
        if not isinstance(identifier, str) or not identifier:
            problems.append(f"{label} needs a non-empty id")
            continue
        label = f"evidence {identifier!r}"
        if identifier in evidence_ids:
            problems.append(f"duplicate evidence id: {identifier}")
        evidence_ids.add(identifier)
        kind = spec.get("kind")
        evidence_class = spec.get("class")
        if kind not in {"command", "file", "rust_test", "artifact", "external"}:
            problems.append(f"{label}: unknown kind {kind!r}")
        if evidence_class not in RANK:
            problems.append(f"{label}: unknown class {evidence_class!r}")

        if kind == "command":
            command = spec.get("command")
            if not _is_list_of_strings(command) or not command:
                problems.append(f"{label}: command must be a non-empty list of strings")
            else:
                first = Path(command[0]).name
                joined = " ".join(command).lower()
                if first not in {"node", "python3"}:
                    problems.append(f"{label}: only node/python3 commands are allowed here")
                for banned in ("cargo", "playwright", "chromium", "firefox", "selenium"):
                    if banned in joined:
                        problems.append(f"{label}: {banned!r} is out of scope for this report")
                if evidence_class not in {"offline", "static"}:
                    problems.append(f"{label}: runnable commands must be offline/static")
            timeout = spec.get("timeout_s", 300)
            if not isinstance(timeout, int) or isinstance(timeout, bool) or timeout <= 0:
                problems.append(f"{label}: timeout_s must be a positive integer")
            for key in ("require_output", "forbid_output", "gap_output"):
                if key in spec and not _is_list_of_strings(spec[key]):
                    problems.append(f"{label}: {key} must be a list of strings")

        elif kind == "file":
            problem = _path_problem(spec.get("path"), f"{label}.path")
            if problem:
                problems.append(problem)
            if evidence_class != "static":
                problems.append(f"{label}: file evidence must be static")
            if not _is_list_of_strings(spec.get("markers")):
                problems.append(f"{label}: markers must be a list of strings")

        elif kind == "rust_test":
            problem = _path_problem(spec.get("path"), f"{label}.path")
            if problem:
                problems.append(problem)
            if evidence_class != "runtime":
                problems.append(f"{label}: rust_test evidence must be runtime")
            if not _is_list_of_strings(spec.get("markers")):
                problems.append(f"{label}: markers must be a list of strings")

        elif kind == "artifact":
            problem = _path_problem(spec.get("path"), f"{label}.path")
            if problem:
                problems.append(problem)
            if evidence_class not in {"browser", "staging", "static", "runtime"}:
                problems.append(f"{label}: artifact class must be browser/staging/static/runtime")
            if spec.get("schema") not in ARTIFACT_SCHEMAS:
                problems.append(f"{label}: unknown artifact schema {spec.get('schema')!r}")
            if not _is_list_of_strings(spec.get("required_fields")):
                problems.append(f"{label}: required_fields must be a list of strings")
            if not _is_list_of_strings(spec.get("require_true")):
                problems.append(f"{label}: require_true must be a list of strings")
            equals = spec.get("equals", [])
            if not isinstance(equals, list) or any(
                not isinstance(rule, dict) or not isinstance(rule.get("field"), str) or "value" not in rule
                for rule in equals
            ):
                problems.append(f"{label}: equals must be a list of field/value mappings")
            thresholds = spec.get("thresholds", [])
            if not isinstance(thresholds, list) or any(
                not isinstance(rule, dict)
                or not isinstance(rule.get("field"), str)
                or not any(key in rule for key in ("min", "max"))
                for rule in thresholds
            ):
                problems.append(f"{label}: thresholds must be a list of field/min/max mappings")
            if not isinstance(spec.get("build_match"), bool):
                problems.append(f"{label}: build_match must be a boolean")
            # #3715/#3727 — the 10k row must distinguish accounts, connected
            # sessions and active co-editors, and record the edit workload and
            # hottest document. A generic "users" count cannot qualify it.
            if identifier == "ev-artifact-decision-10k-sessions":
                required_capacity_fields = {
                    "scale.accounts", "scale.sessions", "scale.active_editors",
                    "workload.edits_per_second", "workload.hottest_document_bytes",
                }
                missing_capacity_fields = required_capacity_fields.difference(
                    spec.get("required_fields", [])
                )
                for field in sorted(missing_capacity_fields):
                    problems.append(f"{label}: #3715 requires {field}")

        elif kind == "external":
            ref = spec.get("ref")
            if not isinstance(ref, str) or not ref.startswith(("private:", "restricted:")):
                problems.append(f"{label}: external ref must start with private: or restricted:")
            if evidence_class not in {"browser", "staging", "runtime"}:
                problems.append(f"{label}: external evidence must be browser/staging/runtime")

    seen_claims: set[str] = set()
    used_evidence: set[str] = set()
    for index, claim in enumerate(claims):
        label = f"claim[{index}]"
        if not isinstance(claim, dict):
            problems.append(f"{label} must be a mapping")
            continue
        identifier = claim.get("id")
        if not isinstance(identifier, str) or not identifier:
            problems.append(f"{label} needs a non-empty id")
            continue
        label = f"claim {identifier!r}"
        if identifier in seen_claims:
            problems.append(f"duplicate claim id: {identifier}")
            continue
        seen_claims.add(identifier)
        if identifier not in REQUIRED_CLAIMS:
            problems.append(f"{label}: not a #3727 checklist row")
            continue
        expected_section, expected_owners, expected_class = REQUIRED_CLAIMS[identifier]
        if claim.get("section") != expected_section:
            problems.append(f"{label}: section must be {expected_section!r}")
        owners = claim.get("owners")
        if not isinstance(owners, list) or tuple(owners) != expected_owners:
            problems.append(f"{label}: owners must be {list(expected_owners)}")
        if claim.get("required_class") != expected_class:
            problems.append(f"{label}: required_class must be {expected_class!r}")
        if not isinstance(claim.get("title"), str) or not claim["title"]:
            problems.append(f"{label}: title must be non-empty")
        if not isinstance(claim.get("acceptance"), str) or not claim["acceptance"]:
            problems.append(f"{label}: acceptance must be non-empty")

        requires = claim.get("requires")
        if not isinstance(requires, list) or not requires:
            problems.append(f"{label}: requires must be a non-empty list")
        else:
            if len(set(requires)) != len(requires):
                problems.append(f"{label}: duplicate required evidence")
            for ref in requires:
                if ref not in evidence_ids:
                    problems.append(f"{label}: unknown evidence reference {ref!r}")
                used_evidence.add(ref)
        support = claim.get("support", [])
        if not isinstance(support, list):
            problems.append(f"{label}: support must be a list")
        else:
            for ref in support:
                if ref not in evidence_ids:
                    problems.append(f"{label}: unknown support reference {ref!r}")
                used_evidence.add(ref)

    missing = sorted(set(REQUIRED_CLAIMS) - seen_claims)
    extra = sorted(seen_claims - set(REQUIRED_CLAIMS))
    if missing:
        problems.append(f"manifest is missing checklist rows: {', '.join(missing)}")
    if extra:
        problems.append(f"manifest has unknown checklist rows: {', '.join(extra)}")
    unused = sorted(evidence_ids - used_evidence)
    if unused:
        problems.append(f"evidence is never referenced: {', '.join(unused)}")
    return problems


# ---------------------------------------------------------------------------
# Evaluation helpers
# ---------------------------------------------------------------------------
def _sanitize(text: str, root: Path) -> str:
    return text.replace(f"{root}/", "").replace(str(root), ".").strip()


def _clip(text: str, width: int = 160) -> str:
    return text if len(text) <= width else text[: width - 1] + "…"


def _meaningful_tail(output: str, root: Path) -> str:
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    # Prefer the suite's own count/verdict line over a trailing note.
    for marker in ("TOTAL:", "RESULT:", "GATE:", "assertions:", "SUMMARY:"):
        for line in reversed(lines):
            if marker in line:
                return _clip(_sanitize(line, root))
    for line in reversed(lines):
        if set(line) <= {"=", "-"} or line == "```":
            continue
        return _clip(_sanitize(line, root))
    return "no output"


def _run_command(command: list[str], timeout: int, root: Path) -> tuple[int | None, str, str]:
    try:
        proc = subprocess.run(
            command,
            cwd=root,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return None, "", f"timed out after {timeout}s"
    except OSError as error:
        return None, "", f"cannot run: {error}"
    return proc.returncode, (proc.stdout or "") + (proc.stderr or ""), ""


def _failure_tail(output: str, root: Path) -> str:
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    for line in reversed(lines):
        if "TOTAL:" in line:
            return _clip(_sanitize(line, root))
    for line in reversed(lines):
        if "passed," in line and "failed" in line:
            return _clip(_sanitize(line, root))
    failures = [line for line in lines if line.startswith("FAIL") or line.startswith("BROKEN")]
    if failures:
        prefix = f"{len(failures)} failing line(s); " if len(failures) > 1 else ""
        return prefix + _clip(_sanitize(failures[0], root))
    for line in reversed(lines):
        if "RESULT:" in line:
            return _clip(_sanitize(line, root))
    return _meaningful_tail(output, root)


def _classify_command(spec: dict[str, Any], result: tuple[int | None, str, str], root: Path) -> tuple[str, str]:
    rc, output, error = result
    if rc is None:
        return GAP, _sanitize(error, root)
    if rc != 0:
        return FAIL, f"rc={rc}; {_failure_tail(output, root)}"
    for marker in spec.get("gap_output", []):
        if marker in output:
            return GAP, f"self-declared unproven: {marker!r}"
    for marker in spec.get("forbid_output", []):
        if marker in output:
            return FAIL, f"output contains {marker!r}; {_meaningful_tail(output, root)}"
    for marker in spec.get("require_output", []):
        if marker not in output:
            return FAIL, f"missing expected output {marker!r}"
    return PASS, _meaningful_tail(output, root) or "command passed"


def _read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="ignore")


def _get(data: Any, dotted: str) -> Any:
    current = data
    for part in dotted.split("."):
        if not isinstance(current, dict) or part not in current:
            return MISSING
        current = current[part]
    return current


def _empty(value: Any) -> bool:
    return value is MISSING or value is None or value == "" or value == [] or value == {}


def _number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _build_matches(data: dict[str, Any], build: dict[str, Any]) -> str | None:
    revision = _get(data, "build.revision")
    dirty = _get(data, "build.dirty")
    if not isinstance(revision, str) or not revision:
        return "record has no build.revision"
    if build.get("revision") in (None, "", "unknown"):
        return "this checkout has no usable git revision"
    if revision != build["revision"]:
        return f"record build {revision} != evaluated build {build['revision']}"
    if dirty is not False:
        return "record was produced from a dirty tree"
    return None


def _validate_decision(data: dict[str, Any], spec: dict[str, Any]) -> tuple[list[str], list[str]]:
    gaps: list[str] = []
    fails: list[str] = []
    if data.get("issue") != 3727:
        gaps.append("issue must be 3727")
    if data.get("slo_ref") != "ops/office-slo.yaml":
        gaps.append("slo_ref must be ops/office-slo.yaml")
    decision = data.get("decision")
    if decision not in ALLOWED_DECISIONS:
        gaps.append("decision must be one of %s" % ", ".join(ALLOWED_DECISIONS))
    elif decision != spec.get("required_decision", "supported"):
        fails.append(f"decision is {decision!r}, not {spec.get('required_decision', 'supported')!r}")
    counts = _get(data, "fixture.counts")
    if not isinstance(counts, dict) or not counts:
        gaps.append("fixture.counts must be a non-empty object")
    user_mix = _get(data, "profile.user_mix")
    if not isinstance(user_mix, str) or not user_mix:
        gaps.append("profile.user_mix must describe the synthetic user mix")
    p95, p99 = _get(data, "measurements.p95_ms"), _get(data, "measurements.p99_ms")
    if _number(p95) and _number(p99) and p95 > p99:
        fails.append(f"p95 {p95} exceeds p99 {p99}")
    accepted, durable = _get(data, "edits.accepted"), _get(data, "edits.durable")
    if _number(accepted) and _number(durable) and durable > accepted:
        fails.append(f"durable edits {durable} exceed accepted edits {accepted}")
    ref = data.get("evidence_ref")
    if not isinstance(ref, str) or not ref.startswith(("private:", "restricted:", "repo:")):
        gaps.append("evidence_ref must start with private:, restricted: or repo:")
    if data.get("measured") is not True:
        gaps.append("measured must be true")
    return gaps, fails


def _validate_control(data: dict[str, Any], spec: dict[str, Any]) -> tuple[list[str], list[str]]:
    gaps: list[str] = []
    expected_issue = next(
        (rule["value"] for rule in spec.get("equals", []) if rule.get("field") == "issue"),
        None,
    )
    if expected_issue is not None and data.get("issue") != expected_issue:
        gaps.append(f"issue must be {expected_issue}")
    if data.get("status") != "pass":
        gaps.append("status must be pass")
    ref = data.get("evidence_ref")
    if not isinstance(ref, str) or not ref.startswith(("private:", "restricted:")):
        gaps.append("control evidence_ref must start with private: or restricted:")
    return gaps, []


def _validate_visual(data: dict[str, Any], spec: dict[str, Any]) -> tuple[list[str], list[str]]:
    gaps: list[str] = []
    if data.get("issue") != 3677:
        gaps.append("issue must be 3677")
    viewports = data.get("viewports")
    if not isinstance(viewports, list) or not viewports:
        gaps.append("viewports must be a non-empty list")
    for key in ("dark_mode", "dynamic_loading"):
        if not isinstance(data.get(key), bool):
            gaps.append(f"{key} must be a boolean")
    if data.get("result") != "pass":
        gaps.append("result must be pass")
    ref = data.get("evidence_ref")
    if not isinstance(ref, str) or not ref.startswith(("private:", "restricted:", "repo:")):
        gaps.append("evidence_ref must start with private:, restricted: or repo:")
    return gaps, []


def _evaluate_artifact(spec: dict[str, Any], root: Path, build: dict[str, Any]) -> tuple[str, str]:
    path = root / spec["path"]
    if not path.is_file():
        return GAP, f"missing evidence artifact {spec['path']}"
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return GAP, f"artifact is unreadable: {error}"
    if not isinstance(data, dict):
        return GAP, "artifact must be a JSON object"

    gaps: list[str] = []
    fails: list[str] = []
    declared = data.get("schema")
    if spec.get("schema") in {"decision-v1", "control-evidence-v1", "visual-comparison-v1"}:
        if declared != spec.get("schema"):
            gaps.append(f"schema must be {spec.get('schema')!r}")
    elif declared not in (None, spec.get("schema")):
        gaps.append(f"schema must be absent or {spec.get('schema')!r}")
    for field in spec.get("required_fields", []):
        if _empty(_get(data, field)):
            gaps.append(f"missing/empty {field}")
    for field in spec.get("require_true", []):
        if _get(data, field) is not True:
            gaps.append(f"{field} must be true")
    for rule in spec.get("equals", []):
        value = _get(data, rule["field"])
        if value is MISSING:
            gaps.append(f"missing {rule['field']}")
        elif value != rule["value"]:
            fails.append(f"{rule['field']} is {value!r}, required {rule['value']!r}")
    for rule in spec.get("thresholds", []):
        value = _get(data, rule["field"])
        if not _number(value):
            gaps.append(f"{rule['field']} must be numeric")
            continue
        if "min" in rule and value < rule["min"]:
            fails.append(f"{rule['field']} {value} < minimum {rule['min']}")
        if "max" in rule and value > rule["max"]:
            fails.append(f"{rule['field']} {value} > maximum {rule['max']}")

    if spec.get("build_match"):
        mismatch = _build_matches(data, build)
        if mismatch:
            gaps.append(mismatch)

    schema = spec.get("schema")
    if schema == "decision-v1":
        extra_gaps, extra_fails = _validate_decision(data, spec)
    elif schema == "control-evidence-v1":
        extra_gaps, extra_fails = _validate_control(data, spec)
    elif schema == "visual-comparison-v1":
        extra_gaps, extra_fails = _validate_visual(data, spec)
    else:
        extra_gaps, extra_fails = [], []
    gaps.extend(extra_gaps)
    fails.extend(extra_fails)

    if fails:
        return FAIL, "; ".join(fails)
    if gaps:
        return GAP, "; ".join(gaps)
    return PASS, "validated measured record"


def evaluate_evidence(
    spec: dict[str, Any],
    root: Path,
    run: bool,
    cache: dict[tuple[str, ...], tuple[int | None, str, str]],
    build: dict[str, Any],
) -> dict[str, Any]:
    kind = spec["kind"]
    status, detail = GAP, "unknown evidence kind"
    command = spec.get("command", [])

    if kind == "command":
        if not run:
            status, detail = UNRUN, "not executed (pass --run to execute offline checks)"
        else:
            key = tuple(spec["command"])
            if key not in cache:
                cache[key] = _run_command(spec["command"], int(spec.get("timeout_s", 300)), root)
            status, detail = _classify_command(spec, cache[key], root)

    elif kind == "file":
        path = root / spec["path"]
        if not path.is_file():
            status, detail = GAP, f"missing source file {spec['path']}"
        else:
            text = _read_text(path)
            missing = [marker for marker in spec.get("markers", []) if marker not in text]
            if missing:
                status, detail = GAP, f"missing marker(s): {', '.join(missing)}"
            else:
                status, detail = PRESENT, "file/markers present (source-only, not executed)"

    elif kind == "rust_test":
        path = root / spec["path"]
        if not path.is_file():
            status, detail = GAP, f"missing Rust regression test {spec['path']}"
        else:
            text = _read_text(path)
            missing = [marker for marker in spec.get("markers", []) if marker not in text]
            if missing:
                status, detail = GAP, f"missing test marker(s): {', '.join(missing)}"
            else:
                status, detail = GAP, "Rust regression present but not executed (cargo is out of scope)"

    elif kind == "artifact":
        status, detail = _evaluate_artifact(spec, root, build)

    elif kind == "external":
        status, detail = GAP, "opaque external attestation; this offline report cannot verify it"

    return {
        "id": spec["id"],
        "kind": kind,
        "class": spec["class"],
        "status": status,
        "detail": detail,
        "command": command,
    }


def _claim_status(claim: dict[str, Any], required: list[dict[str, Any]]) -> tuple[str, str]:
    if not required:
        return GAP, "no required evidence"
    fails = [item for item in required if item["status"] == FAIL]
    if fails:
        return FAIL, "; ".join(f"{item['id']}: {item['detail']}" for item in fails)
    gaps = [item for item in required if item["status"] != PASS]
    if gaps:
        return GAP, "; ".join(f"{item['id']}: {item['detail']}" for item in gaps)
    best = max((RANK[item["class"]] for item in required), default=-1)
    required_rank = RANK[claim["required_class"]]
    if best < required_rank:
        return GAP, (
            f"only {max(required, key=lambda item: RANK[item['class']])['class']} evidence; "
            f"requires {claim['required_class']}"
        )
    return PASS, f"{len(required)} required check(s) executed at {claim['required_class']}"


# ---------------------------------------------------------------------------
# Build/report
# ---------------------------------------------------------------------------
def build_info(root: Path) -> dict[str, Any]:
    def git(*args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, timeout=10)

    try:
        revision = git("rev-parse", "HEAD").stdout.strip()
    except (OSError, subprocess.SubprocessError):
        revision = "unknown"
    try:
        status = git("status", "--porcelain").stdout
        dirty = bool(status.strip())
    except (OSError, subprocess.SubprocessError):
        dirty = None
    return {"revision": revision or "unknown", "dirty": dirty}


def evaluate(
    manifest: dict[str, Any],
    root: Path = ROOT,
    run: bool = False,
    build: dict[str, Any] | None = None,
) -> dict[str, Any]:
    build = build or build_info(root)
    cache: dict[tuple[str, ...], tuple[int | None, str, str]] = {}
    evaluations = {
        spec["id"]: evaluate_evidence(spec, root, run, cache, build)
        for spec in manifest["evidence"]
    }

    claims: list[dict[str, Any]] = []
    for claim in manifest["claims"]:
        required = [evaluations[ref] for ref in claim["requires"]]
        support = [evaluations[ref] for ref in claim.get("support", [])]
        status, detail = _claim_status(claim, required)
        claims.append({
            "id": claim["id"],
            "section": claim["section"],
            "title": claim["title"],
            "owners": claim["owners"],
            "required_class": claim["required_class"],
            "acceptance": claim["acceptance"],
            "status": status,
            "detail": detail,
            "required": required,
            "support": support,
        })

    counts = {
        "claims": len(claims),
        "PASS": sum(1 for claim in claims if claim["status"] == PASS),
        "FAIL": sum(1 for claim in claims if claim["status"] == FAIL),
        "GAP": sum(1 for claim in claims if claim["status"] == GAP),
    }
    baseline = manifest.get("baseline_revision", "")
    result = "RELEASE READY" if counts["FAIL"] == 0 and counts["GAP"] == 0 else "NOT RELEASE READY"
    return {
        "schema": "office-readiness-3727-v1",
        "issue": 3727,
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "mode": "executed" if run else "no-run",
        "build": {
            **build,
            "baseline_revision": baseline,
            "baseline_drift": build.get("revision") != baseline,
        },
        "counts": counts,
        "result": result,
        "claims": claims,
        "gap_list": [
            {"id": claim["id"], "title": claim["title"], "detail": claim["detail"]}
            for claim in claims if claim["status"] == GAP
        ],
        "fail_list": [
            {"id": claim["id"], "title": claim["title"], "detail": claim["detail"]}
            for claim in claims if claim["status"] == FAIL
        ],
    }


def report_manifest(path: Path) -> dict[str, Any]:
    return {
        "path": str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else str(path),
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }


def render_text(report: dict[str, Any]) -> str:
    build = report["build"]
    dirty = "dirty" if build.get("dirty") else "clean"
    lines = [
        "Office and SaaS release readiness — #3727",
        f"build: {build.get('revision', 'unknown')} ({dirty}) | baseline: {build.get('baseline_revision', '?')}",
        f"mode: {report['mode']} | manifest: {report.get('manifest', {}).get('sha256', '?')[:16]}",
    ]
    if build.get("baseline_drift"):
        lines.append("BASELINE DRIFT: the evaluated build differs from the review baseline in #3727.")
    lines.append("-" * 78)
    for claim in report["claims"]:
        lines.append(f"[{claim['status']:<4}] {claim['id']} — {claim['title']}")
        if claim["status"] != PASS:
            lines.append(f"        {claim['detail']}")
    lines.append("-" * 78)
    counts = report["counts"]
    lines.append(
        f"SUMMARY: claims={counts['claims']} pass={counts['PASS']} "
        f"fail={counts['FAIL']} gap={counts['GAP']}"
    )
    lines.append(f"RESULT: {report['result']}")
    if report["fail_list"]:
        lines.append("FAILS:")
        for item in report["fail_list"]:
            lines.append(f"  - {item['id']}: {item['detail']}")
    if report["gap_list"]:
        lines.append("GAPS:")
        for item in report["gap_list"]:
            lines.append(f"  - {item['id']}: {item['detail']}")
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--run", action="store_true", help="execute the offline node/python checks")
    parser.add_argument("--json", action="store_true", help="print the machine-readable report")
    parser.add_argument("--report", type=Path, help="also write the JSON report here")
    args = parser.parse_args(argv)

    root = args.root.resolve()
    try:
        manifest = load_manifest(args.manifest)
        problems = validate_manifest(manifest)
    except (OSError, ValueError, ManifestError) as error:
        print(f"office-readiness: unusable manifest: {error}", file=sys.stderr)
        return 2
    if problems:
        print("office-readiness: manifest rejected:", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return 2

    report = evaluate(manifest, root=root, run=args.run)
    report["manifest"] = report_manifest(args.manifest)

    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print(render_text(report))
    return 0 if report["result"] == "RELEASE READY" else 1


if __name__ == "__main__":
    raise SystemExit(main())
