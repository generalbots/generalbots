"""Offline evidence validator for the #3060 two-user Office realtime UAT."""
from __future__ import annotations

from uat_office_realtime_two_user_catalog import (
    EVIDENCE_KINDS, EVIDENCE_PREFIXES, EVIDENCE_SCHEMA, ISSUE, VERDICTS,
    canonical_json, find_forbidden_keys, find_secret_leaks, scenario_matrix,
)


def _check_item(item, allowed_actors, errors, where):
    if not isinstance(item, dict):
        errors.append("%s must be an object" % where)
        return None
    if item.get("kind") not in EVIDENCE_KINDS:
        errors.append("%s kind must be one of %s" % (where, ",".join(EVIDENCE_KINDS)))
    actor = item.get("actor")
    path = item.get("path")
    if actor not in allowed_actors:
        errors.append("%s actor must be owner or collaborator" % where)
    if (not isinstance(path, str) or "://" in path or ".." in path
            or not path.startswith(EVIDENCE_PREFIXES)):
        errors.append("%s path must stay under an approved evidence directory" % where)
    return actor


def validate_evidence(evidence):
    errors = []
    if not isinstance(evidence, dict):
        return {"valid": False, "pass": False, "overall": "INVALID", "errors": ["evidence must be a JSON object"]}
    if evidence.get("schema") != EVIDENCE_SCHEMA:
        errors.append("evidence schema must be %s" % EVIDENCE_SCHEMA)
    if evidence.get("issue") != ISSUE:
        errors.append("evidence issue must be %d" % ISSUE)
    leaks = find_secret_leaks(canonical_json(evidence))
    if leaks:
        errors.append("evidence contains forbidden secret/host pattern: %s" % leaks[0])
    forbidden = find_forbidden_keys(evidence)
    if forbidden:
        errors.append("evidence contains forbidden secret-like key: %s" % forbidden[0])
    run = evidence.get("run")
    if not isinstance(run, dict):
        errors.append("evidence run must be an object")
    else:
        for field in ("driver", "commit", "base_url", "started_at"):
            if not isinstance(run.get(field), str) or not run.get(field).strip():
                errors.append("run.%s must be a non-empty string" % field)
        if sorted(run.get("profiles", [])) != ["collaborator", "owner"]:
            errors.append("run.profiles must contain owner and collaborator")
        if run.get("live_uat_claimed") is not True:
            errors.append("run.live_uat_claimed must be true")
    expected = {row["issue"]: row for row in scenario_matrix()}
    scenarios = evidence.get("scenarios")
    if not isinstance(scenarios, list):
        return {"valid": False, "pass": False, "overall": "INVALID", "errors": errors + ["evidence scenarios must be an array"]}
    seen_issues = set()
    seen_criteria = set()
    verdicts_by_issue = {}
    counts = {"PASS": 0, "FAIL": 0, "GAP": 0}
    for scenario in scenarios:
        if not isinstance(scenario, dict):
            errors.append("scenario must be an object")
            continue
        issue = scenario.get("issue")
        if issue not in expected:
            errors.append("unknown scenario issue: %s" % issue)
            continue
        if issue in seen_issues:
            errors.append("duplicate scenario issue: %s" % issue)
        seen_issues.add(issue)
        row = expected[issue]
        for field in ("app", "scenario_id", "fixture_id"):
            if scenario.get(field) != row[field]:
                errors.append("issue %s %s must be %s" % (issue, field, row[field]))
        expected_criteria = {c["criterion_id"]: c for c in row["criteria"]}
        criteria = scenario.get("criteria")
        if not isinstance(criteria, list) or not criteria:
            errors.append("issue %s criteria must be a non-empty array" % issue)
            continue
        issue_verdicts = []
        for criterion in criteria:
            if not isinstance(criterion, dict):
                errors.append("issue %s criterion must be an object" % issue)
                continue
            cid = criterion.get("criterion_id")
            if cid not in expected_criteria:
                errors.append("issue %s unknown criterion: %s" % (issue, cid))
                continue
            if cid in seen_criteria:
                errors.append("duplicate criterion: %s" % cid)
                continue
            seen_criteria.add(cid)
            spec = expected_criteria[cid]
            verdict = criterion.get("verdict")
            if verdict not in VERDICTS:
                errors.append("%s verdict must be PASS, FAIL or GAP" % cid)
                continue
            observed = criterion.get("observed") or {}
            if not isinstance(observed, dict):
                errors.append("%s observed must be an object" % cid)
                observed = {}
            evidence_items = criterion.get("evidence") or []
            if not isinstance(evidence_items, list):
                errors.append("%s evidence must be an array" % cid)
                evidence_items = []
            actors = set()
            for index, item in enumerate(evidence_items):
                actor = _check_item(item, spec["observers"], errors, "%s evidence[%d]" % (cid, index))
                if actor:
                    actors.add(actor)
            if verdict == "PASS":
                for observer in spec["observers"]:
                    value = observed.get(observer)
                    if not isinstance(value, str) or not value.strip():
                        errors.append("%s PASS requires observed.%s" % (cid, observer))
                    if observer not in actors:
                        errors.append("%s PASS requires evidence for %s" % (cid, observer))
            elif verdict == "FAIL":
                if not any(isinstance(observed.get(o), str) and observed.get(o).strip() for o in spec["observers"]):
                    errors.append("%s FAIL requires at least one observer observation" % cid)
                if not evidence_items:
                    errors.append("%s FAIL requires at least one evidence item" % cid)
            elif verdict == "GAP":
                blocker = criterion.get("blocker")
                if not isinstance(blocker, str) or not blocker.strip():
                    errors.append("%s GAP requires a non-empty blocker" % cid)
            issue_verdicts.append(verdict)
            counts[verdict] += 1
        if issue_verdicts:
            if "FAIL" in issue_verdicts:
                verdicts_by_issue[str(issue)] = "FAIL"
            elif "GAP" in issue_verdicts:
                verdicts_by_issue[str(issue)] = "GAP"
            else:
                verdicts_by_issue[str(issue)] = "PASS"
    missing_issues = sorted(set(expected) - seen_issues)
    if missing_issues:
        errors.append("missing scenario issues: %s" % ",".join(str(i) for i in missing_issues))
    expected_cids = {c["criterion_id"] for row in expected.values() for c in row["criteria"]}
    missing_criteria = sorted(expected_cids - seen_criteria)
    if missing_criteria:
        errors.append("missing criteria: %s" % ",".join(missing_criteria[:5]))
    if errors:
        return {
            "valid": False, "pass": False, "overall": "INVALID",
            "issues": verdicts_by_issue, "counts": counts, "errors": errors,
        }
    if "FAIL" in verdicts_by_issue.values():
        overall = "FAIL"
    elif "GAP" in verdicts_by_issue.values():
        overall = "GAP"
    else:
        overall = "PASS"
    return {
        "valid": True,
        "pass": overall == "PASS",
        "overall": overall,
        "issues": verdicts_by_issue,
        "counts": counts,
        "errors": [],
    }
