#!/usr/bin/env python3
"""Offline tests for scripts/uat_sample_tenant_fixture.py (#4792 C7).

No server, browser, cargo or real network is used. Live probe/cleanup paths
are exercised through a patched in-process HTTPConnection while socket.socket
is made to fail if anything opens a real socket.

Run: python3 scripts/tests/issue_4792_sample_tenant_fixture_offline.py
"""
import copy
import http.client
import importlib.util
import io
import json
import os
from pathlib import Path
import socket
import tempfile
import unittest
from unittest import mock
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[2]
HELPER_PATH = ROOT / "scripts/uat_sample_tenant_fixture.py"
FIXTURES = ROOT / "scripts/tests/fixtures"
GOLDEN_PATH = FIXTURES / "issue_4792_sample_tenant_fixture_plan.json"
DISPOSABLES_PATH = FIXTURES / "issue_4792_sample_tenant_disposables.json"
VECTORS_PATH = FIXTURES / "issue_3060_office_collab_uat.json"

spec = importlib.util.spec_from_file_location("uat_sample_tenant_fixture", HELPER_PATH)
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)


def tmpdir():
    base = Path.home() / ".cache/vibe/tmp"
    base.mkdir(parents=True, exist_ok=True)
    return tempfile.TemporaryDirectory(prefix="gb-4792-", dir=str(base))


def write_cookie(directory, value="mock-cookie-value-4792", mode=0o600):
    path = Path(directory) / "Cookies.json"
    path.write_text(json.dumps([{"name": "gb-access-token", "value": value, "domain": "localhost"}]))
    path.chmod(mode)
    return path


class FakeTransport:
    def __init__(self, handler):
        self.handler, self.calls = handler, []

    def request(self, actor, method, path, body=None):
        self.calls.append((actor, method, path, copy.deepcopy(body)))
        return self.handler(method, path, body)


class FakeResponse:
    def __init__(self, status, payload):
        self.status, self.payload = status, payload

    def read(self, limit):
        return self.payload[:limit]


class FakeServer:
    def __init__(self, handler):
        self.handler, self.requests, self.closed = handler, [], 0

    def connection_class(self):
        server = self

        class FakeConnection:
            def __init__(self, host, port, timeout):
                self.host, self.port, self.timeout = host, port, timeout
                self.status, self.payload = 500, b"{}"

            def request(self, method, path, body=None, headers=None):
                server.requests.append({"method": method, "path": path,
                                        "body": json.loads(body) if body else None,
                                        "headers": dict(headers or {})})
                status, data = server.handler(method, path, body, headers)
                payload = data if isinstance(data, bytes) else json.dumps(data).encode("utf-8")
                self.status, self.payload = status, payload

            def getresponse(self):
                return FakeResponse(self.status, self.payload)

            def close(self):
                server.closed += 1

        return FakeConnection


def probe_handler(method, path, body, headers):
    files = {
        "/api/files/list?path=/docs": [{"name": "Sample Project Brief.md"}, {"name": "GB-COLLAB-DOCS-001.md"}],
        "/api/files/list?path=/sheets": [{"name": "Sample Tracker.xlsx"}, {"name": "GB-COLLAB-SHEET-001.xlsx"}],
        "/api/files/list?path=/slides": [{"name": "Sample Recap.pptx"}, {"name": "GB-COLLAB-SLIDES-001.pptx"}],
        "/api/files/list?path=/drive": [{"name": "GB-COLLAB-DRIVE-001.txt"}, {"name": "GB-COLLAB-DRIVE-EDIT-001.txt"}],
        "/api/files/list?path=/papers": [{"name": "Sample Meeting Note.md"}],
    }
    mapping = {
        "/api/notes": {"notes": [{"body": "GB-COLLAB-NOTES-001"}]},
        "/api/goals/objectives": {"objectives": [{"title": "GB-COLLAB-GOALS-001"}]},
        "/api/calendar/events": {"events": [{"title": "GB-COLLAB-CALENDAR-001"}]},
        "/api/tasks": {"tasks": [{"title": "GB-COLLAB-TASKS-001"}]},
        "/api/meet/rooms": {"rooms": [{"room_code": "GB-COLLAB-MEET-001-70000000"}]},
        "/api/meet/minutes/bot/" + fixture.SAMPLE_BOT_ID: {"minutes": [{"title": "GB-COLLAB-MINUTES-001"}]},
    }
    if path in files:
        return 200, {"files": files[path]}
    if path in mapping:
        return 200, mapping[path]
    return 500, {"error": "unexpected probe path"}


