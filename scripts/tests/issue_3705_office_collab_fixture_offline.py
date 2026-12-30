#!/usr/bin/env python3
"""Offline tests for scripts/uat_office_collab_fixture.py (#3705/#3716).

No server, browser, production API or cargo is touched. The provisioning path
is exercised with an in-process mock transport while socket and HTTPConnection
are patched to fail if anything tries a real network call.

Run: python3 scripts/tests/issue_3705_office_collab_fixture_offline.py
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

ROOT = Path(__file__).resolve().parents[2]
HELPER_PATH = ROOT / "scripts/uat_office_collab_fixture.py"
FIXTURES = ROOT / "scripts/tests/fixtures"
CONFIG_PATH = FIXTURES / "issue_3705_office_collab_config.json"
GOLDEN_PATH = FIXTURES / "issue_3705_office_collab_fixture.json"

spec = importlib.util.spec_from_file_location("uat_office_collab_fixture", HELPER_PATH)
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)


def haystack():
    path = Path.home() / ".cache/vibe/tmp"
    path.mkdir(parents=True, exist_ok=True)
    return tempfile.TemporaryDirectory(prefix="gb-3705-", dir=str(path))


class FakeTransport:
    def __init__(self, observer_status=403, observer_body=None, create_body=None):
        self.calls = []
        self.requests = 0
        self.observer_status = observer_status
        self.observer_body = observer_body if observer_body is not None else {"error": "Access denied"}
        self.create_body = create_body if create_body is not None else {"id": fixture.WORKBOOK_ID}

    def request(self, actor, method, path, body=None):
        self.requests += 1
        self.calls.append((actor, method, path, copy.deepcopy(body)))
        if path == "/api/sheet/new":
            return 200, self.create_body
        if path.startswith("/api/sheet/load"):
            return 200, {"id": fixture.WORKBOOK_ID, "name": "Five editors"}
        if path == "/api/sheet/cell" and actor == "observer":
            return self.observer_status, self.observer_body
        if path == "/api/sheet/share":
            return 200, {"success": True, "id": fixture.WORKBOOK_ID}
        if path == "/api/sheet/save":
            return 200, {"id": fixture.WORKBOOK_ID, "success": True}
        return 200, {"ok": True}


class FakeResponse:
    status = 200

    def read(self, limit):
        return b'{"ok":true}'


class FakeConnection:
    instances = []

    def __init__(self, host, port, timeout):
        self.host, self.port, self.timeout = host, port, timeout
        self.closed = False
        self.requests = []
        FakeConnection.instances.append(self)

    def request(self, method, path, body=None, headers=None):
        self.requests.append((method, path, headers))

    def getresponse(self):
        return FakeResponse()

    def close(self):
        self.closed = True


class FixtureHelperTests(unittest.TestCase):
    def setUp(self):
        self.config = fixture.load_config(CONFIG_PATH)
        self.manifest = fixture.build_manifest(self.config)

    def test_cli_plan_matches_golden_without_network(self):
        def forbidden(*args, **kwargs):
            raise AssertionError("offline plan must not open a socket or HTTP connection")

        with mock.patch.object(socket, "socket", forbidden), \
             mock.patch.object(http.client, "HTTPConnection", forbidden), \
             mock.patch("sys.stdout", new_callable=io.StringIO) as out:
            self.assertEqual(fixture.main(["--plan", "--config", str(CONFIG_PATH)]), 0)
        self.assertEqual(out.getvalue(), GOLDEN_PATH.read_text(encoding="utf-8"))
        with mock.patch("sys.stdout", new_callable=io.StringIO) as out:
            self.assertEqual(fixture.main(["--dry-run", "--config", str(CONFIG_PATH)]), 0)
        self.assertEqual(out.getvalue(), GOLDEN_PATH.read_text(encoding="utf-8"))
        self.assertEqual(json.loads(out.getvalue()), self.manifest)
        self.assertEqual(self.manifest["schema"], "gb-office-collab-fixture/v1")
        self.assertEqual(self.manifest["issue"], 3705)
        self.assertEqual(self.manifest["issues"], [3705, 3716])
        self.assertFalse(self.manifest["live_uat_claimed"])
        self.assertEqual(self.manifest["mode"], "dry-run")
        self.assertFalse(self.manifest["network_used"])
        self.assertEqual(fixture.find_secret_leaks(self.manifest), [])

    def test_identity_count_scopes_and_observer_read_only(self):
        people = self.manifest["identities"]
        self.assertEqual(len(people), 6, "five editors plus the sixth observer")
        editors = [p for p in people if p["can_edit"]]
        observers = [p for p in people if p["read_only"]]
        self.assertEqual(len(editors), 5)
        self.assertEqual(len(observers), 1)
        self.assertEqual(
            self.manifest["identity_summary"],
            {"total": 6, "editors": 5, "observers": 1, "read_only_profiles": ["observer-3705"]},
        )
        self.assertEqual(len({p["key"] for p in people}), 6)
        self.assertEqual(len({p["profile"] for p in people}), 6)
        self.assertEqual(len({p["email"] for p in people}), 6)
        self.assertEqual(len({p["fixture_user_id"] for p in people}), 6)
        for person in people:
            self.assertTrue(person["email"].endswith("@example.test"), "reserved synthetic domain")
            self.assertFalse(person["read_only"] and person["can_edit"])
        observer = next(p for p in people if p["key"] == "observer")
        self.assertEqual(observer["profile"], "observer-3705")
        self.assertEqual(observer["name"], "Olga")
        self.assertEqual(observer["role"], "observer")
        self.assertEqual(observer["scopes"], ["sheet:read"])
        self.assertEqual(observer["workbook_acl"], "view")
        self.assertTrue(observer["read_only"])
        self.assertFalse(observer["can_edit"])
        for scope in ("sheet:write", "sheet:comment", "sheet:share", "collab:connect", "collab:presence"):
            self.assertNotIn(scope, observer["scopes"])
        for person in editors:
            self.assertFalse(person["read_only"])
            self.assertTrue(person["can_edit"])
            self.assertIn("sheet:read", person["scopes"])
            self.assertIn("sheet:write", person["scopes"])
            self.assertIn(person["workbook_acl"], ("owner", "edit"))
        alice = next(p for p in people if p["key"] == "alice")
        self.assertEqual(alice["role"], "owner")
        self.assertIn("sheet:share", alice["scopes"])
        for key in ("bob", "carol", "dave", "erin"):
            person = next(p for p in people if p["key"] == key)
            self.assertEqual(person["role"], "editor")
            self.assertEqual(person["workbook_acl"], "edit")
        acl = self.manifest["workbook"]["acl"]
        self.assertEqual(acl["alice-3705"], "owner")
        self.assertEqual(acl["observer-3705"], "view")
        for key in ("bob-3705", "carol-3705", "dave-3705", "erin-3705"):
            self.assertEqual(acl[key], "edit")
        self.assertEqual(len(acl), 6)

    def test_shared_saved_workbook_fixture_schema(self):
        book = self.manifest["workbook"]
        self.assertEqual(book["schema"], "gb-sheet-workbook-fixture/v1")
        self.assertEqual(book["id"], "wb-3705-five-editors")
        self.assertEqual(book["name"], "Five editors")
        self.assertEqual(book["owner"], "alice-3705")
        self.assertTrue(book["saved"]["saved"])
        self.assertEqual(book["saved"]["drive_id"], fixture.uuid_for("drive", fixture.WORKBOOK_ID))
        self.assertEqual([ws["name"] for ws in book["worksheets"]], ["Inputs", "Summary"])
        cells = {ws["name"]: ws["data"] for ws in book["worksheets"]}
        self.assertEqual(cells["Inputs"]["0,0"]["value"], "1")
        self.assertEqual(cells["Inputs"]["0,0"]["style"], {"bold": True})
        self.assertEqual(cells["Inputs"]["2,0"]["value"], "seed-a")
        self.assertEqual(cells["Summary"]["0,1"]["formula"], "=A1*2")
        self.assertEqual(cells["Summary"]["0,1"]["style"], {"italic": True})
        self.assertEqual(len(cells["Inputs"]), 5)
        self.assertEqual(len(cells["Summary"]), 2)
        comments = book["comments"]
        self.assertGreaterEqual(len(comments), 1)
        self.assertEqual(len({c["id"] for c in comments}), len(comments))
        for comment in comments:
            ws = book["worksheets"][comment["worksheet"]]
            self.assertEqual(ws["name"], comment["worksheet_name"])
            self.assertIn(f"{comment['row']},{comment['col']}", ws["data"])
            self.assertTrue(comment["text"])
            self.assertFalse(comment["resolved"])
        self.assertEqual(comments[0]["cell"], "A1")
        self.assertEqual(comments[0]["text"], "seed comment")
        self.assertEqual(book["import_identity"], {"bucket": "fixture", "path": "five-editors.xlsx", "bytes": 2048})
        self.assertEqual(self.manifest["workbook_hash"], fixture.canonical_hash(book))
        again = fixture.build_manifest(self.config)
        self.assertEqual(again["workbook"], book)
        self.assertEqual(again["workbook_hash"], self.manifest["workbook_hash"])

    def test_conflict_offline_latency_scenario_plan(self):
        plan = self.manifest["scenario_plan"]
        latency = plan["latency"]
        self.assertEqual(latency["profile"], "local")
        self.assertTrue(latency["bounded"])
        for key in ("write_ack_ms", "broadcast_ms", "save_ms", "reconnect_ms"):
            self.assertIsInstance(latency[key], int)
            self.assertGreaterEqual(latency[key], 0)
            self.assertLessEqual(latency[key], latency["max_latency_ms"])
        self.assertEqual(latency["max_latency_ms"], 5000)
        scenarios = plan["scenarios"]
        ids = [s["id"] for s in scenarios]
        self.assertEqual(len(ids), len(set(ids)))
        kinds = {s["kind"] for s in scenarios}
        for required in ("conflict", "offline", "resync", "latency", "read_only", "presence"):
            self.assertIn(required, kinds)
        keys = {p["key"] for p in self.manifest["identities"]}
        for scenario in scenarios:
            self.assertTrue(set(scenario["actors"]).issubset(keys), scenario["id"])
            self.assertTrue(scenario["expected"])
        conflicts = [s for s in scenarios if s["kind"] == "conflict"]
        self.assertEqual(len(conflicts), 2)
        self.assertTrue(all(s["expected"]["stale"] for s in conflicts))
        choices = [step.get("choice") for s in conflicts for step in s["steps"]]
        self.assertIn("take_theirs", choices)
        self.assertIn("keep_mine", choices)
        offline = next(s for s in scenarios if s["kind"] == "offline")
        self.assertEqual(offline["expected"]["offline_replay_frames"], 1)
        self.assertEqual(offline["expected"]["queue_after"], 0)
        resync = next(s for s in scenarios if s["kind"] == "resync")
        self.assertTrue(resync["expected"]["reconcile_before_flush"])
        ops_step = next(step for step in resync["steps"] if step["action"] == "reconcile_ops")
        self.assertEqual(ops_step["path"], "/api/sheet/wb-3705-five-editors/ops?since={cursor}")
        observer = next(s for s in scenarios if s["kind"] == "read_only")
        self.assertFalse(observer["expected"]["write_allowed"])
        self.assertEqual(observer["expected"]["http_status"], 403)
        self.assertTrue(observer["expected"]["read_only"])
        save_latency = next(s for s in scenarios if s["kind"] == "latency")
        self.assertTrue(save_latency["expected"]["save_waits_for_pending"])
        self.assertEqual(save_latency["expected"]["converged_clients"], 6)
        for profile in ("zero", "local", "slow"):
            variant = fixture.build_manifest({**self.config, "latency_profile": profile})
            values = variant["scenario_plan"]["latency"]
            self.assertEqual(values["profile"], profile)
            self.assertLessEqual(max(values[k] for k in ("write_ack_ms", "broadcast_ms", "save_ms", "reconnect_ms")), 5000)

    def test_bounded_config_and_no_secrets(self):
        loaded = fixture.load_config(CONFIG_PATH)
        self.assertEqual(loaded, {"api_base": None, "latency_profile": "local", "max_requests": 24, "timeout_s": 10})
        self.assertEqual(fixture.validate_loopback_url("http://localhost:3080/"), "http://localhost:3080")
        self.assertEqual(fixture.validate_loopback_url("http://127.0.0.1:3080"), "http://127.0.0.1:3080")
        for bad in (
            "http://example.com:3080", "https://localhost:3080", "http://localhost:3080/api",
            "http://user:pass@localhost:3080", "http://localhost:3080?x=1", "http://localhost",
            "ftp://127.0.0.1:21",
        ):
            with self.assertRaises(fixture.FixtureError, msg=bad):
                fixture.validate_loopback_url(bad)
        for bad_config in (
            {"latency_profile": "fast"}, {"max_requests": 0}, {"max_requests": 65},
            {"max_requests": True}, {"timeout_s": 0}, {"timeout_s": 16},
            {"unknown": 1}, {"password": "not-in-repo"}, {"api_base": "http://example.com:3080"},
            {"api_base": "http://localhost:3080/extra"},
        ):
            with self.assertRaises(fixture.FixtureError, msg=repr(bad_config)):
                fixture.validate_config(bad_config)
        with self.assertRaises(fixture.FixtureError):
            fixture.load_config(ROOT / "does-not-exist.json")
        for secret_object in (
            {"password": "x"}, {"token": "x"}, {"Authorization": "Bearer abcdefghijkl"},
            {"note": "Bearer abcdefghijklmnop"}, {"note": "sk-abcdefghijklmnop"},
            {"url": "http://user:pass@localhost:3080"},
        ):
            with self.assertRaises(fixture.FixtureError):
                fixture.assert_no_secrets(secret_object, "test")
        with haystack() as temp:
            temp_path = Path(temp)
            oversized = temp_path / "oversized.json"
            oversized.write_text(json.dumps({"latency_profile": "local", "pad": "x" * 33000}), encoding="utf-8")
            with self.assertRaises(fixture.FixtureError):
                fixture.load_config(oversized)
            secret_cfg = temp_path / "secret.json"
            secret_cfg.write_text('{"api_token":"x"}', encoding="utf-8")
            with self.assertRaises(fixture.FixtureError):
                fixture.load_config(secret_cfg)
            invalid = temp_path / "invalid.json"
            invalid.write_text("not json", encoding="utf-8")
            with self.assertRaises(fixture.FixtureError):
                fixture.load_config(invalid)

    def test_mock_api_provisioning_observes_observer_read_only(self):
        def forbidden(*args, **kwargs):
            raise AssertionError("mock provisioning must not use the network")

        fake = FakeTransport()
        with mock.patch.object(socket, "socket", forbidden), \
             mock.patch.object(http.client, "HTTPConnection", forbidden):
            result = fixture.apply_provisioning(self.manifest, fake)
        steps = self.manifest["provisioning"]["plan"]
        self.assertEqual(len(steps), 16)
        self.assertEqual(fake.requests, len(steps))
        self.assertLessEqual(len(steps), self.config["max_requests"])
        self.assertEqual(result["mode"], "provision")
        self.assertTrue(result["network_used"])
        self.assertEqual(
            result["provisioning_result"],
            {
                "applied": True, "mode": "provision", "requests": 16,
                "sheet_id": "wb-3705-five-editors",
                "observer_write_status": 403, "observer_write_denied": True,
            },
        )
        self.assertNotIn("observer-write", json.dumps(result["provisioning_result"]))
        self.assertEqual(fixture.find_secret_leaks(result), [])
        self.assertNotIn("cookie", json.dumps(result).lower())
        self.assertNotIn("authorization", json.dumps(result).lower())
        for actor, method, path, body in fake.calls:
            self.assertTrue(path.startswith("/api/"), path)
            if body is not None:
                self.assertNotIn("$sheet_id", json.dumps(body))
        self.assertEqual(fake.calls[0][0], "alice")
        self.assertEqual(fake.calls[0][2], "/api/sheet/new")
        self.assertEqual(fake.calls[0][3]["title"], "Five editors")
        self.assertEqual(fake.calls[0][3]["rows"], [["1", "2"], ["3", "4"], ["seed-a", ""]])
        shares = [body for _, _, path, body in fake.calls if path == "/api/sheet/share"]
        self.assertEqual(len(shares), 5)
        by_email = {share["email"]: share["permission"] for share in shares}
        self.assertEqual(by_email["observer-3705@example.test"], "view")
        for email in (
            "bob-3705@example.test", "carol-3705@example.test",
            "dave-3705@example.test", "erin-3705@example.test",
        ):
            self.assertEqual(by_email[email], "edit")
        probe = [call for call in fake.calls if call[0] == "observer" and call[2] == "/api/sheet/cell"]
        self.assertEqual(len(probe), 1)
        self.assertEqual(probe[0][3]["value"], "observer-write")
        self.assertEqual(probe[0][3]["sheet_id"], "wb-3705-five-editors")
        self.assertTrue(any(path.startswith("/api/sheet/load?id=") for _, _, path, _ in fake.calls))
        # The input manifest is never mutated by provisioning.
        self.assertEqual(self.manifest["mode"], "dry-run")
        self.assertFalse(self.manifest["provisioning_result"]["applied"])

    def test_mock_provisioning_refuses_allowed_observer_write_and_bad_create(self):
        with self.assertRaises(fixture.FixtureError):
            fixture.apply_provisioning(self.manifest, FakeTransport(observer_status=200, observer_body={"ok": True}))
        with self.assertRaises(fixture.FixtureError):
            fixture.apply_provisioning(self.manifest, FakeTransport(observer_body={"error": "unrelated"}))
        with self.assertRaises(fixture.FixtureError):
            fixture.apply_provisioning(self.manifest, FakeTransport(create_body={"name": "missing id"}))
        low_budget = {**self.config, "max_requests": 1}
        with self.assertRaises(fixture.FixtureError):
            fixture.build_manifest(low_budget)

    def test_loopback_transport_bounds_and_cookie_handling_without_network(self):
        for bad in ("http://example.com:3080", "http://user:pass@localhost:3080", "https://localhost:3080"):
            with self.assertRaises(fixture.FixtureError):
                fixture.LoopbackTransport(bad, {})
        FakeConnection.instances = []
        transport = fixture.LoopbackTransport("http://127.0.0.1:3080", {"alice": "sid=local"}, timeout_s=2, max_requests=1)
        with mock.patch.object(http.client, "HTTPConnection", FakeConnection):
            status, data = transport.request("alice", "GET", "/api/sheet/load?id=x")
            self.assertEqual((status, data), (200, {"ok": True}))
            self.assertEqual(FakeConnection.instances[0].host, "127.0.0.1")
            self.assertEqual(FakeConnection.instances[0].port, 3080)
            self.assertEqual(FakeConnection.instances[0].requests[0][2]["Cookie"], "sid=local")
            self.assertTrue(FakeConnection.instances[0].closed)
            with self.assertRaises(fixture.FixtureError):
                transport.request("alice", "GET", "/api/sheet/load?id=x")
        with self.assertRaises(fixture.FixtureError):
            fixture.LoopbackTransport("http://localhost:3080", {}, max_requests=0)
        with self.assertRaises(fixture.FixtureError):
            fixture.LoopbackTransport("http://localhost:3080", {}, timeout_s=99)
        with haystack() as temp:
            root = Path(temp)
            profile = root / "alice"
            profile.mkdir(mode=0o700)
            cookie_file = profile / "Cookies.json"
            cookie_file.write_text(json.dumps([
                {"name": "sid", "value": "local", "domain": "localhost"},
                {"name": "other", "value": "ignore", "domain": ".example.com"},
            ]), encoding="utf-8")
            os.chmod(cookie_file, 0o600)
            headers = fixture.load_cookie_dir(root, ["alice"])
            self.assertEqual(headers, {"alice": "sid=local"})
            os.chmod(cookie_file, 0o644)
            with self.assertRaises(fixture.FixtureError):
                fixture.load_cookie_dir(root, ["alice"])
            with self.assertRaises(fixture.FixtureError):
                fixture.load_cookie_dir(root, ["observer"])

    def test_cli_provision_guardrails_do_not_touch_network(self):
        def forbidden(*args, **kwargs):
            raise AssertionError("guardrails must fail before any network call")

        with mock.patch.object(socket, "socket", forbidden), \
             mock.patch.object(http.client, "HTTPConnection", forbidden), \
             mock.patch("sys.stderr", new_callable=io.StringIO):
            self.assertEqual(fixture.main(["--provision"]), 2)
            self.assertEqual(fixture.main(["--provision", "--dry-run"]), 2)
            self.assertEqual(fixture.main(["--plan", "--cookie-dir", "/tmp"]), 2)
            self.assertEqual(
                fixture.main(["--provision", "--api-base", "http://example.com:3080", "--cookie-dir", "/tmp"]), 2
            )
        with mock.patch("sys.stdout", new_callable=io.StringIO), haystack() as temp:
            output = Path(temp) / "manifest.json"
            self.assertEqual(fixture.main(["--plan", "--config", str(CONFIG_PATH), "--output", str(output)]), 0)
            self.assertEqual(output.read_text(encoding="utf-8"), GOLDEN_PATH.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
