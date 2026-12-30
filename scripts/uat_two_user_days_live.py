#!/usr/bin/env python3
"""Deterministic plan/dry-run/evidence-prep for #2996/#3060 two-user UAT.

Offline lane only: this script never opens sockets, launches browsers, reads
credentials, contacts an API or runs cargo/boteval. Plan, dry-run, evidence
template validation and reference checks are pure local JSON operations.

Live usage on an authorized local stack with two isolated Chromium profiles:
  1. python3 scripts/uat_two_user_days_live.py --check-offline
  2. python3 scripts/uat_two_user_days_live.py --plan --output plan.json
  3. python3 scripts/uat_two_user_days_live.py --dry-run --output dry-run.json
  4. python3 scripts/uat_two_user_days_live.py --evidence-template --output evidence.json
  5. Fill run.profile_isolation and validate it with --validate-isolation preflight.json
  6. A Python CDP driver executes one short action per step on the suite routes
     (/chat, /drive, /goals, /mail, /calendar, /meet), using separate local
     Chromium profiles/ports and owner-only cookie files for Alice and Bob.
     Never reuse the shared rodriguez pool default context or production
     sessions; never copy cookie values or secrets into output.
  7. python3 scripts/uat_two_user_days_live.py --validate-evidence evidence.json --require-pass

The offline plan is not live UAT evidence: every criterion and cleanup check
stays NOT_RUN until both identities have observed evidence.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import stat
import sys
import uuid
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
import uat_two_user_days_live_catalog as catalog  # noqa: E402
from uat_two_user_days_live_catalog import (  # noqa: E402
    ALLOWED_BASE_HOSTS, ALLOWED_ENVS, APPS, BRANCH_CONTEXT, BROWSER_CONTRACT,
    DRY_RUN_SCHEMA, EVIDENCE_KINDS, EVIDENCE_PREFIXES, EVIDENCE_SCHEMA,
    FORBIDDEN_AUTOMATION, IDENTITIES, ISOLATION_SCHEMA, ISSUE, PROFILE_ISOLATION,
    PROFILES, REFERENCE_FIXTURE, RELATED_ISSUES, SCHEMA, VERDICTS, canonical_json,
    evidence_schema, find_forbidden_keys, find_secret_leaks, scenario_matrix,
)

ROOT = Path(__file__).resolve().parents[1]


def plan_sha256(plan):
    return hashlib.sha256(canonical_json(plan).encode("utf-8")).hexdigest()


def load_fixture(root=ROOT):
    return json.loads((Path(root) / REFERENCE_FIXTURE).read_text(encoding="utf-8"))


def resolve_vectors(refs, vectors):
    rows = []
    for section, key in refs:
        if key is None:
            value = vectors[section]
            name = section
        else:
            value = vectors[section][key]
            name = "%s:%s" % (section, key)
        rows.append({"name": name, "section": section, "key": key, "value": value})
    return rows


def build_plan(root=ROOT):
    matrix = scenario_matrix()
    fixture = load_fixture(root)
    vectors = fixture["deterministic_vectors"]
    days = []
    for row in matrix:
        entry = json.loads(json.dumps(row))
        entry["offline"]["vectors"] = resolve_vectors(row["offline"]["vector_refs"], vectors)
        del entry["offline"]["vector_refs"]
        days.append(entry)
    schema = evidence_schema()
    per_day = {
        str(row["day"]): {
            "app": row["app"], "route": row["route"],
            "criteria": [c["criterion_id"] for c in row["criteria"]],
            "steps": [s["id"] for s in row["steps"]],
            "cleanup_checks": [c["check_id"] for c in row["cleanup_checks"]],
        }
        for row in days
    }
    return {
        "schema": SCHEMA,
        "issue": ISSUE,
        "related_issues": list(RELATED_ISSUES),
        "kind": "two-user-days-live-uat-plan",
        "title": "Two-user day-by-day live UAT driver prep (Chat/Drive/Goals/Mail/Calendar/Meet, days 1-7)",
        "offline_only": True,
        "live_uat_claimed": False,
        "network_used": False,
        "deterministic": True,
        "seed": ISSUE,
        "branch_context": BRANCH_CONTEXT,
        "apps": list(APPS),
        "profiles": json.loads(json.dumps(PROFILES)),
        "profile_isolation": json.loads(json.dumps(PROFILE_ISOLATION)),
        "browser_contract": json.loads(json.dumps(BROWSER_CONTRACT)),
        "reference_baseline": {
            "fixture": REFERENCE_FIXTURE,
            "offline_readiness_tests": [
                "scripts/tests/issue_2996_two_user_readiness_offline.js",
                "scripts/tests/issue_2996_two_user_day_flows_offline.js",
                "scripts/tests/issue_2996_two_user_isolation_offline.js",
                "scripts/tests/issue_3060_office_collab_readiness_offline.js",
            ],
            "vector_contract": {
                "marker": vectors["marker"],
                "namespace_oid": vectors["namespace_oid"],
                "branch_id": vectors["branch_id"],
                "other_branch_id": vectors["other_branch_id"],
                "mail_namespace": vectors["mail_namespace"],
                "mail_users": vectors["mail_users"],
            },
        },
        "days": days,
        "runner_plan": {
            "mode": "per_day_per_criterion_verdict_runner",
            "live_execution_in_offline_lane": False,
            "verdicts": list(VERDICTS),
            "verdict_policy": schema["verdict_policy"],
            "day_order": [row["day"] for row in days],
            "per_day": per_day,
            "criterion_count": sum(len(row["criteria"]) for row in days),
            "step_count": sum(len(row["steps"]) for row in days),
            "cleanup_check_count": sum(len(row["cleanup_checks"]) for row in days),
        },
        "evidence_schema": schema,
        "live_usage": {
            "offline_reference_check": "python3 scripts/uat_two_user_days_live.py --check-offline",
            "plan_command": "python3 scripts/uat_two_user_days_live.py --plan",
            "dry_run_command": "python3 scripts/uat_two_user_days_live.py --dry-run",
            "evidence_template_command": "python3 scripts/uat_two_user_days_live.py --evidence-template",
            "validate_plan_command": "python3 scripts/uat_two_user_days_live.py --validate-plan <plan.json>",
            "validate_isolation_command": "python3 scripts/uat_two_user_days_live.py --validate-isolation <preflight.json>",
            "validate_evidence_command": "python3 scripts/uat_two_user_days_live.py --validate-evidence <evidence.json> --require-pass",
            "python_test_command": "python3 scripts/tests/test_uat_two_user_days_live.py",
            "live_execution_status": "not-implemented-in-offline-lane",
            "live_execution_note": "A live lane must use two isolated local Chromium profiles/ports, owner-only cookie files and direct app routes; this offline lane never claims live UAT.",
        },
        "preconditions": [
            {"id": "local-stack-only", "requirement": "BOTSERVER_ENV is development, local or test and base_url is loopback localhost on the local stack."},
            {"id": "two-isolated-profiles", "requirement": "Alice and Bob use separate local Chromium profiles, separate loopback CDP ports, and never reuse the shared rodriguez pool default context."},
            {"id": "owner-only-cookie-files", "requirement": "Each identity has its own regular non-symlink cookie file under the private run dir with mode 0600 in a 0700 directory; values never enter output."},
            {"id": "distinct-auth-identities", "requirement": "/api/auth returns two distinct ids in the same fixture-keyed uat-<hash> workspace."},
            {"id": "offline-references", "requirement": "Day 1-7 offline vectors/tests pass --check-offline against the existing issue_2996 fixture and suites."},
            {"id": "live-driver", "requirement": "A Python CDP driver records observations, cleanup statuses and screenshots for both identities before any PASS verdict."},
        ],
        "blockers": [
            {"id": "no-live-driver-in-offline-lane", "scope": "live execution", "blocker": "This offline lane does not launch Chromium, call APIs or write live evidence."},
            {"id": "no-live-pass-claim", "scope": "evidence", "blocker": "Plan, dry-run and template are not live UAT; every criterion and cleanup check stays NOT_RUN until both identities are observed."},
            {"id": "media-and-mail-transport", "scope": "Day 4 Mail / Day 6 Meet", "blocker": "Mail outbound is blocked by design (record local no-external-send state); Meet media/WebRTC depends on headless device support and must record a GAP if unavailable."},
            {"id": "closed-issues-live-retest", "scope": "Day 2 / Day 3 / Day 7", "blocker": "Closed #3031, #3033 and #3037 still require live two-browser verification; Docs collaboration defects from the 2026-12-24 slice stay tracked separately."},
        ],
    }


def validate_plan(plan, root=ROOT):
    errors = []
    if not isinstance(plan, dict):
        return ["plan must be a JSON object"]
    if plan.get("schema") != SCHEMA:
        errors.append("plan schema must be %s" % SCHEMA)
    if plan.get("issue") != ISSUE:
        errors.append("plan issue must be %d" % ISSUE)
    if plan.get("related_issues") != list(RELATED_ISSUES):
        errors.append("plan related_issues must be %s" % list(RELATED_ISSUES))
    if plan.get("live_uat_claimed") is not False:
        errors.append("plan must not claim live UAT")
    if plan.get("offline_only") is not True or plan.get("network_used") is not False:
        errors.append("plan must be offline-only with network_used false")
    if plan.get("deterministic") is not True:
        errors.append("plan must be deterministic")
    leaks = find_secret_leaks(canonical_json(plan))
    if leaks:
        errors.append("plan contains forbidden secret/host pattern")
    isolation = plan.get("profile_isolation")
    if not isinstance(isolation, dict):
        errors.append("plan profile_isolation must be an object")
    else:
        if isolation.get("reuse_shared_rodriguez_pool_default_context_forbidden") is not True:
            errors.append("plan must forbid shared rodriguez pool default context")
        if isolation.get("separate_chromium_user_data_dirs") is not True:
            errors.append("plan must require separate Chromium profiles")
        if isolation.get("separate_loopback_cdp_ports") is not True:
            errors.append("plan must require separate loopback CDP ports")
        cookie_files = isolation.get("cookie_files") or {}
        if cookie_files.get("owner_only_mode") != "0600":
            errors.append("plan must require owner-only cookie files mode 0600")
    if canonical_json(plan) != canonical_json(build_plan(root)):
        errors.append("plan does not match the deterministic #2996/#3060 contract")
    return errors


def build_dry_run(plan):
    criteria, steps, cleanup = [], [], []
    for row in plan["days"]:
        for criterion in row["criteria"]:
            criteria.append({
                "day": row["day"], "app": row["app"],
                "criterion_id": criterion["criterion_id"],
                "statement": criterion["statement"],
                "observers": criterion["observers"],
                "allowed_verdicts": list(VERDICTS),
                "planned_status": "NOT_RUN",
                "evidence_paths": criterion["evidence_paths"],
            })
        for step in row["steps"]:
            steps.append({
                "day": row["day"], "app": row["app"],
                "step_id": step["id"], "route": step["route"],
                "actor": step["actor"], "phase": step["phase"],
                "action": step["action"], "expected": step["expected"],
                "evidence_required": step["evidence_required"],
                "abort_if": step["abort_if"],
                "planned_status": "NOT_RUN",
            })
        for check in row["cleanup_checks"]:
            cleanup.append({
                "day": row["day"], "app": row["app"],
                "check_id": check["check_id"], "actor": check["actor"],
                "statement": check["statement"], "expected": check["statement"],
                "allowed_verdicts": list(VERDICTS),
                "evidence_path": check["evidence_path"],
                "planned_status": "NOT_RUN",
            })
    errors = validate_plan(plan)
    return {
        "schema": DRY_RUN_SCHEMA,
        "issue": ISSUE,
        "related_issues": list(RELATED_ISSUES),
        "kind": "two-user-days-live-uat-dry-run",
        "mode": "dry_run",
        "offline_only": True,
        "network_used": False,
        "live_uat_claimed": False,
        "execution": "not_executed",
        "plan_schema": SCHEMA,
        "plan_sha256": plan_sha256(plan),
        "plan_valid": not errors,
        "validation_errors": errors,
        "day_order": plan["runner_plan"]["day_order"],
        "day_count": len(plan["days"]),
        "criterion_count": len(criteria),
        "step_count": len(steps),
        "cleanup_check_count": len(cleanup),
        "verdict_values": list(VERDICTS),
        "verdict_rules": plan["evidence_schema"]["verdict_policy"],
        "verdict_counts": {
            "PASS": 0, "FAIL": 0, "GAP": 0,
            "NOT_RUN": len(criteria) + len(cleanup),
        },
        "profiles": json.loads(json.dumps(plan["profiles"])),
        "profile_isolation": json.loads(json.dumps(plan["profile_isolation"])),
        "criteria": criteria,
        "steps": steps,
        "cleanup_checks": cleanup,
        "note": "Offline dry-run declares execution order and per-criterion/cleanup verdict slots; NOT_RUN is not a verdict and this file is not live UAT evidence.",
    }


def template_isolation():
    return {
        "separate_chromium_profiles": False,
        "separate_loopback_cdp_ports": False,
        "shared_rodriguez_pool_default_context_rejected": False,
        "shared_session_storage_rejected": False,
        "owner_only_session_files": False,
        "session_files_under_private_run_dir": False,
        "session_files_absent_from_repo_and_output": False,
        "distinct_auth_identities": False,
        "profiles": {
            identity: {
                "profile_dir": "", "cdp_port": None, "session_file": "",
                "session_file_mode": "", "auth_user_id": "", "workspace_slug": "",
            }
            for identity in IDENTITIES
        },
        "negative_checks": {
            "no_shared_session_store": False,
            "no_rodriguez_pool_default_context": False,
            "no_production_session_reuse": False,
            "no_identity_cross_visibility": False,
        },
    }


def build_evidence_template(plan):
    days = []
    for row in plan["days"]:
        criteria = []
        for criterion in row["criteria"]:
            criteria.append({
                "criterion_id": criterion["criterion_id"],
                "verdict": None,
                "observed": {identity: "" for identity in IDENTITIES},
                "evidence": [],
                "issue_links": list(row["issue_links"]),
                "blocker": "",
            })
        cleanup = [
            {
                "check_id": check["check_id"],
                "verdict": None,
                "observed": "",
                "evidence": [],
                "blocker": "",
            }
            for check in row["cleanup_checks"]
        ]
        days.append({
            "day": row["day"], "app": row["app"], "title": row["title"],
            "criteria": criteria, "cleanup": {"checks": cleanup},
        })
    return {
        "schema": EVIDENCE_SCHEMA,
        "issue": ISSUE,
        "related_issues": list(RELATED_ISSUES),
        "run": {
            "driver": "python-cdp-chromium",
            "commit": "",
            "base_url": "http://localhost:3000",
            "started_at": "",
            "botserver_env": "",
            "live_uat_claimed": True,
            "evidence_dir": "~/.cache/vibe/opencode/",
            "profile_isolation": template_isolation(),
        },
        "days": days,
    }


def validate_loopback_url(url):
    errors = []
    if not isinstance(url, str) or not url or len(url) > 200:
        return ["base_url must be a non-empty loopback URL"]
    parts = urlsplit(url)
    if parts.scheme != "http":
        errors.append("base_url must use plain http on the local stack")
    if parts.username or parts.password or parts.query or parts.fragment or parts.path not in ("", "/"):
        errors.append("base_url must not carry credentials, query, fragment or path")
    if (parts.hostname or "").lower() not in ALLOWED_BASE_HOSTS:
        errors.append("base_url must be loopback localhost only")
    try:
        port = parts.port
    except ValueError:
        errors.append("base_url has an invalid port")
        port = None
    if port is not None and not (1 <= port <= 65535):
        errors.append("base_url port out of range")
    return errors


FORBIDDEN_PATH_MARKERS = (
    "lp_session_cookies", "rodriguez-pool", "rodriguez_pool",
    "rodriguez pool", "shared-default-context", "pool-default-context",
)


def _has_forbidden_context_path(value):
    lowered = value.lower()
    return any(marker in lowered for marker in FORBIDDEN_PATH_MARKERS)


def _cache_tmp_path(value, label):
    if not isinstance(value, str) or not value or len(value) > 400:
        return ["%s must be a non-empty path string" % label]
    if "://" in value or ".." in value:
        return ["%s must be a plain path without URLs or traversal" % label]
    if _has_forbidden_context_path(value):
        return ["%s must not reuse the shared rodriguez pool or shared session file" % label]
    if not (value.startswith("~/.cache/vibe/tmp/") or "/.cache/vibe/tmp/" in value):
        return ["%s must stay under the private ~/.cache/vibe/tmp directory" % label]
    return []


def validate_isolation_record(isolation):
    errors = []
    if not isinstance(isolation, dict):
        return ["profile_isolation must be an object"]
    required_flags = evidence_schema()["profile_isolation_required"]["flags_true"]
    for flag in required_flags:
        if isolation.get(flag) is not True:
            errors.append("profile_isolation.%s must be true" % flag)
    negative = isolation.get("negative_checks")
    if not isinstance(negative, dict):
        errors.append("profile_isolation.negative_checks must be an object")
    else:
        for check in evidence_schema()["profile_isolation_required"]["negative_checks_true"]:
            if negative.get(check) is not True:
                errors.append("profile_isolation.negative_checks.%s must be true" % check)
    profiles = isolation.get("profiles")
    if not isinstance(profiles, dict) or sorted(profiles) != list(IDENTITIES):
        errors.append("profile_isolation.profiles must contain exactly alice and bob")
        return errors
    seen = {"profile_dir": set(), "cdp_port": set(), "session_file": set(), "auth_user_id": set()}
    slugs = set()
    for identity in IDENTITIES:
        row = profiles.get(identity)
        if not isinstance(row, dict):
            errors.append("profile_isolation.profiles.%s must be an object" % identity)
            continue
        errors.extend(_cache_tmp_path(row.get("profile_dir"), "profile_isolation.profiles.%s.profile_dir" % identity))
        errors.extend(_cache_tmp_path(row.get("session_file"), "profile_isolation.profiles.%s.session_file" % identity))
        if row.get("session_file_mode") != "0600":
            errors.append("profile_isolation.profiles.%s.session_file_mode must be 0600" % identity)
        port = row.get("cdp_port")
        if isinstance(port, bool) or not isinstance(port, int) or not (1 <= port <= 65535):
            errors.append("profile_isolation.profiles.%s.cdp_port must be a loopback port 1..65535" % identity)
        user_id = row.get("auth_user_id")
        if not isinstance(user_id, str) or not user_id.strip():
            errors.append("profile_isolation.profiles.%s.auth_user_id must be non-empty" % identity)
        slug = row.get("workspace_slug")
        if not isinstance(slug, str) or not slug.startswith("uat-") or len(slug) <= 4:
            errors.append("profile_isolation.profiles.%s.workspace_slug must be uat-<hash>" % identity)
        for field in seen:
            value = row.get(field)
            if not isinstance(value, (str, int)) or isinstance(value, bool) or value == "":
                continue
            if value in seen[field]:
                errors.append("profile_isolation.profiles.%s.%s must be distinct from peer" % (identity, field))
            seen[field].add(value)
        if isinstance(slug, str):
            slugs.add(slug)
    if len(slugs) == 1 and any(
        isinstance(p, dict) and isinstance(p.get("workspace_slug"), str) and p["workspace_slug"].startswith("uat-")
        for p in profiles.values()
    ):
        pass
    elif len(slugs) > 1:
        errors.append("profile_isolation profiles must share one fixture-keyed uat-<hash> workspace")
    return errors


def validate_run_isolation(run):
    errors = []
    if not isinstance(run, dict):
        return ["run must be an object"]
    for field in ("driver", "commit", "base_url", "started_at", "evidence_dir"):
        if not isinstance(run.get(field), str) or not run.get(field).strip():
            errors.append("run.%s must be a non-empty string" % field)
    driver = str(run.get("driver", "")).lower()
    if any(name in driver for name in FORBIDDEN_AUTOMATION):
        errors.append("run.driver must not use playwright, puppeteer or selenium")
    if run.get("botserver_env") not in ALLOWED_ENVS:
        errors.append("run.botserver_env must be development, local or test")
    if run.get("live_uat_claimed") is not True:
        errors.append("run.live_uat_claimed must be true")
    if not isinstance(run.get("evidence_dir"), str) or not run["evidence_dir"].startswith(EVIDENCE_PREFIXES):
        errors.append("run.evidence_dir must stay under an approved cache directory")
    errors.extend(validate_loopback_url(run.get("base_url")))
    errors.extend(validate_isolation_record(run.get("profile_isolation")))
    return errors


def validate_isolation_document(doc):
    errors = []
    if not isinstance(doc, dict):
        return {"valid": False, "errors": ["isolation document must be a JSON object"]}
    if doc.get("schema") != ISOLATION_SCHEMA:
        errors.append("isolation schema must be %s" % ISOLATION_SCHEMA)
    leaks = find_secret_leaks(canonical_json(doc))
    if leaks:
        errors.append("isolation document contains forbidden secret/host pattern")
    forbidden = find_forbidden_keys(doc)
    if forbidden:
        errors.append("isolation document contains forbidden secret-like key")
    if doc.get("botserver_env") not in ALLOWED_ENVS:
        errors.append("botserver_env must be development, local or test")
    errors.extend(validate_loopback_url(doc.get("base_url")))
    errors.extend(validate_isolation_record(doc.get("profile_isolation")))
    return {"valid": not errors, "errors": errors}


def check_owner_only_session_file(path, directory=None):
    target = Path(path).expanduser()
    meta = os.lstat(target)
    if stat.S_ISLNK(meta.st_mode) or not stat.S_ISREG(meta.st_mode):
        raise ValueError("session file must be a regular non-symlink file")
    mode = format(stat.S_IMODE(meta.st_mode), "04o")
    if mode != "0600":
        raise ValueError("session file mode must be 0600")
    parent = Path(directory).expanduser() if directory else target.parent
    dir_mode = format(stat.S_IMODE(os.lstat(parent).st_mode), "04o")
    if dir_mode != "0700":
        raise ValueError("session directory mode must be 0700")
    return {"regular": True, "symlink": False, "mode": mode, "directory_mode": dir_mode}


def _check_item(item, allowed_actors, errors, where):
    if not isinstance(item, dict):
        errors.append("%s must be an object" % where)
        return None, None
    kind = item.get("kind")
    if kind not in EVIDENCE_KINDS:
        errors.append("%s kind must be one of %s" % (where, ",".join(EVIDENCE_KINDS)))
    actor = item.get("actor")
    path = item.get("path")
    if actor not in allowed_actors:
        errors.append("%s actor must be alice, bob, both, system or similar allowed actor" % where)
    if (not isinstance(path, str) or "://" in path or ".." in path
            or not path.startswith(EVIDENCE_PREFIXES)):
        errors.append("%s path must stay under an approved evidence directory" % where)
    elif _has_forbidden_context_path(path):
        errors.append("%s path must not reference shared rodriguez context" % where)
    return actor, kind


def validate_evidence(evidence):
    errors = []
    if not isinstance(evidence, dict):
        return {"valid": False, "pass": False, "overall": "INVALID", "errors": ["evidence must be a JSON object"]}
    if evidence.get("schema") != EVIDENCE_SCHEMA:
        errors.append("evidence schema must be %s" % EVIDENCE_SCHEMA)
    if evidence.get("issue") != ISSUE:
        errors.append("evidence issue must be %d" % ISSUE)
    if evidence.get("related_issues") != list(RELATED_ISSUES):
        errors.append("evidence related_issues must be %s" % list(RELATED_ISSUES))
    leaks = find_secret_leaks(canonical_json(evidence))
    if leaks:
        errors.append("evidence contains forbidden secret/host pattern")
    forbidden = find_forbidden_keys(evidence)
    if forbidden:
        errors.append("evidence contains forbidden secret-like key")
    run = evidence.get("run")
    errors.extend(validate_run_isolation(run))
    expected = {row["day"]: row for row in scenario_matrix()}
    days = evidence.get("days")
    if not isinstance(days, list):
        return {"valid": False, "pass": False, "overall": "INVALID", "errors": errors + ["evidence days must be an array"]}
    seen_days = set()
    day_verdicts = {}
    counts = {"PASS": 0, "FAIL": 0, "GAP": 0}
    cleanup_counts = {"PASS": 0, "FAIL": 0, "GAP": 0}
    for day_entry in days:
        if not isinstance(day_entry, dict):
            errors.append("day entry must be an object")
            continue
        day = day_entry.get("day")
        if day not in expected:
            errors.append("unknown day: %s" % day)
            continue
        if day in seen_days:
            errors.append("duplicate day: %s" % day)
        seen_days.add(day)
        row = expected[day]
        for field in ("app", "title"):
            if day_entry.get(field) != row[field]:
                errors.append("day %s %s must be %s" % (day, field, row[field]))
        expected_criteria = {c["criterion_id"]: c for c in row["criteria"]}
        criteria = day_entry.get("criteria")
        if not isinstance(criteria, list):
            errors.append("day %s criteria must be an array" % day)
            criteria = []
        seen = set()
        day_verdict_values = []
        for criterion in criteria:
            if not isinstance(criterion, dict):
                errors.append("day %s criterion must be an object" % day)
                continue
            cid = criterion.get("criterion_id")
            if cid not in expected_criteria:
                errors.append("day %s unknown criterion: %s" % (day, cid))
                continue
            if cid in seen:
                errors.append("duplicate criterion: %s" % cid)
                continue
            seen.add(cid)
            verdict = criterion.get("verdict")
            if verdict not in VERDICTS:
                errors.append("%s verdict must be PASS, FAIL or GAP" % cid)
                continue
            spec = expected_criteria[cid]
            observed = criterion.get("observed") if isinstance(criterion.get("observed"), dict) else {}
            evidence_items = criterion.get("evidence") if isinstance(criterion.get("evidence"), list) else []
            if not isinstance(criterion.get("evidence"), list):
                errors.append("%s evidence must be an array" % cid)
            actors = {}
            for index, item in enumerate(evidence_items):
                actor, kind = _check_item(item, spec["observers"], errors, "%s evidence[%d]" % (cid, index))
                if actor in spec["observers"]:
                    actors.setdefault(actor, set()).add(kind)
            links = criterion.get("issue_links")
            if not isinstance(links, list) or any(
                not isinstance(link, str) or not link.startswith("#") or not link[1:].isdigit()
                for link in links
            ):
                errors.append("%s issue_links must be a list of #<number> strings" % cid)
                links = []
            if verdict == "PASS":
                for observer in spec["observers"]:
                    value = observed.get(observer)
                    if not isinstance(value, str) or not value.strip():
                        errors.append("%s PASS requires observed.%s" % (cid, observer))
                    if not (actors.get(observer, set()) & {"screenshot", "state"}):
                        errors.append("%s PASS requires screenshot/state evidence for %s" % (cid, observer))
            elif verdict == "FAIL":
                if not any(isinstance(observed.get(o), str) and observed.get(o).strip() for o in spec["observers"]):
                    errors.append("%s FAIL requires at least one observer observation" % cid)
                if not evidence_items:
                    errors.append("%s FAIL requires at least one evidence item" % cid)
                if not links:
                    errors.append("%s FAIL requires at least one issue link" % cid)
            elif verdict == "GAP":
                blocker = criterion.get("blocker")
                if not isinstance(blocker, str) or not blocker.strip():
                    errors.append("%s GAP requires a non-empty blocker" % cid)
            day_verdict_values.append(verdict)
            counts[verdict] += 1
        missing_criteria = sorted(set(expected_criteria) - seen)
        if missing_criteria:
            errors.append("day %s missing criteria: %s" % (day, ",".join(missing_criteria[:4])))
        cleanup = day_entry.get("cleanup")
        checks = cleanup.get("checks") if isinstance(cleanup, dict) else None
        if not isinstance(checks, list):
            errors.append("day %s cleanup.checks must be an array" % day)
            checks = []
        expected_checks = {c["check_id"] for c in row["cleanup_checks"]}
        seen_checks = set()
        for check in checks:
            if not isinstance(check, dict):
                errors.append("day %s cleanup check must be an object" % day)
                continue
            check_id = check.get("check_id")
            if check_id not in expected_checks:
                errors.append("day %s unknown cleanup check: %s" % (day, check_id))
                continue
            if check_id in seen_checks:
                errors.append("duplicate cleanup check: %s" % check_id)
                continue
            seen_checks.add(check_id)
            verdict = check.get("verdict")
            if verdict not in VERDICTS:
                errors.append("%s verdict must be PASS, FAIL or GAP" % check_id)
                continue
            observed = check.get("observed")
            evidence_items = check.get("evidence") if isinstance(check.get("evidence"), list) else []
            if not isinstance(check.get("evidence"), list):
                errors.append("%s evidence must be an array" % check_id)
            kinds = set()
            for index, item in enumerate(evidence_items):
                _, kind = _check_item(item, ("alice", "bob", "both", "system"), errors, "%s evidence[%d]" % (check_id, index))
                kinds.add(kind)
            if verdict == "PASS":
                if not isinstance(observed, str) or not observed.strip():
                    errors.append("%s PASS requires observed cleanup result" % check_id)
                if not (kinds & {"cleanup", "state", "network"}):
                    errors.append("%s PASS requires cleanup/state/network evidence" % check_id)
            elif verdict == "FAIL":
                if not isinstance(observed, str) or not observed.strip():
                    errors.append("%s FAIL requires observed cleanup result" % check_id)
                if not evidence_items:
                    errors.append("%s FAIL requires at least one evidence item" % check_id)
            elif verdict == "GAP":
                blocker = check.get("blocker")
                if not isinstance(blocker, str) or not blocker.strip():
                    errors.append("%s GAP requires a non-empty blocker" % check_id)
            day_verdict_values.append(verdict)
            cleanup_counts[verdict] += 1
        missing_checks = sorted(expected_checks - seen_checks)
        if missing_checks:
            errors.append("day %s missing cleanup checks: %s" % (day, ",".join(missing_checks[:4])))
        if day_verdict_values:
            if "FAIL" in day_verdict_values:
                day_verdicts[str(day)] = "FAIL"
            elif "GAP" in day_verdict_values:
                day_verdicts[str(day)] = "GAP"
            else:
                day_verdicts[str(day)] = "PASS"
    missing_days = sorted(set(expected) - seen_days)
    if missing_days:
        errors.append("missing days: %s" % ",".join(str(day) for day in missing_days))
    if errors:
        return {
            "valid": False, "pass": False, "overall": "INVALID",
            "days": day_verdicts, "counts": counts,
            "cleanup_counts": cleanup_counts, "errors": errors,
        }
    if "FAIL" in day_verdicts.values():
        overall = "FAIL"
    elif "GAP" in day_verdicts.values():
        overall = "GAP"
    else:
        overall = "PASS"
    return {
        "valid": True, "pass": overall == "PASS", "overall": overall,
        "days": day_verdicts, "counts": counts,
        "cleanup_counts": cleanup_counts, "errors": [],
    }


def verify_offline_references(plan=None, root=ROOT):
    plan = plan or build_plan(root)
    errors = []
    try:
        fixture = load_fixture(root)
        vectors = fixture["deterministic_vectors"]
    except (OSError, ValueError) as exc:
        return {"valid": False, "errors": ["cannot load reference fixture: %s" % type(exc).__name__]}
    suites = contracts = vector_count = 0
    namespace_oid = uuid.UUID(vectors["namespace_oid"])
    mail_namespace = uuid.UUID(vectors["mail_namespace"])
    for row in plan.get("days", []):
        day = row.get("day")
        offline = row.get("offline") or {}
        for rel in offline.get("suites", []):
            suites += 1
            if not (Path(root) / rel).is_file():
                errors.append("day %s missing offline suite: %s" % (day, rel))
        for rel, token in offline.get("source_contracts", []):
            contracts += 1
            path = Path(root) / rel
            if not path.is_file():
                errors.append("day %s missing source contract file: %s" % (day, rel))
                continue
            if token not in path.read_text(encoding="utf-8"):
                errors.append("day %s source contract token not found in %s" % (day, rel))
        for vector in offline.get("vectors", []):
            vector_count += 1
            section, key, value = vector.get("section"), vector.get("key"), vector.get("value")
            try:
                if section == "row_ids":
                    actual = str(uuid.uuid5(namespace_oid, "%s:%s:%s" % (vectors["marker"], vectors["branch_id"], key)))
                    if actual != value or vectors["row_ids"].get(key) != value:
                        errors.append("day %s vector mismatch: row_ids:%s" % (day, key))
                    other = vectors.get("other_branch_row_id", {}).get(key)
                    if other is not None and other == value:
                        errors.append("day %s vector is not branch-scoped: row_ids:%s" % (day, key))
                elif section == "mail_namespace":
                    if str(mail_namespace) != value:
                        errors.append("day %s vector mismatch: mail_namespace" % day)
                elif section == "mail_users":
                    actual = vectors["mail_users"].get(key)
                    if actual != value:
                        errors.append("day %s vector mismatch: mail_users:%s" % (day, key))
                    uuid.UUID(str(value))
                elif section == "mail_ids":
                    user, rest = str(key).split(":", 1)
                    actual = str(uuid.uuid5(mail_namespace, "%s:%s" % (vectors["mail_users"][user], rest)))
                    if actual != value or vectors["mail_ids"].get(key) != value:
                        errors.append("day %s vector mismatch: mail_ids:%s" % (day, key))
                else:
                    errors.append("day %s unknown vector section: %s" % (day, section))
            except (KeyError, ValueError, TypeError):
                errors.append("day %s malformed vector reference: %s" % (day, vector.get("name")))
    return {
        "valid": not errors, "days": len(plan.get("days", [])),
        "suite_count": suites, "source_contract_count": contracts,
        "vector_count": vector_count, "errors": errors,
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description="Offline #2996/#3060 two-user day-by-day UAT prep")
    actions = parser.add_mutually_exclusive_group(required=True)
    actions.add_argument("--plan", action="store_true", help="emit deterministic plan JSON")
    actions.add_argument("--dry-run", action="store_true", help="emit dry-run execution plan JSON")
    actions.add_argument("--evidence-template", action="store_true", help="emit unfilled evidence JSON template")
    actions.add_argument("--validate-plan", metavar="PATH", help="validate a plan JSON file")
    actions.add_argument("--validate-evidence", metavar="PATH", help="validate collected evidence JSON")
    actions.add_argument("--validate-isolation", metavar="PATH", help="validate a profile-isolation preflight JSON file")
    actions.add_argument("--check-offline", action="store_true", help="verify per-day offline test/vector references")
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
            result = {"valid": False, "errors": ["invalid plan JSON: %s" % type(exc).__name__]}
            exit_code = 1
        text = canonical_json(result)
    elif args.validate_evidence:
        try:
            data = json.loads(Path(args.validate_evidence).read_text(encoding="utf-8"))
            result = validate_evidence(data)
            if not result["valid"] or (args.require_pass and not result["pass"]):
                exit_code = 1
        except (OSError, ValueError) as exc:
            result = {
                "valid": False, "pass": False, "overall": "INVALID",
                "errors": ["invalid evidence JSON: %s" % type(exc).__name__],
            }
            exit_code = 1
        text = canonical_json(result)
    elif args.validate_isolation:
        try:
            data = json.loads(Path(args.validate_isolation).read_text(encoding="utf-8"))
            result = validate_isolation_document(data)
            if not result["valid"]:
                exit_code = 1
        except (OSError, ValueError) as exc:
            result = {"valid": False, "errors": ["invalid isolation JSON: %s" % type(exc).__name__]}
            exit_code = 1
        text = canonical_json(result)
    elif args.check_offline:
        plan = build_plan()
        result = verify_offline_references(plan)
        if not result["valid"]:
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