def cleanup_handler(state, delete_status=200, leak=False):
    def handler(method, path, body, headers):
        if method == "DELETE" and path.startswith("/api/notes/"):
            note_id = path.rsplit("/", 1)[1]
            if note_id in state["notes"]:
                if delete_status != 404:
                    state["notes"].remove(note_id)
                return delete_status, {"ok": delete_status in (200, 204)}
            return 404, {"error": "not found"}
        if method == "POST" and path == "/api/files/delete":
            drive_path = json.loads(body)["path"]
            if drive_path in state["drive"]:
                if delete_status != 404:
                    state["drive"].remove(drive_path)
                return delete_status, {"ok": delete_status in (200, 204)}
            return 404, {"error": "not found"}
        if method == "GET" and path == "/api/notes":
            notes = [{"body": "leaked note-4792-disposable"}] if leak else []
            return 200, {"notes": notes}
        if method == "GET" and path.startswith("/api/files/metadata"):
            target = unquote(path.split("path=", 1)[1])
            if leak or target in state["drive"]:
                return 200, {"path": target}
            return 404, {"error": "not found"}
        if method == "GET" and path.startswith("/api/files/list"):
            parent = unquote(path.split("path=", 1)[1])
            items = [{"name": Path(p).name, "path": p} for p in state["drive"]
                     if p.startswith(parent.rstrip("/") + "/")]
            if leak:
                items.append({"name": "GB-COLLAB-P2P-001-4792.draw",
                              "path": "/drive/GB-COLLAB-P2P-001-4792.draw"})
            return 200, {"files": items}
        return 500, {"error": "unexpected cleanup path"}

    return handler


