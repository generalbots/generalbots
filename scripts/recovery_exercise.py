#!/usr/bin/env python3
"""End-to-end recovery checks against approved objectives (#3586).

`scripts/restore_drill.sh` proves that the restored database has the schema,
row counts and tenant isolation of the source. That is an integrity result, not
an answer to the business questions: how long until the service was usable, and
how much committed work was lost? This tool evaluates a recovery *exercise* and
reports those two measurements separately, per critical workflow.

It is deliberately evidence-driven: the input is the record produced by an
approved exercise on an isolated environment with synthetic content. A manifest
self-test, a clean restore drill or a passed unit test cannot satisfy it. The
record must trace a saved document and a pending workflow through restoration,
sign-in, access checks, reopening and safe queue resumption, and must name
restricted evidence for every dependency (authentication, database, object
storage, key recovery, search indexes and queues).

Usage:

    python3 scripts/recovery_exercise.py --template objectives > objectives.json
    python3 scripts/recovery_exercise.py --template exercise > exercise.json
    python3 scripts/recovery_exercise.py --objectives objectives.json
    python3 scripts/recovery_exercise.py --objectives objectives.json \
        --exercise exercise.json --report /tmp/recovery-exercise.md
    python3 scripts/recovery_exercise.py --self-test

Exit codes: 0 every check passed, 1 a finding or missed objective, 2 unusable
input. Reporting never prints synthetic identities, document contents or customer
data; only workflow ids, measurements and restricted evidence references.
"""

from __future__ import annotations

import argparse
import copy
import json
import sys
from pathlib import Path

from recovery_exercise_eval import evaluate, render_report
from recovery_exercise_schema import (
    DEPENDENCIES,
    exercise_template,
    objective_findings,
    objectives_template,
)


