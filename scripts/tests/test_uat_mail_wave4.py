#!/usr/bin/env python3
"""Offline tests for #4752 Mail wave4 plan/dry-run and loopback API runner.

No server, browser, network, cargo or real credentials are used. Live API
checks run against a patched in-process HTTPConnection while socket.socket is
blocked. Run: python3 scripts/tests/test_uat_mail_wave4.py
"""
import copy
import http.client
import io
import json
import os
import socket
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "scripts"
sys.path.insert(0, str(SCRIPTS))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import uat_mail_wave4 as wave4  # noqa: E402
import uat_mail_wave4_lib as lib  # noqa: E402
import uat_mail_wave4_plan as plan_mod  # noqa: E402
from fake_mail_wave4_server import (  # noqa: E402
    FIXTURE_ID, REAL_ID, FakeMailServer, uid,
)

SCRIPT = SCRIPTS / "uat_mail_wave4.py"


def make_tmpdir():
    base = Path.home() / ".cache/vibe/tmp"
    base.mkdir(parents=True, exist_ok=True)
    return tempfile.TemporaryDirectory(prefix="gb-4752-w4-", dir=str(base))


def run_cli(*args, env=None):
    merged = dict(os.environ)
    if env:
        merged.update(env)
    return subprocess.run([sys.executable, str(SCRIPT), *args], cwd=str(ROOT),
                          env=merged, text=True, capture_output=True, timeout=30)


def call_main(args, server=None):
    out, err = io.StringIO(), io.StringIO()
    from contextlib import ExitStack
    with ExitStack() as stack:
        stack.enter_context(mock.patch.object(socket, "socket", side_effect=AssertionError("no real socket")))
        stack.enter_context(mock.patch("sys.stdout", out))
        stack.enter_context(mock.patch("sys.stderr", err))
        if server is not None:
            stack.enter_context(mock.patch.object(http.client, "HTTPConnection", server.connection_class()))
        rc = wave4.main(args)
    return rc, out.getvalue(), err.getvalue()


def write_session(directory, mode=0o600, domain="localhost"):
    path = Path(directory) / "session.json"
    path.write_text(json.dumps([
        {"name": "gb_session", "value": "SECRETSESSIONVALUE", "domain": domain},
        {"name": "csrf_token", "value": "csrftokenvalue", "domain": domain},
    ]))
    path.chmod(mode)
    return path


