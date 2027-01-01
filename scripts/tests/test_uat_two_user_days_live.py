#!/usr/bin/env python3
"""Offline contract tests for #2996/#3060 two-user day-by-day UAT prep.

Run: python3 scripts/tests/test_uat_two_user_days_live.py
No server, browser, network, cargo, boteval or credentials are used. A mock
transport stands in for the live HTTP/CDP driver and the CLI is also executed
under a socket-blocking sitecustomize to prove the offline lane never dials out.
"""
import ast
import copy
import hashlib
import importlib.util
import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "uat_two_user_days_live.py"
CATALOG = ROOT / "scripts" / "uat_two_user_days_live_catalog.py"
FIXTURE = ROOT / "scripts" / "tests" / "fixtures" / "issue_2996_two_user_uat.json"

spec = importlib.util.spec_from_file_location("uat_two_user_days_live", SCRIPT)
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


def valid_isolation():
    isolation = harness.template_isolation()
    required = harness.evidence_schema()["profile_isolation_required"]
    for flag in required["flags_true"]:
        isolation[flag] = True
    for check in required["negative_checks_true"]:
        isolation["negative_checks"][check] = True
    for identity, port in (("alice", 9222), ("bob", 9224)):
        isolation["profiles"][identity] = {
            "profile_dir": "~/.cache/vibe/tmp/gb-uat-test/%s/profile" % identity,
            "cdp_port": port,
            "session_file": "~/.cache/vibe/tmp/gb-uat-test/%s/cookies.json" % identity,
            "session_file_mode": "0600",
            "auth_user_id": "uid-%s" % identity,
            "workspace_slug": "uat-0123456789abcdef",
        }
    return isolation


def isolation_document(isolation=None):
    return {
        "schema": harness.ISOLATION_SCHEMA,
        "botserver_env": "development",
        "base_url": "http://localhost:3000",
        "profile_isolation": isolation or valid_isolation(),
    }


class MockTransport:
    """In-memory stand-in for the live local HTTP/CDP transport (no I/O)."""

    def __init__(self, responses):
        self.responses = responses
        self.calls = []

    def get(self, path):
        self.calls.append(("GET", path))
        return self.responses[path]

    def post(self, path, body=None):
        self.calls.append(("POST", path, body))
        return self.responses[path]

    def validate_cleanup(self, path, body=None):
        response = self.post(path, body)
        return "HTTP %s cleanup recorded" % response["status"]


def fill_evidence(modes=None, cleanup_modes=None, template=None):
    modes = modes or {}
    cleanup_modes = cleanup_modes or {}
    plan = harness.build_plan()
    evidence = copy.deepcopy(template or harness.build_evidence_template(plan))
    evidence["run"]["commit"] = "test-commit-symbolic"
    evidence["run"]["started_at"] = "2026-12-30T00:00:00Z"
    evidence["run"]["botserver_env"] = "development"
    evidence["run"]["profile_isolation"] = valid_isolation()
    cleanup_paths = {
        check["check_id"]: check["evidence_path"]
        for row in plan["days"] for check in row["cleanup_checks"]
    }
    for row, day_entry in zip(plan["days"], evidence["days"]):
        for criterion in day_entry["criteria"]:
            cid = criterion["criterion_id"]
            mode = modes.get(cid, "PASS")
            paths = next(
                c["evidence_paths"] for day in plan["days"]
                for c in day["criteria"] if c["criterion_id"] == cid
            )
            criterion["verdict"] = mode
            criterion["observed"] = {"alice": "", "bob": ""}
            criterion["evidence"] = []
            criterion["blocker"] = ""
            if mode == "PASS":
                criterion["observed"] = {
                    "alice": "alice browser observed expected state",
                    "bob": "bob browser observed expected state",
                }
                criterion["evidence"] = [
                    {"kind": "screenshot", "actor": "alice", "path": paths["alice"]},
                    {"kind": "state", "actor": "bob", "path": paths["bob"].replace(".png", ".json")},
                ]
            elif mode == "FAIL":
                criterion["observed"]["alice"] = "alice browser saw mismatch"
                criterion["evidence"] = [
                    {"kind": "screenshot", "actor": "alice", "path": paths["alice"]},
                ]
            elif mode == "GAP":
                criterion["blocker"] = "live stack/profile unavailable for this criterion"
        for check in day_entry["cleanup"]["checks"]:
            check_id = check["check_id"]
            mode = cleanup_modes.get(check_id, "PASS")
            check["verdict"] = mode
            check["observed"] = ""
            check["evidence"] = []
            check["blocker"] = ""
            if mode == "PASS":
                check["observed"] = "fixture removed and both listings verified"
                check["evidence"] = [
                    {"kind": "cleanup", "actor": "both", "path": cleanup_paths[check_id]},
                ]
            elif mode == "FAIL":
                check["observed"] = "fixture still visible after cleanup"
                check["evidence"] = [
                    {"kind": "cleanup", "actor": "both", "path": cleanup_paths[check_id]},
                ]
            elif mode == "GAP":
                check["blocker"] = "cleanup route unavailable on local stack"
    return evidence


