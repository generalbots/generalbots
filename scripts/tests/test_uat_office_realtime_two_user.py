#!/usr/bin/env python3
"""Offline contract tests for #3060 two-user Office realtime UAT harness.

Run: python3 scripts/tests/test_uat_office_realtime_two_user.py
No server, browser, network, cargo, credentials or browser driver is used.
"""
import ast
import copy
import hashlib
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "uat_office_realtime_two_user.py"
CATALOG = ROOT / "scripts" / "uat_office_realtime_two_user_catalog.py"
EVIDENCE_MOD = ROOT / "scripts" / "uat_office_realtime_two_user_evidence.py"
FIXTURE = ROOT / "scripts" / "tests" / "fixtures" / "uat_office_realtime_two_user_matrix.json"

spec = importlib.util.spec_from_file_location("uat_office_realtime_two_user", SCRIPT)
harness = importlib.util.module_from_spec(spec)
spec.loader.exec_module(harness)


def run_script(*args, env=None):
    merged = dict(os.environ)
    if env:
        merged.update(env)
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        cwd=str(ROOT), env=merged, text=True, capture_output=True, timeout=30,
    )


def uuid_v5(namespace, name):
    digest = hashlib.sha1(uuid.UUID(namespace).bytes + name.encode("utf-8")).digest()
    return str(uuid.UUID(bytes=digest[:16], version=5))


def fill_evidence(modes=None, template=None):
    """Fill template; modes maps criterion_id -> PASS/FAIL/GAP (default PASS)."""
    modes = modes or {}
    evidence = copy.deepcopy(template or harness.build_evidence_template(harness.build_plan()))
    plan = harness.build_plan()
    paths = {
        criterion["criterion_id"]: criterion["evidence_paths"]
        for row in plan["scenario_matrix"] for criterion in row["criteria"]
    }
    evidence["run"]["commit"] = "test-commit-symbolic"
    evidence["run"]["started_at"] = "2026-12-30T00:00:00Z"
    for scenario in evidence["scenarios"]:
        for criterion in scenario["criteria"]:
            cid = criterion["criterion_id"]
            mode = modes.get(cid, "PASS")
            criterion["verdict"] = mode
            criterion["observed"] = {"owner": "", "collaborator": ""}
            criterion["evidence"] = []
            criterion["blocker"] = ""
            if mode == "PASS":
                criterion["observed"] = {
                    "owner": "owner browser observed expected state",
                    "collaborator": "collaborator browser observed expected state",
                }
                criterion["evidence"] = [
                    {"kind": "screenshot", "actor": "owner", "path": paths[cid]["owner"]},
                    {"kind": "state", "actor": "collaborator", "path": paths[cid]["collaborator"].replace(".png", ".json")},
                ]
            elif mode == "FAIL":
                criterion["observed"]["owner"] = "owner browser saw mismatch"
                criterion["observed"]["collaborator"] = "collaborator browser saw mismatch"
                criterion["evidence"] = [
                    {"kind": "screenshot", "actor": "owner", "path": paths[cid]["owner"]},
                ]
            elif mode == "GAP":
                criterion["blocker"] = "live stack/profile unavailable for this criterion"
    return evidence