class MailWave4Tests(unittest.TestCase):
    def test_plan_dry_run_cli_deterministic_valid_and_scoped(self):
        first = run_cli("--plan")
        second = run_cli("--plan")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(first.stdout, second.stdout)
        plan = json.loads(first.stdout)
        self.assertEqual(plan["schema"], plan_mod.SCHEMA)
        self.assertEqual(plan["issue"], 4752)
        self.assertIs(plan["offline_only"], True)
        self.assertIs(plan["network_used"], False)
        self.assertIs(plan["live_uat_claimed"], False)
        self.assertEqual(plan_mod.validate_plan(plan), [])
        self.assertEqual(lib.find_secret_leaks(plan), [])
        dry = run_cli("--dry-run")
        self.assertEqual(dry.returncode, 0, dry.stderr)
        self.assertEqual(run_cli("--dry-run").stdout, dry.stdout)
        dry_data = json.loads(dry.stdout)
        self.assertEqual(dry_data["schema"], plan_mod.DRY_RUN_SCHEMA)
        self.assertEqual(dry_data["execution"], "not_executed")
        self.assertIs(dry_data["plan_valid"], True)
        self.assertEqual(dry_data["step_count"], 28)
        self.assertIs(dry_data["browser_uat_claimed"], False)
        with make_tmpdir() as tmp:
            out = Path(tmp) / "plan.json"
            written = run_cli("--plan", "--output", str(out))
            self.assertEqual(written.returncode, 0)
            self.assertEqual(out.read_text(), first.stdout)
            valid = run_cli("--validate-plan", str(out))
            self.assertEqual(valid.returncode, 0, valid.stdout)
            self.assertTrue(json.loads(valid.stdout)["valid"])
            bad = copy.deepcopy(plan)
            bad["steps"][0]["assertions"] = ["tampered"]
            bad_path = Path(tmp) / "bad.json"
            bad_path.write_text(json.dumps(bad))
            rejected = run_cli("--validate-plan", str(bad_path))
            self.assertNotEqual(rejected.returncode, 0)
            self.assertFalse(json.loads(rejected.stdout)["valid"])

    def test_plan_covers_wave4_blockers_flows_cleanup_and_own_tab_rules(self):
        plan = plan_mod.build_plan()
        by_id = {s["id"]: s for s in plan["steps"]}
        self.assertEqual([s["order"] for s in plan["steps"]], list(range(1, 29)))
        for topic in plan_mod.TOPICS:
            self.assertTrue(plan["topic_coverage"][topic], topic)
        text = json.dumps(plan)
        for needle in ("selectedEmails", ".selected-count", "#bulk-actions", "buttons enabled",
                       "second DELETE status 404 not 200", "status 404 not 500",
                       "404 with {signature:null}", "real active primary", "local_sent_only",
                       "In-Reply-To", "Marcador criado", "Mensagem encaminhada",
                       "delivery=local_sent_only", "Target.closeTarget", "LP_DEFAULT_CONTEXT=1"):
            self.assertIn(needle, text, needle)
        bc = plan["browser_contract"]
        self.assertEqual(bc["shared_pool_owner"], "rodriguez")
        self.assertIs(bc["default_context_only"], True)
        self.assertIs(bc["own_target_only"], True)
        self.assertIs(bc["close_own_target"], True)
        self.assertIs(bc["never_close_shared_browser"], True)
        self.assertIs(bc["loopback_cdp_only"], True)
        self.assertEqual(plan["delete_contract"]["second_delete"]["status"], 404)
        self.assertEqual(plan["delete_contract"]["content_after_delete"]["status"], 404)
        for sid in ("W4-06", "W4-07", "W4-08", "W4-09", "W4-10", "W4-12", "W4-13",
                    "W4-14", "W4-15", "W4-16", "W4-17", "W4-19", "W4-20", "W4-21",
                    "W4-25", "W4-26", "W4-27", "W4-28"):
            self.assertTrue(by_id[sid]["assertions"])
            self.assertTrue(by_id[sid]["evidence"].startswith(plan_mod.EVIDENCE_DIR))
        self.assertEqual(plan["fixture"]["expected"], plan_mod.FIXTURE_EXPECTED)
        self.assertEqual(plan["signature_default"]["seeded_default"]["status"], 200)
        self.assertEqual(plan["signature_default"]["absent"]["status"], 404)

    def test_loopback_config_session_file_and_secret_guard(self):
        self.assertEqual(lib.validate_loopback_url("http://localhost:3000/"), "http://localhost:3000")
        self.assertEqual(lib.validate_loopback_url("http://127.0.0.1:3080"), "http://127.0.0.1:3080")
        for bad in ("https://localhost:3000", "http://example.com:3000", "http://127.0.0.1",
                    "http://user:pw@127.0.0.1:3000", "http://127.0.0.1:3000/?x=1",
                    "http://127.0.0.1:3000/mail"):
            with self.assertRaises(lib.Wave4Error, msg=bad):
                lib.validate_loopback_url(bad)
        self.assertEqual(lib.validate_loopback_ws_url("ws://127.0.0.1:9222/"), "ws://127.0.0.1:9222/")
        for bad in ("http://127.0.0.1:9222/", "ws://example.com:9222/", "ws://127.0.0.1",
                    "ws://127.0.0.1:9222/devtools/browser"):
            with self.assertRaises(lib.Wave4Error, msg=bad):
                lib.validate_loopback_ws_url(bad)
        with make_tmpdir() as tmp:
            good = write_session(tmp)
            headers = lib.load_session_headers(good)
            self.assertIn("gb_session=SECRETSESSIONVALUE", headers["cookie_header"])
            self.assertEqual(headers["csrf"], "csrftokenvalue")
            bad_mode = write_session(tmp, mode=0o644)
            with self.assertRaises(lib.Wave4Error):
                lib.load_session_headers(bad_mode)
            bad_domain = write_session(tmp, domain="pragmatismo.example")
            with self.assertRaises(lib.Wave4Error):
                lib.load_session_headers(bad_domain)
            link = Path(tmp) / "link.json"
            link.symlink_to(good)
            with self.assertRaises(lib.Wave4Error):
                lib.load_session_headers(link)
        self.assertTrue(lib.find_secret_leaks({"cookie": "x"}))
        self.assertTrue(lib.find_secret_leaks("password=hunter2"))
        self.assertTrue(lib.find_secret_leaks("Authorization: Bearer abcdef123456"))
        self.assertTrue(lib.find_secret_leaks("http://user:pass@127.0.0.1:3000"))
        self.assertEqual(lib.find_secret_leaks(plan_mod.build_plan()), [])

    def test_live_api_mocked_loopback_pass_and_cleanup(self):
        server = FakeMailServer()
        with make_tmpdir() as tmp:
            session = write_session(tmp)
            out = Path(tmp) / "live.json"
            rc, stdout, stderr = call_main([
                "--live-api", "--base-url", "http://127.0.0.1:3080",
                "--session-file", str(session), "--output", str(out),
            ], server=server)
            self.assertEqual(rc, 0, stderr + stdout[:400])
            self.assertEqual(stderr, "")
            self.assertNotIn("SECRETSESSIONVALUE", stdout)
            self.assertNotIn("csrftokenvalue", stdout)
            self.assertEqual(out.read_text().strip(), stdout.strip())
            report = json.loads(stdout)
            self.assertEqual(report["schema"], "gb.uat.mail-wave4.live-api.v1")
            self.assertEqual(report["status"], "PASS", report["failed_checks"])
            self.assertEqual(report["failed_checks"], [])
            self.assertIs(report["api_only"], True)
            self.assertIs(report["loopback_only"], True)
            self.assertIs(report["live_uat_claimed"], False)
            self.assertIs(report["browser_uat_claimed"], False)
            self.assertIs(report["fixture_account_cleaned"], True)
            self.assertIn("W4-17", " ".join(report["residual_browser_steps"]))
            self.assertEqual(lib.find_secret_leaks(report), [])
            checks = {c["id"]: c for c in report["checks"]}
            self.assertEqual(checks["w4_20_delete_second_404"]["observed"]["status"], 404)
            self.assertEqual(checks["w4_21_content_after_delete_404"]["observed"]["status"], 404)
            self.assertEqual(checks["w4_07_default_200_matches_list"]["observed"]["status"], 200)
            self.assertEqual(checks["w4_26_default_404_only_absent"]["observed"]["status"], 404)
            self.assertTrue(checks["w4_06_real_primary_preserved"]["observed"]["fixture_not_primary"])
            self.assertTrue(checks["w4_27_real_primary_preserved"]["observed"]["primary_ok"])
            self.assertEqual(server.accounts[0]["is_primary"], True)
            self.assertEqual(server.accounts[0]["is_active"], True)
            self.assertFalse(any(a["is_active"] for a in server.accounts if a["id"] == FIXTURE_ID))
            self.assertEqual(server.messages, {})
            self.assertEqual(server.drafts, {})
            self.assertEqual(server.labels, {})
            self.assertEqual(server.rules, {})
            self.assertFalse(any(s["is_active"] for s in server.signatures.values()))
            self.assertEqual(server.folders, [])
            deletes = [r for r in server.requests if r["method"] == "DELETE"
                       and r["path"].endswith("/delete")]
            self.assertGreaterEqual(len(deletes), 2)
            self.assertTrue(all(r["headers"].get("Origin") == "http://127.0.0.1:3080"
                                for r in server.requests if "Origin" in r["headers"]))

    def test_live_api_detects_wave3_regressions_and_still_cleans_up(self):
        server = FakeMailServer(second_delete=200, content_after=500,
                                demote_primary=True, default_404=True)
        with make_tmpdir() as tmp:
            session = write_session(tmp)
            rc, stdout, _ = call_main([
                "--live-api", "--base-url", "http://127.0.0.1:3080",
                "--session-file", str(session),
            ], server=server)
            self.assertEqual(rc, 1)
            report = json.loads(stdout)
            self.assertEqual(report["status"], "FAIL")
            failed = set(report["failed_checks"])
            self.assertIn("w4_06_real_primary_preserved", failed)
            self.assertIn("w4_07_default_200_matches_list", failed)
            self.assertIn("w4_20_delete_second_404", failed)
            self.assertIn("w4_21_content_after_delete_404", failed)
            checks = {c["id"]: c for c in report["checks"]}
            self.assertEqual(checks["w4_20_delete_second_404"]["observed"]["status"], 200)
            self.assertEqual(checks["w4_21_content_after_delete_404"]["observed"]["status"], 500)
            self.assertIs(report["fixture_account_cleaned"], True)
            self.assertEqual(server.messages, {})
            self.assertFalse(any(a["is_active"] for a in server.accounts if a["id"] == FIXTURE_ID))
            self.assertEqual(server.accounts[0]["is_primary"], True)
            self.assertEqual(server.accounts[0]["is_active"], True)

    def test_live_api_rejects_non_loopback_and_bad_session_without_secret(self):
        server = FakeMailServer()
        with make_tmpdir() as tmp:
            session = write_session(tmp)
            rc, stdout, stderr = call_main([
                "--live-api", "--base-url", "https://example.com:3000",
                "--session-file", str(session),
            ], server=server)
            self.assertEqual(rc, 2)
            self.assertEqual(server.requests, [])
            self.assertNotIn("SECRETSESSIONVALUE", stdout + stderr)
            rc, stdout, stderr = call_main([
                "--live-api", "--base-url", "http://127.0.0.1:3080",
                "--session-file", str(write_session(tmp, mode=0o644)),
            ], server=server)
            self.assertEqual(rc, 2)
            self.assertEqual(server.requests, [])
            self.assertNotIn("SECRETSESSIONVALUE", stdout + stderr)

    def test_offline_node_contract_check(self):
        node_test = SCRIPTS / "tests" / "issue_4752_mail_wave4_offline.js"
        result = subprocess.run(["node", str(node_test)], cwd=str(ROOT),
                                text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)


if __name__ == "__main__":
    unittest.main()