class TwoUserDaysLiveContract(unittest.TestCase):
    def setUp(self):
        self.plan = harness.build_plan()
        self.plan_text = harness.canonical_json(self.plan)

    def test_plan_cli_deterministic_valid_and_output(self):
        first = run_script("--plan")
        second = run_script("--plan")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(first.stdout, second.stdout)
        self.assertEqual(first.stdout, self.plan_text)
        plan = json.loads(first.stdout)
        self.assertEqual(plan["schema"], harness.SCHEMA)
        self.assertEqual(plan["issue"], 2996)
        self.assertEqual(plan["related_issues"], [3060])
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
            bad["days"][0]["criteria"][0]["statement"] = "tampered"
            bad_path = Path(tmp) / "bad.json"
            bad_path.write_text(json.dumps(bad), encoding="utf-8")
            rejected = run_script("--validate-plan", str(bad_path))
            self.assertNotEqual(rejected.returncode, 0)
            self.assertFalse(json.loads(rejected.stdout)["valid"])

    def test_days_cover_apps_and_profile_isolation_contract(self):
        days = self.plan["days"]
        self.assertEqual([row["day"] for row in days], [1, 2, 3, 4, 5, 6, 7])
        self.assertEqual(
            [row["app"] for row in days],
            ["chat", "drive", "goals", "mail", "calendar", "meet", "regression"],
        )
        self.assertEqual(self.plan["apps"], ["chat", "drive", "goals", "mail", "calendar", "meet"])
        seen_criteria, seen_steps, seen_checks = set(), set(), set()
        for row in days:
            self.assertTrue(row["title"])
            self.assertTrue(row["route"].startswith("/"))
            self.assertNotIn("/suite/", row["route"])
            self.assertTrue(row["issue_links"])
            self.assertTrue(row["criteria"])
            self.assertTrue(row["steps"])
            self.assertTrue(row["cleanup_checks"])
            for criterion in row["criteria"]:
                cid = criterion["criterion_id"]
                self.assertNotIn(cid, seen_criteria)
                seen_criteria.add(cid)
                self.assertEqual(criterion["observers"], ["alice", "bob"])
                self.assertTrue(criterion["statement"])
                for identity, path in criterion["evidence_paths"].items():
                    self.assertIn(identity, ("alice", "bob"))
                    self.assertTrue(path.startswith("~/.cache/vibe/opencode/uat2996_"))
                    self.assertTrue(path.endswith("_%s.png" % identity))
            for step in row["steps"]:
                self.assertNotIn(step["id"], seen_steps)
                seen_steps.add(step["id"])
                self.assertIn(step["actor"], ("alice", "bob", "both"))
                self.assertIn(step["phase"], ("setup", "action", "observe"))
                self.assertEqual(len(step["evidence_required"]), 4)
                self.assertTrue(step["abort_if"])
            for check in row["cleanup_checks"]:
                self.assertNotIn(check["check_id"], seen_checks)
                seen_checks.add(check["check_id"])
                self.assertEqual(check["actor"], "both")
                self.assertTrue(check["evidence_path"].startswith("~/.cache/vibe/opencode/uat2996_"))
        self.assertEqual(self.plan["runner_plan"]["criterion_count"], len(seen_criteria))
        self.assertEqual(self.plan["runner_plan"]["step_count"], len(seen_steps))
        self.assertEqual(self.plan["runner_plan"]["cleanup_check_count"], len(seen_checks))
        day7 = days[-1]
        for issue in ("#2996", "#3031", "#3033", "#3037", "#3060"):
            self.assertIn(issue, day7["issue_links"])
        day7_text = json.dumps(day7, ensure_ascii=False)
        self.assertIn("2026-12-24", day7_text)
        isolation = self.plan["profile_isolation"]
        self.assertIs(isolation["reuse_shared_rodriguez_pool_default_context_forbidden"], True)
        self.assertIs(isolation["separate_chromium_user_data_dirs"], True)
        self.assertIs(isolation["separate_loopback_cdp_ports"], True)
        self.assertIs(isolation["shared_profile_forbidden"], True)
        self.assertIs(isolation["shared_cookies_or_storage_forbidden"], True)
        self.assertEqual(isolation["cookie_files"]["owner_only_mode"], "0600")
        self.assertEqual(isolation["cookie_files"]["directory_mode"], "0700")
        self.assertIs(isolation["cookie_files"]["distinct_per_identity"], True)
        self.assertIs(isolation["cookie_files"]["never_in_repo_or_output"], True)
        self.assertEqual(isolation["local_stack"]["base_url"], "http://localhost:3000")
        self.assertIn("production", isolation["forbidden_contexts"][3])
        self.assertNotEqual(
            self.plan["profiles"]["alice"]["profile_dir_pattern"],
            self.plan["profiles"]["bob"]["profile_dir_pattern"],
        )
        self.assertNotEqual(
            self.plan["profiles"]["alice"]["cookie_file_pattern"],
            self.plan["profiles"]["bob"]["cookie_file_pattern"],
        )
        self.assertNotEqual(
            self.plan["profiles"]["alice"]["default_loopback_port"],
            self.plan["profiles"]["bob"]["default_loopback_port"],
        )
        self.assertEqual(self.plan["browser_contract"]["forbidden_automation"],
                         ["playwright", "puppeteer", "selenium"])
        self.assertIs(self.plan["browser_contract"]["raw_application_websocket_forbidden"], True)

    def test_offline_references_match_fixture_tests_and_vectors(self):
        result = harness.verify_offline_references(self.plan)
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(result["days"], 7)
        self.assertEqual(result["suite_count"], 22)
        self.assertEqual(result["source_contract_count"], 33)
        self.assertEqual(result["vector_count"], 29)
        fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))
        vectors = fixture["deterministic_vectors"]
        namespace_oid = vectors["namespace_oid"]
        mail_namespace = vectors["mail_namespace"]
        for row in self.plan["days"]:
            offline = row["offline"]
            self.assertTrue(offline["suites"])
            self.assertTrue(offline["source_contracts"])
            self.assertTrue(offline["rust_guards_ci_only"])
            for rel in offline["suites"]:
                self.assertTrue((ROOT / rel).is_file(), rel)
            for rel, token in offline["source_contracts"]:
                self.assertIn(token, (ROOT / rel).read_text(encoding="utf-8"), rel)
            for vector in offline["vectors"]:
                section, key, value = vector["section"], vector["key"], vector["value"]
                if section == "row_ids":
                    expected = uuid_v5(
                        namespace_oid,
                        "%s:%s:%s" % (vectors["marker"], vectors["branch_id"], key),
                    )
                    self.assertEqual(value, expected, key)
                    self.assertEqual(value, vectors["row_ids"][key])
                elif section == "mail_namespace":
                    self.assertEqual(value, mail_namespace)
                elif section == "mail_users":
                    self.assertEqual(value, vectors["mail_users"][key])
                    self.assertEqual(str(uuid.UUID(value)), value)
                elif section == "mail_ids":
                    user, rest = key.split(":", 1)
                    expected = uuid_v5(mail_namespace, "%s:%s" % (vectors["mail_users"][user], rest))
                    self.assertEqual(value, expected, key)
        cli = run_script("--check-offline")
        self.assertEqual(cli.returncode, 0, cli.stdout + cli.stderr)
        self.assertTrue(json.loads(cli.stdout)["valid"])
        tampered = copy.deepcopy(self.plan)
        tampered["days"][1]["offline"]["vectors"][0]["value"] = str(uuid.uuid4())
        bad = harness.verify_offline_references(tampered)
        self.assertFalse(bad["valid"])
        self.assertTrue(bad["errors"])

    def test_dry_run_lists_every_criterion_step_and_cleanup(self):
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
        self.assertEqual(dry["day_order"], [1, 2, 3, 4, 5, 6, 7])
        self.assertEqual(dry["day_count"], 7)
        self.assertEqual(dry["criterion_count"], 36)
        self.assertEqual(dry["step_count"], 30)
        self.assertEqual(dry["cleanup_check_count"], 21)
        self.assertEqual(dry["verdict_counts"], {
            "PASS": 0, "FAIL": 0, "GAP": 0, "NOT_RUN": 57,
        })
        self.assertIn("not live UAT evidence", dry["note"])
        self.assertEqual(harness.find_secret_leaks(first.stdout), [])
        self.assertNotIn("ws://", first.stdout)
        for criterion in dry["criteria"]:
            self.assertEqual(criterion["planned_status"], "NOT_RUN")
            self.assertEqual(criterion["allowed_verdicts"], ["PASS", "FAIL", "GAP"])
            self.assertNotIn("verdict", criterion)
        for step in dry["steps"]:
            self.assertEqual(step["planned_status"], "NOT_RUN")
            self.assertIn(step["actor"], ("alice", "bob", "both"))
        for check in dry["cleanup_checks"]:
            self.assertEqual(check["planned_status"], "NOT_RUN")
            self.assertTrue(check["evidence_path"].startswith("~/.cache/vibe/opencode/"))

    def test_evidence_template_and_pass_fail_gap_rollups(self):
        template = harness.build_evidence_template(self.plan)
        self.assertEqual(template["schema"], harness.EVIDENCE_SCHEMA)
        self.assertEqual(len(template["days"]), 7)
        self.assertEqual(sum(len(d["criteria"]) for d in template["days"]), 36)
        self.assertEqual(sum(len(d["cleanup"]["checks"]) for d in template["days"]), 21)
        self.assertTrue(all(
            c["verdict"] is None for d in template["days"] for c in d["criteria"]
        ))
        self.assertTrue(all(
            c["verdict"] is None for d in template["days"] for c in d["cleanup"]["checks"]
        ))
        invalid = harness.validate_evidence(template)
        self.assertFalse(invalid["valid"])
        self.assertEqual(invalid["overall"], "INVALID")
        good = fill_evidence()
        result = harness.validate_evidence(good)
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(result["overall"], "PASS")
        self.assertIs(result["pass"], True)
        self.assertEqual(result["counts"], {"PASS": 36, "FAIL": 0, "GAP": 0})
        self.assertEqual(result["cleanup_counts"], {"PASS": 21, "FAIL": 0, "GAP": 0})
        self.assertEqual(set(result["days"].values()), {"PASS"})
        failed = fill_evidence({"chat.turn.normal": "FAIL"})
        result = harness.validate_evidence(failed)
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(result["overall"], "FAIL")
        self.assertEqual(result["days"]["1"], "FAIL")
        self.assertIs(result["pass"], False)
        gap = fill_evidence({"drive.share.alice_to_bob": "GAP"})
        result = harness.validate_evidence(gap)
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(result["overall"], "GAP")
        self.assertEqual(result["days"]["2"], "GAP")
        both = fill_evidence({
            "chat.turn.normal": "FAIL",
            "drive.share.alice_to_bob": "GAP",
        })
        self.assertEqual(harness.validate_evidence(both)["overall"], "FAIL")
        cleanup_fail = fill_evidence(cleanup_modes={"goals.cleanup.fixtures": "FAIL"})
        result = harness.validate_evidence(cleanup_fail)
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(result["overall"], "FAIL")
        self.assertEqual(result["days"]["3"], "FAIL")
        cleanup_gap = fill_evidence(cleanup_modes={"meet.cleanup.fixtures": "GAP"})
        result = harness.validate_evidence(cleanup_gap)
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(result["overall"], "GAP")
        self.assertEqual(result["days"]["6"], "GAP")

    def test_validator_rejects_bad_evidence_and_cli_require_pass(self):
        good = fill_evidence()
        cases = []
        bad = copy.deepcopy(good)
        bad["days"][0]["criteria"][0]["observed"]["bob"] = ""
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"][0]["criteria"][0]["evidence"][0]["path"] = "~/work/outside.png"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"][0]["criteria"][0]["evidence"][0]["path"] = \
            "~/.cache/vibe/opencode/lp_session_cookies.json"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"][0]["criteria"][0]["verdict"] = "MAYBE"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"][0]["criteria"][0]["criterion_id"] = "unknown.criterion"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"] = bad["days"][:-1]
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"][1] = copy.deepcopy(bad["days"][0])
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["cookie"] = "value-not-allowed"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["base_url"] = "http://example.invalid:3000"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["base_url"] = "https://example.invalid"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["botserver_env"] = "production"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["live_uat_claimed"] = False
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["driver"] = "playwright"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["separate_chromium_profiles"] = False
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["shared_rodriguez_pool_default_context_rejected"] = False
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["negative_checks"]["no_shared_session_store"] = False
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["cdp_port"] = 9222
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["profile_dir"] = \
            bad["run"]["profile_isolation"]["profiles"]["alice"]["profile_dir"]
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["session_file"] = \
            bad["run"]["profile_isolation"]["profiles"]["alice"]["session_file"]
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["session_file_mode"] = "0644"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["session_file"] = \
            "~/.cache/vibe/tmp/gb-uat-test/lp_session_cookies.json"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["session_file"] = \
            "/home/user/project/cookies.json"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["auth_user_id"] = "uid-alice"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["workspace_slug"] = "uat-other"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["run"]["profile_isolation"]["profiles"]["bob"]["workspace_slug"] = "shared"
        cases.append(bad)
        bad = fill_evidence({"chat.turn.normal": "GAP"})
        next(c for c in bad["days"][0]["criteria"]
             if c["criterion_id"] == "chat.turn.normal")["blocker"] = ""
        cases.append(bad)
        bad = fill_evidence({"chat.turn.normal": "FAIL"})
        next(c for c in bad["days"][0]["criteria"]
             if c["criterion_id"] == "chat.turn.normal")["issue_links"] = []
        cases.append(bad)
        bad = fill_evidence({"chat.turn.normal": "FAIL"})
        next(c for c in bad["days"][0]["criteria"]
             if c["criterion_id"] == "chat.turn.normal")["evidence"] = []
        cases.append(bad)
        bad = copy.deepcopy(good)
        next(c for c in bad["days"][0]["criteria"]
             if c["criterion_id"] == "chat.turn.normal")["observed"]["alice"] = "password=hunter2"
        cases.append(bad)
        bad = copy.deepcopy(good)
        next(c for c in bad["days"][0]["criteria"]
             if c["criterion_id"] == "chat.turn.normal")["observed"]["alice"] = "token=" + "abcdef123456"
        cases.append(bad)
        bad = copy.deepcopy(good)
        bad["days"][0]["cleanup"]["checks"][0]["evidence"] = []
        cases.append(bad)
        bad = fill_evidence(cleanup_modes={"chat.cleanup.close_tabs": "GAP"})
        bad["days"][0]["cleanup"]["checks"][1]["blocker"] = ""
        cases.append(bad)
        for index, evidence in enumerate(cases):
            result = harness.validate_evidence(evidence)
            self.assertFalse(result["valid"], "invalid evidence case %d accepted" % index)
        with tempfile.TemporaryDirectory() as tmp:
            pass_path = Path(tmp) / "pass.json"
            fail_path = Path(tmp) / "fail.json"
            gap_path = Path(tmp) / "gap.json"
            pass_path.write_text(json.dumps(good), encoding="utf-8")
            fail_path.write_text(json.dumps(fill_evidence({"chat.turn.normal": "FAIL"})), encoding="utf-8")
            gap_path.write_text(json.dumps(fill_evidence({"chat.turn.normal": "GAP"})), encoding="utf-8")
            self.assertEqual(run_script("--validate-evidence", str(pass_path), "--require-pass").returncode, 0)
            self.assertEqual(run_script("--validate-evidence", str(fail_path)).returncode, 0)
            self.assertNotEqual(run_script("--validate-evidence", str(fail_path), "--require-pass").returncode, 0)
            self.assertNotEqual(run_script("--validate-evidence", str(gap_path), "--require-pass").returncode, 0)
            bad_path = Path(tmp) / "bad.json"
            bad_path.write_text("{not json", encoding="utf-8")
            self.assertNotEqual(run_script("--validate-evidence", str(bad_path)).returncode, 0)

    def test_isolation_preflight_and_owner_only_session_file_checks(self):
        doc = isolation_document()
        result = harness.validate_isolation_document(doc)
        self.assertTrue(result["valid"], result["errors"])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "preflight.json"
            path.write_text(json.dumps(doc), encoding="utf-8")
            cli = run_script("--validate-isolation", str(path))
            self.assertEqual(cli.returncode, 0, cli.stdout)
            self.assertTrue(json.loads(cli.stdout)["valid"])
            bad_doc = copy.deepcopy(doc)
            bad_doc["profile_isolation"]["profiles"]["bob"]["cdp_port"] = 9222
            path.write_text(json.dumps(bad_doc), encoding="utf-8")
            self.assertNotEqual(run_script("--validate-isolation", str(path)).returncode, 0)
            bad_doc = copy.deepcopy(doc)
            bad_doc["profile_isolation"]["profiles"]["alice"]["session_file"] = \
                "~/.cache/vibe/tmp/rodriguez-pool-default-context/cookies.json"
            self.assertFalse(harness.validate_isolation_document(bad_doc)["valid"])
            bad_doc = copy.deepcopy(doc)
            bad_doc["base_url"] = "https://example.invalid"
            self.assertFalse(harness.validate_isolation_document(bad_doc)["valid"])
        cache_root = Path.home() / ".cache/vibe/tmp"
        cache_root.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cache_root) as tmp:
            run_dir = Path(tmp) / "alice"
            run_dir.mkdir(mode=0o700)
            os.chmod(run_dir, 0o700)
            session = run_dir / "cookies.json"
            session.write_text("", encoding="utf-8")
            os.chmod(session, 0o600)
            meta = harness.check_owner_only_session_file(session)
            self.assertEqual(meta["mode"], "0600")
            self.assertEqual(meta["directory_mode"], "0700")
            self.assertTrue(meta["regular"])
            self.assertFalse(meta["symlink"])
            os.chmod(session, 0o644)
            with self.assertRaises(ValueError):
                harness.check_owner_only_session_file(session)
            os.chmod(session, 0o600)
            link = run_dir / "link.json"
            link.symlink_to(session)
            with self.assertRaises(ValueError):
                harness.check_owner_only_session_file(link)
            os.chmod(run_dir, 0o755)
            with self.assertRaises(ValueError):
                harness.check_owner_only_session_file(session)
            os.chmod(run_dir, 0o700)
            self.assertEqual(harness.check_owner_only_session_file(session)["mode"], "0600")

    def test_sources_have_no_network_imports_and_work_under_mocked_transport(self):
        forbidden = {
            "socket", "http", "requests", "websocket", "websockets",
            "ssl", "aiohttp", "subprocess",
        }
        for path in (SCRIPT, CATALOG):
            source = path.read_text(encoding="utf-8")
            tree = ast.parse(source)
            imports = set()
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    imports.update(alias.name for alias in node.names)
                elif isinstance(node, ast.ImportFrom) and node.module:
                    imports.add(node.module)
            roots = {name.split(".")[0] for name in imports}
            self.assertEqual(roots & forbidden, set(), str(path))
            for name in imports:
                if name.startswith("urllib"):
                    self.assertEqual(name, "urllib.parse", str(path))
        transport = MockTransport({
            "/api/auth/me": {"alice": "uid-alice", "bob": "uid-bob"},
            "/cleanup": {"status": 200},
        })
        auth = transport.get("/api/auth/me")
        self.assertNotEqual(auth["alice"], auth["bob"])
        status = transport.validate_cleanup("/cleanup", {"fixture": "run"})
        self.assertIn("HTTP 200", status)
        self.assertEqual(transport.calls[0], ("GET", "/api/auth/me"))
        self.assertEqual(transport.calls[1], ("POST", "/cleanup", {"fixture": "run"}))
        evidence = fill_evidence()
        evidence["days"][0]["cleanup"]["checks"][0]["observed"] = status
        self.assertEqual(harness.validate_evidence(evidence)["overall"], "PASS")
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
            plan_path = Path(tmp) / "plan.json"
            dry_path = Path(tmp) / "dry.json"
            template_path = Path(tmp) / "template.json"
            pass_path = Path(tmp) / "pass.json"
            isolation_path = Path(tmp) / "isolation.json"
            plan_path.write_text(json.dumps(self.plan), encoding="utf-8")
            pass_path.write_text(json.dumps(evidence), encoding="utf-8")
            isolation_path.write_text(json.dumps(isolation_document()), encoding="utf-8")
            env = {"PYTHONPATH": str(Path(tmp)) + os.pathsep + os.environ.get("PYTHONPATH", "")}
            for args in (
                ("--plan",),
                ("--dry-run",),
                ("--evidence-template",),
                ("--check-offline",),
                ("--validate-plan", str(plan_path)),
                ("--validate-evidence", str(pass_path), "--require-pass"),
                ("--validate-isolation", str(isolation_path)),
            ):
                result = run_script(*args, env=env)
                self.assertEqual(result.returncode, 0, "%s: %s %s" % (args, result.stdout, result.stderr))
            self.assertEqual(run_script("--dry-run", env=env).stdout,
                             run_script("--dry-run").stdout)
            self.assertTrue(json.loads(run_script("--evidence-template", env=env).stdout)["schema"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