class OfficeRealtimeTwoUserContract(unittest.TestCase):
    def setUp(self):
        self.plan = harness.build_plan()
        self.plan_text = harness.canonical_json(self.plan)
        self.fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))

    def test_plan_cli_deterministic_valid_and_output(self):
        first = run_script("--plan")
        second = run_script("--plan")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(first.stdout, second.stdout)
        self.assertEqual(first.stdout, self.plan_text)
        plan = json.loads(first.stdout)
        self.assertEqual(plan["schema"], harness.SCHEMA)
        self.assertEqual(plan["issue"], 3060)
        self.assertIs(plan["offline_only"], True)
        self.assertIs(plan["live_uat_claimed"], False)
        self.assertIs(plan["network_used"], False)
        self.assertIs(plan["deterministic"], True)
        self.assertEqual(harness.validate_plan(plan), [])
        self.assertEqual(harness.find_secret_leaks(first.stdout), [])
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "plan.json"
            self.assertEqual(run_script("--plan", "--output", str(out)).returncode, 0)
            self.assertEqual(out.read_text(encoding="utf-8"), self.plan_text)
            valid = run_script("--validate-plan", str(out))
            self.assertEqual(valid.returncode, 0, valid.stdout)
            self.assertTrue(json.loads(valid.stdout)["valid"])
            bad = copy.deepcopy(plan)
            bad["live_uat_claimed"] = True
            bad["scenario_matrix"][0]["criteria"][0]["statement"] = "tampered"
            bad_path = Path(tmp) / "bad.json"
            bad_path.write_text(json.dumps(bad), encoding="utf-8")
            rejected = run_script("--validate-plan", str(bad_path))
            self.assertNotEqual(rejected.returncode, 0)
            self.assertFalse(json.loads(rejected.stdout)["valid"])

    def test_catalog_matches_independent_fixture_and_vectors(self):
        f = self.fixture
        self.assertEqual(self.plan["runner_plan"]["issue_order"], f["expected_issue_order"])
        self.assertEqual(f["expected_issue_order"], list(range(3012, 3020)) + list(range(3050, 3060)))
        self.assertEqual(len(self.plan["runner_plan"]["issue_order"]), f["expected_counts"]["issues"])
        self.assertEqual(self.plan["runner_plan"]["criterion_count"], f["expected_counts"]["criteria"])
        self.assertEqual(self.plan["runner_plan"]["step_count"], f["expected_counts"]["steps"])
        self.assertEqual(set(self.plan["profiles"]), {"owner", "collaborator"})
        for role, expected in f["profiles"].items():
            self.assertEqual(self.plan["profiles"][role]["role"], expected["role"])
            self.assertEqual(self.plan["profiles"][role]["local_fixture"], expected["local_fixture"])
            self.assertTrue(self.plan["profiles"][role]["required_checks"])
        self.assertNotEqual(
            self.plan["profiles"]["owner"]["local_fixture"],
            self.plan["profiles"]["collaborator"]["local_fixture"],
        )
        self.assertEqual(self.plan["evidence_schema"]["verdicts"], f["verdicts"])
        self.assertEqual(self.plan["evidence_schema"]["evidence_kinds"], f["evidence_kinds"])
        self.assertEqual(self.plan["evidence_schema"]["evidence_path_prefixes"], f["evidence_prefixes"])
        self.assertEqual(self.plan["browser_contract"]["forbidden_automation"], f["forbidden_automation"])
        self.assertIs(self.plan["browser_contract"]["direct_fragments_forbidden"], True)
        self.assertIs(self.plan["browser_contract"]["raw_application_websocket_forbidden"], True)
        vector_contract = f["fixture_vector_contract"]
        self.assertEqual(self.plan["fixture_vectors"]["marker"], vector_contract["marker"])
        self.assertEqual(self.plan["fixture_vectors"]["branch_id"], vector_contract["branch_id"])
        self.assertEqual(self.plan["fixture_vectors"]["namespace_oid"], vector_contract["namespace_oid"])
        for app, expected in f["fixtures"].items():
            fixture = self.plan["fixtures"][app]
            self.assertEqual(fixture["fixture_id"], expected["fixture_id"])
            self.assertEqual(fixture["resource_type"], expected["resource_type"])
            self.assertEqual(fixture["route"], expected["route"])
            self.assertEqual(fixture["vector"], expected["vector"])
            self.assertEqual(fixture["share_vector"], expected["share_vector"])
            prefix = "%s:%s:%s:" % (vector_contract["marker"], vector_contract["branch_id"], "office")
            self.assertEqual(uuid_v5(vector_contract["namespace_oid"], prefix + expected["fixture_id"]), fixture["vector"])
            share_key = "collab-share-" + expected["fixture_id"]
            self.assertEqual(uuid_v5(vector_contract["namespace_oid"], prefix + share_key), fixture["share_vector"])

    def test_scenario_matrix_covers_all_issues_topics_and_fixtures(self):
        matrix = self.plan["scenario_matrix"]
        self.assertEqual([row["issue"] for row in matrix], self.fixture["expected_issue_order"])
        self.assertEqual(len({row["scenario_id"] for row in matrix}), 18)
        seen_criteria = set()
        seen_steps = set()
        for row in matrix:
            issue = row["issue"]
            self.assertEqual(row["app"], self.fixture["issue_apps"][str(issue)])
            self.assertEqual(row["topics"], self.fixture["issue_topics"][str(issue)])
            fixture = self.plan["fixtures"][row["app"]]
            self.assertEqual(row["fixture_id"], fixture["fixture_id"])
            self.assertEqual(row["route"], fixture["route"])
            self.assertIn(row["route"], ("/docs", "/sheet", "/slides"))
            self.assertNotIn("/suite/", row["route"])
            self.assertTrue(row["uat_refs"])
            self.assertTrue(row["criteria"])
            self.assertTrue(row["steps"])
            for criterion in row["criteria"]:
                cid = criterion["criterion_id"]
                self.assertNotIn(cid, seen_criteria)
                seen_criteria.add(cid)
                self.assertEqual(criterion["observers"], ["owner", "collaborator"])
                for observer, path in criterion["evidence_paths"].items():
                    self.assertIn(observer, ("owner", "collaborator"))
                    self.assertTrue(path.startswith("~/.cache/vibe/opencode/uat%d_" % issue))
                    self.assertTrue(path.endswith("_%s.png" % observer))
            for step in row["steps"]:
                self.assertNotIn(step["id"], seen_steps)
                seen_steps.add(step["id"])
                self.assertEqual(step["issue"], issue)
                self.assertEqual(step["fixture_id"], row["fixture_id"])
                self.assertEqual(step["route"], row["route"])
                self.assertIn(step["actor"], ("owner", "collaborator", "both"))
                self.assertIn(step["phase"], ("setup", "action", "observe"))
                self.assertTrue(step["abort_if"])
                self.assertEqual(len(step["evidence_required"]), 4)
        self.assertEqual(seen_criteria, {
            c["criterion_id"] for row in matrix for c in row["criteria"]
        })
        coverage = self.plan["topic_coverage"]
        for topic in self.fixture["required_topics"]:
            self.assertIn(topic, coverage)
            self.assertTrue(coverage[topic], "required topic %s is not covered" % topic)
        self.assertEqual(self.plan["required_topics"], self.fixture["required_topics"])
        self.assertEqual(
            coverage,
            {topic: sorted(row["issue"] for row in matrix if topic in row["topics"])
             for topic in self.plan["topic_order"]},
        )

    def test_dry_run_plan_has_no_live_claim_and_lists_every_criterion(self):
        first = run_script("--dry-run")
        second = run_script("--dry-run")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(first.stdout, second.stdout)
        dry = json.loads(first.stdout)
        self.assertEqual(dry["schema"], harness.DRY_RUN_SCHEMA)
        self.assertEqual(dry["mode"], "dry_run")
        self.assertEqual(dry["execution"], "not_executed")
        self.assertIs(dry["offline_only"], True)
        self.assertIs(dry["network_used"], False)
        self.assertIs(dry["live_uat_claimed"], False)
        self.assertIs(dry["plan_valid"], True)
        self.assertEqual(dry["validation_errors"], [])
        self.assertEqual(dry["plan_sha256"], harness.plan_sha256(self.plan))
        self.assertEqual(dry["issue_order"], self.fixture["expected_issue_order"])
        self.assertEqual(dry["scenario_count"], 18)
        self.assertEqual(dry["criterion_count"], self.fixture["expected_counts"]["criteria"])
        self.assertEqual(dry["step_count"], self.fixture["expected_counts"]["steps"])
        self.assertEqual(dry["verdict_values"], ["PASS", "FAIL", "GAP"])
        self.assertEqual(dry["verdict_counts"], {
            "PASS": 0, "FAIL": 0, "GAP": 0, "NOT_RUN": dry["criterion_count"],
        })
        self.assertIn("not live UAT", dry["note"])
        self.assertEqual(harness.find_secret_leaks(first.stdout), [])
        self.assertNotIn("ws://", first.stdout)
        for criterion in dry["criteria"]:
            self.assertEqual(criterion["planned_status"], "NOT_RUN")
            self.assertEqual(criterion["allowed_verdicts"], ["PASS", "FAIL", "GAP"])
            self.assertNotIn("verdict", criterion)
            self.assertTrue(criterion["evidence_paths"]["owner"].startswith("~/.cache/vibe/opencode/"))
        for step in dry["steps"]:
            self.assertEqual(step["planned_status"], "NOT_RUN")
            self.assertTrue(step["action"])
            self.assertIn(step["route"], ("/docs", "/sheet", "/slides"))

    def test_evidence_template_is_unfilled_and_validator_rolls_up(self):
        template = harness.build_evidence_template(self.plan)
        self.assertEqual(template["schema"], harness.EVIDENCE_SCHEMA)
        self.assertEqual(len(template["scenarios"]), 18)
        self.assertEqual(sum(len(s["criteria"]) for s in template["scenarios"]), 30)
        self.assertTrue(all(c["verdict"] is None for s in template["scenarios"] for c in s["criteria"]))
        invalid = harness.validate_evidence(template)
        self.assertFalse(invalid["valid"])
        self.assertEqual(invalid["overall"], "INVALID")
        good = fill_evidence()
        result = harness.validate_evidence(good)
        self.assertEqual(result["valid"], True, result["errors"])
        self.assertEqual(result["overall"], "PASS")
        self.assertIs(result["pass"], True)
        self.assertEqual(result["counts"], {"PASS": 30, "FAIL": 0, "GAP": 0})
        self.assertEqual(set(result["issues"].values()), {"PASS"})
        failed = fill_evidence({"docs.presence.avatars_typing": "FAIL"})
        result = harness.validate_evidence(failed)
        self.assertEqual(result["valid"], True, result["errors"])
        self.assertEqual(result["overall"], "FAIL")
        self.assertEqual(result["issues"]["3012"], "FAIL")
        self.assertIs(result["pass"], False)
        gap = fill_evidence({"sheet.presence.active_cell_typing": "GAP"})
        result = harness.validate_evidence(gap)
        self.assertEqual(result["valid"], True, result["errors"])
        self.assertEqual(result["overall"], "GAP")
        self.assertEqual(result["issues"]["3050"], "GAP")
        both = fill_evidence({
            "docs.presence.avatars_typing": "FAIL",
            "sheet.presence.active_cell_typing": "GAP",
        })
        self.assertEqual(harness.validate_evidence(both)["overall"], "FAIL")

    def test_validator_rejects_bad_evidence_and_cli_require_pass(self):
        good = fill_evidence()
        cases = []
        bad = copy.deepcopy(good)
        bad["scenarios"][0]["criteria"][0]["observed"]["collaborator"] = ""
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["scenarios"][0]["criteria"][0]["evidence"] = [
            {"kind": "screenshot", "actor": "owner", "path": "~/work/outside.png"}
        ]
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["scenarios"][0]["criteria"][0]["verdict"] = "MAYBE"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["scenarios"][0]["criteria"][0]["criterion_id"] = "unknown.criterion"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["scenarios"] = bad["scenarios"][:-1]
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["cookie"] = "value-not-allowed"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["base_url"] = "https://real.example.com"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["live_uat_claimed"] = False
        cases.append(bad)
        bad = fill_evidence({"docs.presence.avatars_typing": "GAP"})
        bad["scenarios"][0]["criteria"][0]["blocker"] = ""
        cases.append(bad)
        for index, evidence in enumerate(cases):
            result = harness.validate_evidence(evidence)
            self.assertFalse(result["valid"], "invalid evidence case %d accepted" % index)
        with tempfile.TemporaryDirectory() as tmp:
            pass_path = Path(tmp) / "pass.json"
            fail_path = Path(tmp) / "fail.json"
            gap_path = Path(tmp) / "gap.json"
            pass_path.write_text(json.dumps(good), encoding="utf-8")
            fail_path.write_text(json.dumps(fill_evidence({"docs.presence.avatars_typing": "FAIL"})), encoding="utf-8")
            gap_path.write_text(json.dumps(fill_evidence({"sheet.presence.active_cell_typing": "GAP"})), encoding="utf-8")
            self.assertEqual(run_script("--validate-evidence", str(pass_path), "--require-pass").returncode, 0)
            self.assertEqual(run_script("--validate-evidence", str(fail_path)).returncode, 0)
            self.assertNotEqual(run_script("--validate-evidence", str(fail_path), "--require-pass").returncode, 0)
            self.assertNotEqual(run_script("--validate-evidence", str(gap_path), "--require-pass").returncode, 0)
            bad_path = Path(tmp) / "bad.json"
            bad_path.write_text("{not json", encoding="utf-8")
            self.assertNotEqual(run_script("--validate-evidence", str(bad_path)).returncode, 0)

    def test_sources_have_no_network_imports_and_work_with_network_disabled(self):
        forbidden = {"socket", "urllib", "http", "requests", "websocket", "websockets", "ssl", "aiohttp"}
        for path in (SCRIPT, CATALOG, EVIDENCE_MOD):
            source = path.read_text(encoding="utf-8")
            tree = ast.parse(source)
            imports = set()
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    imports.update(alias.name.split(".")[0] for alias in node.names)
                elif isinstance(node, ast.ImportFrom) and node.module:
                    imports.add(node.module.split(".")[0])
            self.assertEqual(imports & forbidden, set(), str(path))
        with tempfile.TemporaryDirectory() as tmp:
            blocker = Path(tmp) / "sitecustomize.py"
            blocker.write_text(
                "import socket, urllib.request, http.client\n"
                "def _deny(*args, **kwargs):\n"
                "    raise RuntimeError('network disabled in offline test')\n"
                "socket.socket.connect = _deny\n"
                "socket.create_connection = _deny\n"
                "socket.getaddrinfo = _deny\n"
                "urllib.request.urlopen = _deny\n"
                "http.client.HTTPConnection.connect = _deny\n",
                encoding="utf-8",
            )
            env = {"PYTHONPATH": str(Path(tmp)) + os.pathsep + os.environ.get("PYTHONPATH", "")}
            self.assertEqual(run_script("--plan", env=env).returncode, 0)
            self.assertEqual(run_script("--dry-run", env=env).returncode, 0)
            self.assertEqual(run_script("--evidence-template", env=env).returncode, 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
