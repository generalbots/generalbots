#!/usr/bin/env python3
"""Deterministic offline plan/harness contract for #3060 two-user Office realtime UAT.

This lane prepares a dry-run plan for a real two-browser sweep of Docs
(#3012-#3019), Sheet (#3050-#3054) and Slides (#3055-#3059) using an owner
(Alice/User1) and a collaborator (Bob/User2). It never opens sockets, launches
browsers, reads credentials or touches a server. Plan, dry-run, evidence
template and both validators are pure local JSON operations.

Live usage (authorized local stack, two isolated Chromium profiles):
  1. python3 scripts/uat_office_realtime_two_user.py --dry-run --output plan.json
  2. python3 scripts/uat_office_realtime_two_user.py --evidence-template --output evidence.json
  3. A Python CDP driver executes one short browser action per step via the
     suite desktop routes (/docs, /sheet, /slides), never direct fragments or
     raw application WebSocket scripts, and fills observed/evidence/verdict.
  4. python3 scripts/uat_office_realtime_two_user.py --validate-evidence evidence.json --require-pass

The plan is not live UAT evidence. Every criterion stays NOT_RUN until a live
driver records PASS/FAIL/GAP with observations and screenshots under
~/.cache/vibe/opencode/. Never embed endpoints, credentials, cookies or tokens
in plan or evidence JSON.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import uat_office_realtime_two_user_catalog as catalog  # noqa: E402
from uat_office_realtime_two_user_catalog import (  # noqa: E402
    APPS, DRY_RUN_SCHEMA, EVIDENCE_SCHEMA, FIXTURES, ISSUE, ISSUES, PROFILES,
    REQUIRED_TOPICS, SCHEMA, TOPICS, VERDICTS, canonical_json,
    evidence_schema, find_secret_leaks, scenario_matrix,
)
from uat_office_realtime_two_user_evidence import validate_evidence  # noqa: E402


def plan_sha256(plan):
    return hashlib.sha256(canonical_json(plan).encode("utf-8")).hexdigest()


def build_plan():
    matrix = scenario_matrix()
    coverage = {
        topic: sorted(row["issue"] for row in matrix if topic in row["topics"])
        for topic in TOPICS
    }
    issue_order = [row["issue"] for row in matrix]
    per_issue = {
        str(row["issue"]): {
            "app": row["app"],
            "scenario_id": row["scenario_id"],
            "criteria": [c["criterion_id"] for c in row["criteria"]],
            "step_ids": [s["id"] for s in row["steps"]],
        }
        for row in matrix
    }
    schema = evidence_schema()
    return {
        "schema": SCHEMA,
        "issue": ISSUE,
        "kind": "office-realtime-two-user-uat-plan",
        "title": "Two-user realtime Office collaboration UAT sweep (Docs/Sheet/Slides)",
        "offline_only": True,
        "live_uat_claimed": False,
        "network_used": False,
        "deterministic": True,
        "seed": ISSUE,
        "apps": list(APPS),
        "browser_contract": {
            "driver": "python-cdp",
            "browser": "chromium",
            "forbidden_automation": ["playwright", "puppeteer", "selenium"],
            "one_action_per_script": True,
            "direct_fragments_forbidden": True,
            "raw_application_websocket_forbidden": True,
            "desktop_route_only": True,
            "loopback_cdp_only": True,
            "two_isolated_profiles": True,
            "screenshot_dir": "~/.cache/vibe/opencode/",
            "step_contract": "one short Python CDP script per action; print state; stop; re-locate tab each step",
        },
        "profiles": json.loads(json.dumps(PROFILES)),
        "fixtures": json.loads(json.dumps(FIXTURES)),
        "fixture_vectors": {
            "marker": "gb-sample",
            "branch_id": "70000000-0000-0000-0000-000000000003",
            "namespace_oid": "6ba7b812-9dad-11d1-80b4-00c04fd430c8",
            "formula": "uuidv5(namespace_oid, marker:branch_id:module:key)",
        },
        "topic_order": list(TOPICS),
        "required_topics": list(REQUIRED_TOPICS),
        "topic_coverage": coverage,
        "scenario_matrix": matrix,
        "runner_plan": {
            "mode": "per_criterion_verdict_runner",
            "live_execution_in_offline_lane": False,
            "verdicts": list(VERDICTS),
            "verdict_policy": schema["verdict_policy"],
            "issue_order": issue_order,
            "per_issue": per_issue,
            "criterion_count": sum(len(row["criteria"]) for row in matrix),
            "step_count": sum(len(row["steps"]) for row in matrix),
        },
        "evidence_schema": schema,
        "live_usage": {
            "offline_plan_command": "python3 scripts/uat_office_realtime_two_user.py --plan",
            "dry_run_command": "python3 scripts/uat_office_realtime_two_user.py --dry-run",
            "evidence_template_command": "python3 scripts/uat_office_realtime_two_user.py --evidence-template",
            "validate_plan_command": "python3 scripts/uat_office_realtime_two_user.py --validate-plan <plan.json>",
            "validate_evidence_command": "python3 scripts/uat_office_realtime_two_user.py --validate-evidence <evidence.json> --require-pass",
            "python_test_command": "python3 scripts/tests/test_uat_office_realtime_two_user.py",
            "node_test_command": "node scripts/tests/uat_office_realtime_two_user_offline.js",
            "live_execution_status": "not-implemented-in-offline-lane",
            "live_execution_note": "A live driver must use the two isolated profiles and desktop routes, execute the dry-run steps one action at a time and fill evidence JSON; offline plan/dry-run never claim live UAT.",
        },
        "preconditions": [
            {"id": "two-isolated-profiles", "requirement": "Owner and collaborator resolve to distinct signed-in identities on separate loopback CDP Chromium profiles."},
            {"id": "fixtures-seeded", "requirement": "GB-COLLAB-DOCS-001, GB-COLLAB-SHEET-001 and GB-COLLAB-SLIDES-001 exist with owner and collaborator editor grants."},
            {"id": "desktop-route", "requirement": "Every app is opened through the suite desktop route, never a direct fragment or raw application websocket."},
            {"id": "no-secret-evidence", "requirement": "Plan/evidence JSON contain no credentials, cookies, tokens, real endpoints or customer addresses."},
            {"id": "live-driver", "requirement": "A Python CDP driver records observations and screenshots for both actors before any PASS verdict."},
        ],
        "blockers": [
            {"id": "no-live-driver-in-offline-lane", "scope": "live execution", "blocker": "This offline lane does not launch Chromium, call APIs or write evidence; a live lane must execute the dry-run steps."},
            {"id": "no-live-pass-claim", "scope": "evidence", "blocker": "Plan, dry-run and template are not live UAT; all criteria stay NOT_RUN until both identities are observed."},
            {"id": "localhost-share-link", "scope": "COL-DOC-02 / slides viewer link", "blocker": "On localhost the share dialog may show the shared-links-not-reachable warning instead of a reachable link; live driver records that warning as the accepted local outcome, not a dead link."},
        ],
    }


def validate_plan(plan):
    errors = []
    if not isinstance(plan, dict):
        return ["plan must be a JSON object"]
    if plan.get("schema") != SCHEMA:
        errors.append("plan schema must be %s" % SCHEMA)
    if plan.get("issue") != ISSUE:
        errors.append("plan issue must be %d" % ISSUE)
    if plan.get("live_uat_claimed") is not False:
        errors.append("plan must not claim live UAT")
    if plan.get("offline_only") is not True or plan.get("network_used") is not False:
        errors.append("plan must be offline-only with network_used false")
    leaks = find_secret_leaks(canonical_json(plan))
    if leaks:
        errors.append("plan contains forbidden secret/host pattern: %s" % leaks[0])
    if canonical_json(plan) != canonical_json(build_plan()):
        errors.append("plan does not match the deterministic #3060 contract")
    return errors


def build_dry_run(plan):
    criteria = []
    steps = []
    for row in plan["scenario_matrix"]:
        for criterion in row["criteria"]:
            criteria.append({
                "criterion_id": criterion["criterion_id"],
                "issue": row["issue"],
                "app": row["app"],
                "scenario_id": row["scenario_id"],
                "fixture_id": row["fixture_id"],
                "observers": criterion["observers"],
                "allowed_verdicts": list(VERDICTS),
                "planned_status": "NOT_RUN",
                "evidence_paths": criterion["evidence_paths"],
            })
        for step in row["steps"]:
            steps.append({
                "step_id": step["id"],
                "issue": step["issue"],
                "app": step["app"],
                "scenario_id": row["scenario_id"],
                "fixture_id": step["fixture_id"],
                "route": step["route"],
                "actor": step["actor"],
                "phase": step["phase"],
                "action": step["action"],
                "expected": step["expected"],
                "evidence_required": step["evidence_required"],
                "abort_if": step["abort_if"],
                "planned_status": "NOT_RUN",
            })
    errors = validate_plan(plan)
    return {
        "schema": DRY_RUN_SCHEMA,
        "issue": ISSUE,
        "kind": "office-realtime-two-user-dry-run-plan",
        "mode": "dry_run",
        "offline_only": True,
        "network_used": False,
        "live_uat_claimed": False,
        "execution": "not_executed",
        "plan_schema": SCHEMA,
        "plan_sha256": plan_sha256(plan),
        "plan_valid": not errors,
        "validation_errors": errors,
        "issue_order": plan["runner_plan"]["issue_order"],
        "scenario_count": len(plan["scenario_matrix"]),
        "criterion_count": len(criteria),
        "step_count": len(steps),
        "verdict_values": list(VERDICTS),
        "verdict_rules": plan["evidence_schema"]["verdict_policy"],
        "verdict_counts": {"PASS": 0, "FAIL": 0, "GAP": 0, "NOT_RUN": len(criteria)},
        "criteria": criteria,
        "steps": steps,
        "note": "Offline dry-run declares execution order and per-criterion PASS/FAIL/GAP slots; NOT_RUN is not a verdict and this file is not live UAT evidence.",
    }


def build_evidence_template(plan):
    scenarios = []
    for row in plan["scenario_matrix"]:
        criteria = []
        for criterion in row["criteria"]:
            criteria.append({
                "criterion_id": criterion["criterion_id"],
                "verdict": None,
                "observed": {observer: "" for observer in criterion["observers"]},
                "evidence": [],
                "blocker": "",
            })
        scenarios.append({
            "issue": row["issue"],
            "app": row["app"],
            "scenario_id": row["scenario_id"],
            "fixture_id": row["fixture_id"],
            "criteria": criteria,
        })
    return {
        "schema": EVIDENCE_SCHEMA,
        "issue": ISSUE,
        "run": {
            "driver": "python-cdp-chromium",
            "commit": "",
            "base_url": "http://localhost:3000",
            "started_at": "",
            "profiles": ["owner", "collaborator"],
            "live_uat_claimed": True,
        },
        "scenarios": scenarios,
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description="Offline #3060 two-user Office realtime UAT contract")
    actions = parser.add_mutually_exclusive_group(required=True)
    actions.add_argument("--plan", action="store_true", help="emit deterministic plan JSON")
    actions.add_argument("--dry-run", action="store_true", help="emit dry-run execution plan JSON")
    actions.add_argument("--evidence-template", action="store_true", help="emit unfilled evidence JSON template")
    actions.add_argument("--validate-plan", metavar="PATH", help="validate a plan JSON file")
    actions.add_argument("--validate-evidence", metavar="PATH", help="validate collected evidence JSON")
    parser.add_argument("--require-pass", action="store_true", help="exit non-zero unless evidence overall verdict is PASS")
    parser.add_argument("--output", metavar="PATH", help="also write the emitted JSON to this path")
    args = parser.parse_args(argv)
    exit_code = 0
    if args.validate_plan:
        try:
            data = json.loads(Path(args.validate_plan).read_text(encoding="utf-8"))
            errors = validate_plan(data)
            result = {"valid": not errors, "errors": errors}
            if errors:
                exit_code = 1
        except (OSError, ValueError) as exc:
            result = {"valid": False, "errors": ["invalid plan JSON: %s" % exc]}
            exit_code = 1
        text = canonical_json(result)
    elif args.validate_evidence:
        try:
            data = json.loads(Path(args.validate_evidence).read_text(encoding="utf-8"))
            result = validate_evidence(data)
            if not result["valid"] or (args.require_pass and not result["pass"]):
                exit_code = 1
        except (OSError, ValueError) as exc:
            result = {"valid": False, "pass": False, "overall": "INVALID", "errors": ["invalid evidence JSON: %s" % exc]}
            exit_code = 1
        text = canonical_json(result)
    elif args.plan:
        text = canonical_json(build_plan())
    elif args.dry_run:
        text = canonical_json(build_dry_run(build_plan()))
    else:
        text = canonical_json(build_evidence_template(build_plan()))
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    sys.stdout.write(text)
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