def self_test() -> int:
    """Prove the passing shape and every defect, with no server or database."""
    objectives = objectives_template()
    objectives.update(
        version="2026-12",
        owner_role="platform-oncall",
        approved_by_role="ciso",
        approved_at="2026-12-01T00:00:00Z",
        review_period_days=365,
        evidence_reference="private:risk-3586",
        degraded_operation="read-only mode; new writes paused",
        escalation="SEV1 to the incident commander when isolation is in doubt",
        dependencies={name: {"owner_role": "service-owner", "recovery": "restore and verify"} for name in DEPENDENCIES},
    )
    for workflow in objectives["workflows"]:
        workflow.update(
            business_impact="customer-visible work stops",
            owner_role="service-owner",
            rto_seconds=3600 if workflow["kind"] == "saved_document" else 7200,
            rpo_seconds=300 if workflow["kind"] == "saved_document" else 900,
        )
    exercise = exercise_template()
    exercise.update(
        exercise_id="synthetic-2026-12",
        objectives_version=objectives["version"],
        approved=True,
        isolated=True,
        synthetic=True,
        owner_role=objectives["owner_role"],
        evidence_reference="private:exercise-3586",
        outage_started_at="2026-12-01T00:00:00Z",
        started_at="2026-12-01T00:05:00Z",
        service_restored_at="2026-12-01T00:40:00Z",
        dependencies={
            name: {
                "restored": True,
                "verified_at": "2026-12-01T00:25:00Z",
                "evidence_reference": f"private:{name}-3586",
            }
            for name in DEPENDENCIES
        },
        integrity_checks=[
            {"name": name, "kind": kind, "passed": True, "evidence_reference": f"private:{kind}-3586"}
            for name, kind in [
                ("schema survived", "schema"),
                ("row counts match", "row_counts"),
                ("tenant probes zero", "tenant_isolation"),
                ("document checksum", "document_checksum"),
                ("queue state", "queue_state"),
            ]
        ],
        failures=[],
        cleanup={
            "completed": True,
            "verified_at": "2026-12-01T01:00:00Z",
            "synthetic_artifacts_remaining": 0,
            "evidence_reference": "private:cleanup-3586",
        },
    )

    def base_trace(kind: str) -> list[dict]:
        trace = [
            {"step": "restore", "at": "2026-12-01T00:06:00Z", "ok": True, "evidence_reference": "private:restore-3586"},
            {"step": "sign_in", "at": "2026-12-01T00:10:00Z", "ok": True, "signed_in": True,
             "tenant_matches": True, "synthetic_identity": "synthetic-user", "evidence_reference": "private:signin-3586"},
            {"step": "access_check", "at": "2026-12-01T00:12:00Z", "ok": True, "own_access": "granted",
             "other_tenant_access": "denied", "scope_matches": True, "evidence_reference": "private:access-3586"},
            {"step": "reopen", "at": "2026-12-01T00:20:00Z", "ok": True, "reopened": True,
             "checksum_before": "sha256:abc", "checksum_after": "sha256:abc", "evidence_reference": "private:reopen-3586"},
        ]
        if kind == "pending_workflow":
            trace.append({"step": "queue_resume", "at": "2026-12-01T00:37:00Z", "ok": True,
                          "safe_resume": True, "pending_before": 3, "resumed": 3, "duplicates": 0,
                          "lost": 0, "evidence_reference": "private:queue-3586"})
        return trace

    exercise["workflows"] = [
        {"id": "saved-document", "kind": "saved_document", "ready_at": "2026-12-01T00:35:00Z",
         "newest_recoverable_at": "2026-11-30T23:58:00Z", "trace": base_trace("saved_document")},
        {"id": "pending-workflow", "kind": "pending_workflow", "ready_at": "2026-12-01T00:38:00Z",
         "newest_recoverable_at": "2026-11-30T23:55:00Z", "trace": base_trace("pending_workflow")},
    ]

    checks = 0
    failures: list[str] = []

    def check(condition: bool, label: str) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(label)

    clean = evaluate(objectives, exercise)
    check(clean["failures"] == [], f"clean exercise failed: {clean['failures']}")
    check(clean["elapsed_service_seconds"] == 2400, "service restoration elapsed must be measured")
    check(len(clean["workflows"]) == 2, "both critical workflows must be measured")
    report = render_report(objectives, exercise, clean)
    check("RTO actual" in report and "RPO actual" in report, "report must show RTO and RPO separately")
    check("Service restoration elapsed" in report, "report must show time to restore service")

    def mutated(mutator, target="exercise") -> list[str]:
        data = copy.deepcopy(exercise)
        source = objectives if target == "objectives" else data
        mutator(source)
        return evaluate(objectives, data)["failures"] if target == "exercise" else objective_findings(source)

    cases = [
        ("missing dependency", lambda e: e["dependencies"].pop("key_recovery"), "key_recovery"),
        ("manifest only", lambda e: e.__setitem__("workflows", []), "workflows is empty"),
        ("not isolated", lambda e: e.__setitem__("isolated", False), "isolated"),
        ("missing sign-in", lambda e: e["workflows"][0]["trace"].pop(1), "sign_in"),
        ("cross-tenant allowed", lambda e: e["workflows"][0]["trace"][2].__setitem__("other_tenant_access", "granted"), "cross-tenant"),
        ("checksum mismatch", lambda e: e["workflows"][0]["trace"][3].__setitem__("checksum_after", "sha256:def"), "checksum"),
        ("duplicate queue work", lambda e: e["workflows"][1]["trace"][4].__setitem__("duplicates", 1), "duplicate"),
        ("lost queue work", lambda e: e["workflows"][1]["trace"][4].__setitem__("lost", 1), "lost"),
        ("RTO missed", lambda e: e["workflows"][0].__setitem__("ready_at", "2026-12-01T02:00:00Z"), "missed its RTO"),
        ("RPO missed", lambda e: e["workflows"][0].__setitem__("newest_recoverable_at", "2026-11-30T22:00:00Z"), "missed its RPO"),
        ("cleanup left artifacts", lambda e: e["cleanup"].__setitem__("synthetic_artifacts_remaining", 1), "cleanup"),
        ("failure without decision", lambda e: e["failures"].append({"summary": "x"}), "corrective_action"),
        ("public evidence reference", lambda e: e.__setitem__("evidence_reference", "https://example.test/x"), "restricted evidence"),
        ("unknown workflow", lambda e: e["workflows"].append({"id": "extra", "kind": "saved_document"}), "do not own"),
    ]
    for label, mutator, needle in cases:
        found = mutated(mutator)
        check(any(needle in item for item in found), f"{label}: expected `{needle}` in {found}")

    objective_cases = [
        ("objective missing dependency", lambda o: o["dependencies"].pop("queues"), "dependencies.queues"),
        ("objective missing escalation", lambda o: o.__setitem__("escalation", ""), "escalation"),
        ("objective zero RTO", lambda o: o["workflows"][0].__setitem__("rto_seconds", 0), "rto_seconds"),
        ("objective missing workflow kind", lambda o: o["workflows"].pop(1), "pending_workflow"),
    ]
    for label, mutator, needle in objective_cases:
        found = mutated(mutator, target="objectives")
        check(any(needle in item for item in found), f"{label}: expected `{needle}` in {found}")

    for name, template in (("objectives template", objectives_template()), ("exercise template", exercise_template())):
        check(isinstance(template, dict) and json.dumps(template), f"{name} must serialize")

    if failures:
        for failure in failures:
            print(f"self-test FAIL: {failure}", file=sys.stderr)
        return 1
    print(f"self-test: ok ({checks} checks; clean exercise passes, {len(cases) + len(objective_cases)} defects fail)")
    return 0