class SampleTenantFixtureTests(unittest.TestCase):
    def setUp(self):
        self.manifest = fixture.build_manifest()

    def run_cli(self, args, server=None, env=None):
        from contextlib import ExitStack
        with ExitStack() as stack:
            stack.enter_context(mock.patch.object(socket, "socket", side_effect=AssertionError("no real socket")))
            out = stack.enter_context(mock.patch("sys.stdout", new_callable=io.StringIO))
            err = stack.enter_context(mock.patch("sys.stderr", new_callable=io.StringIO))
            if server is not None:
                stack.enter_context(mock.patch.object(
                    http.client, "HTTPConnection", server.connection_class()))
            if env is not None:
                stack.enter_context(mock.patch.dict(os.environ, env))
            rc = fixture.main(args)
        return rc, out.getvalue(), err.getvalue()

    def test_cli_plan_and_dry_run_match_golden_without_network(self):
        rc, out, err = self.run_cli(["--plan"])
        self.assertEqual((rc, err), (0, ""))
        self.assertEqual(out, GOLDEN_PATH.read_text(encoding="utf-8"))
        rc, dry, _ = self.run_cli(["--dry-run"])
        self.assertEqual(rc, 0)
        self.assertEqual(dry, out)
        report = json.loads(out)
        self.assertEqual(report, self.manifest)
        self.assertEqual(report["schema"], "gb-sample-tenant-fixture/v1")
        self.assertEqual((report["issue"], report["case"]), (4792, "C7"))
        self.assertFalse(report["live_uat_claimed"])
        self.assertEqual(report["mode"], "dry-run")
        self.assertFalse(report["network_used"])
        self.assertEqual(report["fixture_catalog_hash"], fixture.canonical_hash(
            {"collab": report["fixtures"], "office": report["office_fixtures"]}))
        self.assertEqual(fixture.find_secret_leaks(report), [])

    def test_collab_and_office_fixture_ids_match_rust_vectors(self):
        collab = {item["id"]: item for item in self.manifest["fixtures"]}
        self.assertEqual(tuple(collab), fixture.COLLAB_IDS)
        self.assertEqual(len(collab), 12)
        for fixture_id, item in collab.items():
            self.assertTrue(fixture_id.startswith("GB-COLLAB-"))
            self.assertIn(item["kind"], ("seeded", "client_created"))
            self.assertEqual(item["branch_id"], fixture.SAMPLE_BRANCH_ID)
            self.assertEqual(item["owner_id"], fixture.SAMPLE_USER_ID)
        p2p = collab["GB-COLLAB-P2P-001"]
        self.assertEqual((p2p["kind"], p2p["rows"]), ("client_created", []))
        self.assertEqual(p2p["cleanup"], "operator_created_canvas_delete_after_run")
        self.assertEqual(len(collab["GB-COLLAB-CALENDAR-001"]["rows"]), 4)
        self.assertEqual(len(collab["GB-COLLAB-MINUTES-001"]["rows"]), 2)
        office_keys = [item["key"] for item in self.manifest["office_fixtures"]]
        self.assertEqual(office_keys, [spec[0] for spec in fixture.OFFICE_SPECS])
        office = {item["key"]: item for item in self.manifest["office_fixtures"]}
        self.assertEqual(office["docs-brief"]["path"], "/docs/Sample Project Brief.md")
        self.assertEqual(office["sheet-tracker"]["name"], "Sample Tracker.xlsx")
        self.assertEqual(office["drive-share"]["note"], "share:read")
        for key, item in office.items():
            self.assertEqual(item["id"], f"office:{key}")
            self.assertEqual(item["row_id"], fixture.row_id(item["branch_id"], item["module"], key))
        vectors = json.loads(VECTORS_PATH.read_text(encoding="utf-8"))["fixture_provider"]["deterministic_vectors"]
        pairs = {
            "office:GB-COLLAB-DOCS-001": ("office", "GB-COLLAB-DOCS-001"),
            "office:GB-COLLAB-SHEET-001": ("office", "GB-COLLAB-SHEET-001"),
            "office:GB-COLLAB-SLIDES-001": ("office", "GB-COLLAB-SLIDES-001"),
            "office:GB-COLLAB-DRIVE-001": ("office", "GB-COLLAB-DRIVE-001"),
            "office:GB-COLLAB-DRIVE-EDIT-001": ("office", "GB-COLLAB-DRIVE-EDIT-001"),
            "office:collab-share-GB-COLLAB-DOCS-001": ("office", "collab-share-GB-COLLAB-DOCS-001"),
            "calendar:collab-event": ("calendar", "collab-event"),
            "calendar:collab-attendee": ("calendar", "collab-attendee"),
            "calendar:collab-reminder": ("calendar", "collab-reminder"),
            "calendar:collab-share": ("calendar", "collab-share"),
            "tasks:collab-task": ("tasks", "collab-task"),
            "notes:collab-note": ("notes", "collab-note"),
            "goals:collab-objective": ("goals", "collab-objective"),
            "meet:collab-room": ("meet", "collab-room"),
            "meet:collab-minutes": ("meet", "collab-minutes"),
            "meet:collab-action": ("meet", "collab-action"),
        }
        for vector_key, (module, key) in pairs.items():
            self.assertEqual(vectors[vector_key], fixture.row_id(fixture.SAMPLE_BRANCH_ID, module, key))
        other = json.loads(VECTORS_PATH.read_text(encoding="utf-8"))["fixture_provider"]["other_branch_vectors"]
        self.assertEqual(other["office:GB-COLLAB-DOCS-001"],
                         fixture.row_id(fixture.OTHER_BRANCH_ID, "office", "GB-COLLAB-DOCS-001"))

    def test_owner_branch_isolation_and_idempotent_rerun_detection(self):
        isolation = self.manifest["isolation"]
        self.assertTrue(all(check["passed"] for check in isolation["checks"]))
        self.assertEqual(isolation["cross_branch_collisions"], 0)
        self.assertEqual(isolation["collaborator_email"], "collab-70000000000000000000000000000003@example.com")
        self.assertNotEqual(isolation["collaborator_email"], isolation["other_collaborator_email"])
        rows = fixture.expected_rows(self.manifest)
        self.assertEqual(len(rows), self.manifest["seed_plan"]["expected_rows"])
        self.assertEqual(len(rows), 26)
        self.assertEqual(len({row["row_id"] for row in rows}), len(rows))
        ok = fixture.analyze_seed_state(self.manifest, rows, [{"inserted": 26}, {"inserted": 0}])
        self.assertTrue(ok["passed"])
        self.assertEqual(ok["rerun_inserted"], 0)
        rerun = fixture.analyze_seed_state(self.manifest, rows, [{"inserted": 26}, {"inserted": 1}])
        self.assertFalse(rerun["passed"])
        self.assertEqual(rerun["rerun_inserted"], 1)
        duplicate = copy.deepcopy(rows)
        duplicate.append(copy.deepcopy(rows[0]))
        self.assertFalse(fixture.analyze_seed_state(self.manifest, duplicate)["passed"])
        self.assertEqual(fixture.analyze_seed_state(self.manifest, duplicate)["duplicates"], [rows[0]["row_id"]])
        self.assertFalse(fixture.analyze_seed_state(self.manifest, rows[1:])["passed"])
        foreign_branch = copy.deepcopy(rows)
        foreign_branch[0]["branch_id"] = fixture.OTHER_BRANCH_ID
        result = fixture.analyze_seed_state(self.manifest, foreign_branch)
        self.assertFalse(result["passed"])
        self.assertEqual(result["foreign_branch"], [rows[0]["row_id"]])
        foreign_owner = copy.deepcopy(rows)
        foreign_owner[0]["owner_id"] = "70000000-0000-0000-0000-000000000099"
        result = fixture.analyze_seed_state(self.manifest, foreign_owner)
        self.assertFalse(result["passed"])
        self.assertEqual(result["foreign_owner"], [rows[0]["row_id"]])
        unexpected = copy.deepcopy(rows) + [dict(rows[0], row_id="00000000-0000-0000-0000-000000000000")]
        self.assertFalse(fixture.analyze_seed_state(self.manifest, unexpected)["passed"])

    def test_mock_api_probe_execution_and_rerun_comparison(self):
        transport = FakeTransport(lambda method, path, body: probe_handler(method, path, None, None))
        observed = fixture.execute_probes(self.manifest, transport)
        self.assertTrue(observed["passed"], observed)
        self.assertEqual(len(observed["requests"]), len(fixture.PROBES))
        self.assertEqual(observed["missing"], [])
        self.assertEqual(observed["duplicates"], [])
        same = fixture.compare_probe_runs(self.manifest, observed, copy.deepcopy(observed))
        self.assertTrue(same["passed"])
        self.assertEqual((same["added"], same["removed"], same["duplicates"]), ([], [], []))
        dup_transport = FakeTransport(lambda method, path, body: (
            200, {"notes": [{"body": "GB-COLLAB-NOTES-001"}, {"body": "GB-COLLAB-NOTES-001"}]})
            if path == "/api/notes" else probe_handler(method, path, None, None))
        duplicate = fixture.execute_probes(self.manifest, dup_transport)
        self.assertFalse(duplicate["passed"])
        self.assertEqual(duplicate["duplicates"], ["collab-notes:GB-COLLAB-NOTES-001"])
        changed = fixture.compare_probe_runs(self.manifest, observed, duplicate)
        self.assertFalse(changed["passed"])
        self.assertIn("collab-notes:GB-COLLAB-NOTES-001", changed["added"])
        self.assertEqual(changed["duplicates"], ["collab-notes:GB-COLLAB-NOTES-001"])
        missing_transport = FakeTransport(lambda method, path, body: (
            200, {"files": [{"name": "Sample Project Brief.md"}]})
            if path == "/api/files/list?path=/docs" else probe_handler(method, path, None, None))
        missing = fixture.execute_probes(self.manifest, missing_transport)
        self.assertFalse(missing["passed"])
        removed = fixture.compare_probe_runs(self.manifest, observed, missing)
        self.assertFalse(removed["passed"])
        self.assertIn("office-docs-files:GB-COLLAB-DOCS-001.md", removed["removed"])

    def test_live_probe_cli_uses_loopback_cookie_and_hides_secret(self):
        with tmpdir() as directory:
            cookie = write_cookie(directory)
            server = FakeServer(probe_handler)
            rc, out, err = self.run_cli(
                ["--probe", "--api-base", "http://localhost:3080", "--cookie-file", str(cookie)], server=server)
            self.assertEqual((rc, err), (0, ""))
            self.assertNotIn("mock-cookie-value-4792", out)
            self.assertEqual(server.requests[0]["headers"]["Cookie"], "gb-access-token=mock-cookie-value-4792")
            report = json.loads(out)
            self.assertEqual((report["mode"], report["network_used"]), ("probe", True))
            self.assertTrue(report["observed"]["passed"])
            self.assertTrue(report["live_uat_claimed"])
            self.assertEqual(fixture.find_secret_leaks(report), [])
            baseline = Path(directory) / "baseline.json"
            baseline.write_text(out, encoding="utf-8")
            server2 = FakeServer(probe_handler)
            rc, out2, err2 = self.run_cli(
                ["--probe", "--api-base", "http://localhost:3080", "--cookie-file", str(cookie),
                 "--baseline", str(baseline)], server=server2)
            self.assertEqual((rc, err2), (0, ""))
            report2 = json.loads(out2)
            self.assertTrue(report2["rerun"]["passed"])
            self.assertTrue(report2["live_uat_claimed"])
            duplicate_server = FakeServer(lambda method, path, body, headers: (
                200, {"notes": [{"body": "GB-COLLAB-NOTES-001"}, {"body": "GB-COLLAB-NOTES-001"}]})
                if path == "/api/notes" else probe_handler(method, path, body, headers))
            rc, out3, _ = self.run_cli(
                ["--probe", "--api-base", "http://localhost:3080", "--cookie-file", str(cookie),
                 "--baseline", str(baseline)], server=duplicate_server)
            self.assertEqual(rc, 0)
            report3 = json.loads(out3)
            self.assertFalse(report3["rerun"]["passed"])
            self.assertFalse(report3["live_uat_claimed"])
            self.assertIn("duplicates", report3["rerun"])

    def test_live_probe_guards_loopback_cookie_and_environment(self):
        with tmpdir() as directory:
            cookie = write_cookie(directory)
            warnings = write_cookie(directory, mode=0o644)
            cases = [
                (["--probe", "--api-base", "https://localhost:3080", "--cookie-file", str(cookie)], None, "plain http"),
                (["--probe", "--api-base", "http://example.com:3080", "--cookie-file", str(cookie)], None, "localhost"),
                (["--probe", "--api-base", "http://user:pass@localhost:3080", "--cookie-file", str(cookie)], None, "credentials"),
                (["--probe", "--api-base", "http://localhost:3080", "--cookie-file", str(warnings)], None, "owner-only"),
                (["--probe", "--api-base", "http://localhost:3080", "--cookie-file", str(cookie)],
                 {"BOTSERVER_ENV": "production"}, "restricted"),
                (["--probe"], None, "requires --api-base"),
            ]
            for args, env, fragment in cases:
                rc, out, err = self.run_cli(args, env=env)
                self.assertEqual(rc, 2, (args, err))
                self.assertEqual(out, "")
                self.assertIn(fragment, err)

    def test_live_cleanup_cli_verifies_404_and_list_clean(self):
        with tmpdir() as directory:
            cookie = write_cookie(directory)
            state = {"notes": {"note-4792-disposable"}, "drive": {"/drive/GB-COLLAB-P2P-001-4792.draw"}}
            server = FakeServer(cleanup_handler(state))
            rc, out, err = self.run_cli(
                ["--cleanup", "--disposables", str(DISPOSABLES_PATH), "--api-base", "http://localhost:3080",
                 "--cookie-file", str(cookie)], server=server)
            self.assertEqual((rc, err), (0, ""))
            self.assertNotIn("mock-cookie-value-4792", out)
            report = json.loads(out)
            result = report["cleanup_result"]
            self.assertEqual((report["mode"], report["network_used"]), ("cleanup", True))
            self.assertTrue(result["verified"])
            self.assertEqual(result["leaked"], [])
            self.assertEqual([d["status"] for d in result["deletes"]], [200, 200])
            checks = {check["id"]: check for check in result["checks"] if check["id"] != "drive-metadata-404"}
            self.assertTrue(result["verified"] and checks["notes-list-clean"]["clean"])
            self.assertTrue(checks["drive-list-clean"]["clean"])
            metadata = [c for c in result["checks"] if c["id"] == "drive-metadata-404"]
            self.assertEqual([c["status"] for c in metadata], [404])
            self.assertTrue(report["live_uat_claimed"])
            self.assertEqual(fixture.find_secret_leaks(report), [])
            self.assertEqual(state, {"notes": set(), "drive": set()})
            rerun_server = FakeServer(cleanup_handler(state))
            rc, out2, _ = self.run_cli(
                ["--cleanup", "--disposables", str(DISPOSABLES_PATH), "--api-base", "http://localhost:3080",
                 "--cookie-file", str(cookie)], server=rerun_server)
            self.assertEqual(rc, 0)
            rerun = json.loads(out2)["cleanup_result"]
            self.assertEqual([d["status"] for d in rerun["deletes"]], [404, 404])
            self.assertTrue(rerun["verified"])

    def test_live_cleanup_reports_leaked_fixtures_as_failure(self):
        with tmpdir() as directory:
            cookie = write_cookie(directory)
            state = {"notes": {"note-4792-disposable"}, "drive": {"/drive/GB-COLLAB-P2P-001-4792.draw"}}
            server = FakeServer(cleanup_handler(state, delete_status=404, leak=True))
            rc, out, _ = self.run_cli(
                ["--cleanup", "--disposables", str(DISPOSABLES_PATH), "--api-base", "http://localhost:3080",
                 "--cookie-file", str(cookie)], server=server)
            self.assertEqual(rc, 1)
            report = json.loads(out)
            result = report["cleanup_result"]
            self.assertFalse(result["verified"])
            self.assertFalse(report["live_uat_claimed"])
            reasons = {item.get("reason") or item["kind"] for item in result["leaked"]}
            self.assertIn("note", reasons)
            self.assertIn("metadata still present", reasons)
            self.assertIn("listed after cleanup", reasons)

    def test_config_disposables_and_secret_guards(self):
        self.assertTrue(fixture.find_secret_leaks({"token": "x"}))
        self.assertTrue(fixture.find_secret_leaks({"note": "Authorization: Bearer abcdefgh1234"}))
        self.assertEqual(fixture.find_secret_leaks({"ok": "sample"}), [])
        with self.assertRaises(fixture.FixtureError):
            fixture.validate_config({"unknown": 1})
        with self.assertRaises(fixture.FixtureError):
            fixture.validate_config({"max_requests": 0})
        with self.assertRaises(fixture.FixtureError):
            fixture.validate_config({"timeout_s": 99})
        with self.assertRaises(fixture.FixtureError):
            fixture.validate_config({"api_base": "https://example.com:3080"})
        self.assertEqual(fixture.validate_loopback_url("http://127.0.0.1:3080/"), "http://127.0.0.1:3080")
        self.assertEqual(fixture.validate_loopback_url("http://[::1]:3080"), "http://[::1]:3080")
        valid = fixture.load_disposables(DISPOSABLES_PATH)
        self.assertEqual(valid["schema"], "gb-sample-disposables/v1")
        self.assertEqual(len(valid["resources"]), 2)
        for bad in (
            {"resources": [{"kind": "note", "id": "../bad"}]},
            {"resources": [{"kind": "drive", "path": "relative.txt"}]},
            {"resources": [{"kind": "drive", "path": "/drive/a.txt", "parent": "/other"}]},
            {"resources": [{"kind": "note", "id": "a"}, {"kind": "note", "id": "a"}]},
            {"resources": [{"kind": "note", "id": "a", "password": "x"}]},
            {"resources": [{"kind": "note", "id": "a", "fixture_id": "Bearer abcdefgh1234"}]},
        ):
            with self.assertRaises(fixture.FixtureError):
                fixture.validate_disposables(bad)
        with tmpdir() as directory:
            cfg = Path(directory) / "config.json"
            cfg.write_text(json.dumps({"max_requests": 80, "timeout_s": 5}), encoding="utf-8")
            loaded = fixture.load_config(cfg)
            self.assertEqual((loaded["max_requests"], loaded["timeout_s"]), (80, 5))
            cfg.write_text(json.dumps({"api_base": "http://localhost:3080", "token": "x"}), encoding="utf-8")
            with self.assertRaises(fixture.FixtureError):
                fixture.load_config(cfg)
            self.assertEqual(fixture.load_config(None), fixture.default_config())


if __name__ == "__main__":
    unittest.main()
