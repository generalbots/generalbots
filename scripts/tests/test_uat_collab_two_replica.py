#!/usr/bin/env python3
"""Offline contract tests for #3716 two-replica collaboration UAT harness.

Run: python3 scripts/tests/test_uat_collab_two_replica.py
No server, browser, network, cargo or credentials are used.
"""

import ast
import copy
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "uat_collab_two_replica.py"

spec = importlib.util.spec_from_file_location("uat_collab_two_replica", SCRIPT)
harness = importlib.util.module_from_spec(spec)
spec.loader.exec_module(harness)


def run_script(*args, env=None):
    merged = dict(os.environ)
    if env:
        merged.update(env)
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        cwd=str(ROOT),
        env=merged,
        text=True,
        capture_output=True,
        timeout=30,
    )


class TwoReplicaHarnessContract(unittest.TestCase):
    def setUp(self):
        self.plan = harness.build_plan()
        self.plan_text = harness.canonical_json(self.plan)

    def test_plan_cli_is_deterministic_and_valid(self):
        first = run_script("--plan")
        second = run_script("--plan")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(first.stdout, second.stdout)
        self.assertEqual(first.stdout, self.plan_text)
        plan = json.loads(first.stdout)
        self.assertEqual(plan["schema"], harness.SCHEMA)
        self.assertEqual(plan["issue"], 3716)
        self.assertIs(plan["live_uat_claimed"], False)
        self.assertIs(plan["offline_only"], True)
        self.assertIs(plan["network_used"], False)
        self.assertEqual(harness.validate_plan(plan), [])

    def test_replica_routing_table_five_editors_and_sixth_reader(self):
        plan = self.plan
        self.assertEqual(set(plan["replicas"]), {"A", "B"})
        rep_a, rep_b = plan["replicas"]["A"], plan["replicas"]["B"]
        self.assertNotEqual(rep_a["replica_id"], rep_b["replica_id"])
        for replica in (rep_a, rep_b):
            self.assertIn("gateway", replica["roles"])
            self.assertIn("realtime", replica["roles"])
            self.assertTrue(replica["symbolic_host"].endswith(".invalid"))
            self.assertEqual(replica["liveness_probe"], "/health")
            self.assertEqual(replica["readiness_probe"], "/ready")
        routing = plan["routing"]
        self.assertEqual(routing["mode"], "single_writer_routing")
        self.assertEqual(routing["pin_key"], "resource_id")
        self.assertEqual(routing["summary"], {
            "replicas": 2, "editors": 5, "readers": 1, "sessions": 6, "routes": 18,
        })
        docs = routing["documents"]
        self.assertEqual(docs["sheet"]["owner_replica"], "A")
        self.assertEqual(docs["docs"]["owner_replica"], "B")
        self.assertEqual(docs["slides"]["owner_replica"], "A")
        for app, doc in docs.items():
            self.assertNotEqual(doc["owner_replica"], doc["failover_replica"])
            self.assertEqual(doc["fixture"], harness.APP_SPECS[app]["fixture"])
        participants = routing["participants"]
        self.assertEqual(len(participants), 6)
        self.assertEqual([p["id"] for p in participants],
                         ["editor-1", "editor-2", "editor-3", "editor-4", "editor-5", "reader-6"])
        editors = [p for p in participants if p["role"] == "editor"]
        readers = [p for p in participants if p["role"] == "reader"]
        self.assertEqual(len(editors), 5)
        self.assertEqual(len(readers), 1)
        self.assertTrue(all(p["can_write"] is True for p in editors))
        self.assertIs(readers[0]["can_write"], False)
        for participant in participants:
            self.assertEqual(set(participant["routes"]), {"sheet", "docs", "slides"})
            for app, route in participant["routes"].items():
                self.assertEqual(route["primary"], docs[app]["owner_replica"])
                self.assertEqual(route["failover"], docs[app]["failover_replica"])

    def test_per_app_sheet_docs_slides_matrix(self):
        matrix = self.plan["scenario_matrix"]
        self.assertEqual(set(matrix), {"sheet", "docs", "slides"})
        expected_ops = {
            "sheet": ("/api/sheet/{resource_id}/ops?since={cursor}",
                      "/api/sheet/load?id={resource_id}"),
            "docs": ("/api/collab/ops?resource_type=docs&resource_id={resource_id}&since={cursor}",
                     "/api/docs/load?id={resource_id}"),
            "slides": ("/api/collab/ops?resource_type=slides&resource_id={resource_id}&since={cursor}",
                       "/api/slides/{resource_id}"),
        }
        for app, row in matrix.items():
            self.assertEqual(row["fixture"], harness.APP_SPECS[app]["fixture"])
            self.assertEqual(row["owner_replica"], harness.APP_SPECS[app]["owner"])
            self.assertEqual(row["failover_replica"], harness.APP_SPECS[app]["failover"])
            self.assertEqual(row["burst"]["editors"], 5)
            self.assertEqual(row["burst"]["reader_sessions"], 1)
            self.assertIs(row["burst"]["reader_writes_allowed"], False)
            self.assertEqual((row["ops_endpoint_template"], row["load_endpoint_template"]),
                             expected_ops[app])
            self.assertEqual(row["sync_endpoint"], "/api/collab/ops/sync")
            self.assertTrue(row["convergence_assertions"])
            self.assertEqual(row["fault_sequence"], [
                "delayed_persistence", "controlled_drain", "restart",
                "reconnect_resync", "reader_enforcement",
            ])
            self.assertTrue(set(row["metrics_required"]) >= set(harness.METRIC_FIELDS))
        self.assertEqual(matrix["docs"]["resource_type"], "docs")
        self.assertEqual(matrix["sheet"]["resource_type"], "sheet")
        self.assertEqual(matrix["slides"]["resource_type"], "slides")

    def test_fault_injection_steps_cover_delay_drain_restart_per_app(self):
        steps = self.plan["fault_injection"]["steps"]
        ids = [step["id"] for step in steps]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertTrue(self.plan["fault_injection"]["staging_only"])
        self.assertIs(self.plan["fault_injection"]["production_allowed"], False)
        for app in ("sheet", "docs", "slides"):
            app_steps = [step for step in steps if step["app"] == app]
            faults = [step["fault_type"] for step in app_steps]
            order = [
                "none", "delayed_persistence", "controlled_drain", "restart",
                "reconnect_resync", "reader_enforcement", "rolling_handoff",
            ]
            self.assertEqual(faults, order)
            self.assertEqual(app_steps[0]["phase"], "baseline")
            self.assertEqual(app_steps[0]["replica"], harness.APP_SPECS[app]["owner"])
            delay = next(step for step in app_steps if step["fault_type"] == "delayed_persistence")
            self.assertGreaterEqual(delay["params"]["delay_ms"], 1)
            self.assertIs(delay["params"]["idempotent_client_op_id"], True)
            drain = next(step for step in app_steps if step["fault_type"] == "controlled_drain")
            self.assertGreaterEqual(drain["params"]["drain_timeout_ms"], 1)
            self.assertIs(drain["params"]["new_traffic_to_draining_owner"], False)
            self.assertEqual(drain["params"]["active_replicas_remaining"],
                             [harness.APP_SPECS[app]["failover"]])
            restart = next(step for step in app_steps if step["fault_type"] == "restart")
            self.assertGreaterEqual(restart["params"]["ready_timeout_ms"], 1)
            self.assertIs(restart["params"]["keep_failover_active"], True)
            for step in app_steps:
                self.assertIs(step["staging_only"], True)
                self.assertTrue(step["assertions"])
                self.assertTrue(step["abort_if"])
                self.assertEqual(set(step["metrics_required"]), set(harness.METRIC_FIELDS))
            reader = next(step for step in app_steps if step["fault_type"] == "reader_enforcement")
            self.assertEqual(reader["params"]["reader"], "reader-6")
            self.assertIs(reader["params"]["verify_reader_snapshot_matches_editors"], True)
        rolling = [step for step in steps if step["app"] == "all" and step["fault_type"] == "restart"]
        self.assertEqual(len(rolling), 1)
        self.assertEqual(rolling[0]["params"]["order"], ["A", "B"])
        self.assertEqual(rolling[0]["params"]["max_concurrent_unavailable_replicas"], 1)

    def test_metrics_schema_and_validator(self):
        schema = self.plan["metrics_schema"]
        self.assertEqual(schema["required"], list(harness.METRIC_FIELDS))
        for field in harness.METRIC_FIELDS:
            self.assertEqual(schema["properties"][field]["type"], "integer")
            self.assertEqual(schema["properties"][field]["minimum"], 0)
        good = {
            "recovery_time_ms": 1200,
            "replay_depth": 7,
            "lost_count": 0,
            "duplicate_count": 0,
            "convergence_time_ms": 450,
        }
        result = harness.validate_metrics(good)
        self.assertEqual(result, {"valid": True, "pass": True, "errors": [], "violations": []})
        failing = dict(good, lost_count=1, duplicate_count=2, recovery_time_ms=30001)
        result = harness.validate_metrics(failing)
        self.assertTrue(result["valid"])
        self.assertFalse(result["pass"])
        self.assertEqual(len(result["violations"]), 3)
        invalid_cases = [
            dict(good, replay_depth=-1),
            dict(good, lost_count=True),
            dict(good, convergence_time_ms="10"),
            {key: value for key, value in good.items() if key != "duplicate_count"},
            dict(good, extra=1),
        ]
        for metrics in invalid_cases:
            self.assertFalse(harness.validate_metrics(metrics)["valid"], metrics)
        with tempfile.TemporaryDirectory() as tmp:
            good_path = Path(tmp) / "good.json"
            bad_path = Path(tmp) / "bad.json"
            fail_path = Path(tmp) / "fail.json"
            good_path.write_text(json.dumps(good), encoding="utf-8")
            bad_path.write_text(json.dumps(dict(good, lost_count=-1)), encoding="utf-8")
            fail_path.write_text(json.dumps(failing), encoding="utf-8")
            self.assertEqual(run_script("--validate-metrics", str(good_path), "--require-pass").returncode, 0)
            self.assertNotEqual(run_script("--validate-metrics", str(bad_path)).returncode, 0)
            self.assertEqual(run_script("--validate-metrics", str(fail_path)).returncode, 0)
            self.assertNotEqual(
                run_script("--validate-metrics", str(fail_path), "--require-pass").returncode, 0)

    def test_deployment_modes_and_blockers_forbid_multi_writer_claim(self):
        modes = self.plan["deployment_modes"]
        self.assertIs(modes["shared_room_backend"]["implemented"], False)
        self.assertIs(modes["shared_room_backend"]["supported"], False)
        self.assertIs(modes["unrouted_multi_replica"]["supported"], False)
        self.assertIs(modes["single_writer_routing"]["cross_replica_multi_writer_claimed"], False)
        self.assertIs(modes["single_process"]["two_replica"], False)
        policy = self.plan["multi_writer_policy"]
        self.assertIs(policy["cross_replica_multi_writer_claimed"], False)
        self.assertIn("shared room/presence/undo backend", policy["rule"])
        self.assertIn("single-writer routing", policy["rule"])
        blockers = {item["id"]: item for item in self.plan["blockers"]}
        self.assertIn("shared-room-backend", blockers)
        self.assertIn("sticky-sessions-unsupported", blockers)
        self.assertIn("sticky_sessions", blockers["sticky-sessions-unsupported"]["blocker"])
        self.assertIn("presence and undo", blockers["shared-room-backend"]["blocker"])
        self.assertIn("durable op log", blockers["shared-room-backend"]["blocker"])
        self.assertTrue(self.plan["preconditions"])

    def test_plan_has_no_secrets_or_network_imports(self):
        self.assertEqual(harness.find_secret_leaks(self.plan_text), [])
        source = SCRIPT.read_text(encoding="utf-8")
        tree = ast.parse(source)
        imports = set()
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                imports.update(alias.name.split(".")[0] for alias in node.names)
            elif isinstance(node, ast.ImportFrom) and node.module:
                imports.add(node.module.split(".")[0])
        forbidden = {"socket", "urllib", "http", "requests", "websocket", "websockets", "ssl", "aiohttp"}
        self.assertEqual(imports & forbidden, set())

    def test_plan_and_dry_run_succeed_with_network_disabled(self):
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
            plan_run = run_script("--plan", env=env)
            dry_run = run_script("--dry-run", env=env)
            self.assertEqual(plan_run.returncode, 0, plan_run.stderr)
            self.assertEqual(plan_run.stdout, self.plan_text)
            self.assertEqual(dry_run.returncode, 0, dry_run.stderr)

    def test_dry_run_contract_and_app_filter(self):
        dry = json.loads(run_script("--dry-run").stdout)
        self.assertEqual(dry["schema"], harness.DRY_RUN_SCHEMA)
        self.assertEqual(dry["mode"], "dry_run")
        self.assertEqual(dry["execution"], "not_executed")
        self.assertIs(dry["network_used"], False)
        self.assertIs(dry["live_uat_claimed"], False)
        self.assertIs(dry["plan_valid"], True)
        self.assertEqual(dry["validation_errors"], [])
        self.assertEqual(dry["plan_sha256"], harness.plan_sha256(self.plan))
        self.assertEqual(dry["selected_apps"], ["sheet", "docs", "slides"])
        self.assertEqual(dry["scenario_count"], 3)
        self.assertEqual(dry["step_count"], len(self.plan["fault_injection"]["steps"]))
        self.assertEqual(dry["routing_summary"]["sessions"], 6)
        self.assertIs(dry["cross_replica_multi_writer_claimed"], False)
        self.assertEqual(dry["live_execution_status"], "not-implemented-in-offline-lane")
        docs_plan = json.loads(run_script("--plan", "--apps", "docs").stdout)
        self.assertEqual(docs_plan["apps"], ["docs"])
        self.assertEqual(set(docs_plan["scenario_matrix"]), {"docs"})
        self.assertEqual(docs_plan["routing"]["summary"]["routes"], 6)
        self.assertEqual(len(docs_plan["routing"]["participants"]), 6)
        self.assertTrue(all(step["app"] == "all" or step["app"] == "docs"
                            for step in docs_plan["fault_injection"]["steps"]))
        bad = run_script("--plan", "--apps", "calendar")
        self.assertNotEqual(bad.returncode, 0)

    def test_validate_plan_rejects_tampering_and_output_flag(self):
        with tempfile.TemporaryDirectory() as tmp:
            good = Path(tmp) / "plan.json"
            output = Path(tmp) / "written.json"
            self.assertEqual(run_script("--plan", "--output", str(good)).returncode, 0)
            self.assertEqual(good.read_text(encoding="utf-8"), self.plan_text)
            self.assertEqual(run_script("--dry-run", "--output", str(output)).returncode, 0)
            self.assertEqual(json.loads(output.read_text(encoding="utf-8"))["mode"], "dry_run")
            valid = run_script("--validate-plan", str(good))
            self.assertEqual(valid.returncode, 0, valid.stdout)
            self.assertTrue(json.loads(valid.stdout)["valid"])
            tampered = copy.deepcopy(self.plan)
            tampered["live_uat_claimed"] = True
            tampered["deployment_modes"]["shared_room_backend"]["implemented"] = True
            tampered["routing"]["participants"] = [
                p for p in tampered["routing"]["participants"] if p["id"] != "reader-6"
            ]
            tampered["blockers"][0]["blocker"] = "token=real-secret-value-123"
            self.assertTrue(harness.validate_plan(tampered))
            bad = Path(tmp) / "bad-plan.json"
            bad.write_text(json.dumps(tampered), encoding="utf-8")
            self.assertNotEqual(run_script("--validate-plan", str(bad)).returncode, 0)
            invalid = Path(tmp) / "invalid.json"
            invalid.write_text("{not json", encoding="utf-8")
            self.assertNotEqual(run_script("--validate-plan", str(invalid)).returncode, 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