def load(path: str, label: str):
    file = Path(path)
    if not file.is_file():
        raise ValueError(f"{label} not found: {path}")
    try:
        return json.loads(file.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise ValueError(f"{label} is not valid JSON: {error}") from error


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="recovery_exercise.py",
        description="End-to-end recovery checks against approved RTO/RPO objectives.",
    )
    parser.add_argument("--self-test", action="store_true", help="prove the checks offline")
    parser.add_argument("--template", choices=("objectives", "exercise"), help="print a JSON template")
    parser.add_argument("--objectives", help="approved objectives JSON")
    parser.add_argument("--exercise", help="recovery exercise evidence JSON")
    parser.add_argument("--report", help="write a Markdown report (no synthetic identities or content)")
    parser.add_argument("--json", help="write the measurements and findings as JSON")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    if args.template:
        print(json.dumps(objectives_template() if args.template == "objectives" else exercise_template(), indent=2))
        return 0
    if not args.objectives:
        parser.error("--objectives is required (or use --self-test / --template)")

    try:
        objectives = load(args.objectives, "objectives")
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    findings = objective_findings(objectives)
    if findings:
        for finding in findings:
            print(f"MISMATCH: {finding}", file=sys.stderr)
        print(f"recovery exercise objectives: FAIL ({len(findings)} finding(s))")
        return 1
    if not args.exercise:
        print("recovery exercise objectives: PASS (approved, owned, measurable and dependencies named)")
        return 0

    try:
        exercise = load(args.exercise, "exercise")
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    result = evaluate(objectives, exercise)
    if args.json:
        Path(args.json).write_text(json.dumps(result, indent=2), encoding="utf-8")
    if args.report:
        report = render_report(objectives, exercise, result)
        path = Path(args.report)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(report, encoding="utf-8")
        print(f"report: {path}")
    for finding in result["failures"]:
        print(f"MISMATCH: {finding}", file=sys.stderr)
    verdict = "PASS" if not result["failures"] else f"FAIL ({len(result['failures'])} finding(s))"
    print(f"recovery exercise: {verdict}")
    return 0 if not result["failures"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
