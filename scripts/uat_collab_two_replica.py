#!/usr/bin/env python3
"""Deterministic offline plan/harness contract for #3716 two-replica collab UAT.

This script is the staging/UAT preparation lane: it emits a reproducible plan
and dry-run for a two-replica (A/B) rolling-restart collaboration test of
Sheet, Docs and Slides with five editors and a sixth read-only participant.
It does not open sockets, launch browsers, read credentials or touch a server.
Plan, dry-run and validation modes are pure local JSON operations.

Deployment-mode rule (also emitted in the plan JSON):
  * single_process: baseline only; in-memory rooms/presence/undo and the
    durable /api/collab/ops log live in one process. Not two-replica evidence.
  * single_writer_routing: supported two-replica UAT mode. Every writer and
    reader for one resource must be routed to the owning replica; ownership
    moves only after the old owner is draining/not-ready and has no writers.
    This tests replay/resync and rolling restart, not cross-replica multi-writer.
  * shared_room_backend: NOT implemented. Only the durable operation log is
    shared between processes; live rooms, presence and undo stacks are process
    memory. Cross-replica multi-writer claims are blocked until a shared room,
    presence and undo backend exists.
  * unrouted_multi_replica: blocked; round-robin routing splits live rooms and
    cannot claim multi-writer collaboration.

Additional staging blocker: the committed botscale edge planner currently
rejects sticky sessions ("sticky sessions are not supported for HA routing"),
so a staging run must supply explicit per-resource ownership routing/fencing
rather than claiming default edge sticky-session support.

Live usage (operator, future staging lane): inspect `--dry-run`, capture
`--plan --output <plan.json>`, run only with explicit staging controls and
owner-only local profiles, then validate collected metrics with
`--validate-metrics <metrics.json> --require-pass`. Never put endpoints,
credentials, cookies or tokens into the plan or evidence JSON; symbolic hosts
use the reserved `.invalid` domain and real staging addresses stay out of git.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

SCHEMA = "gb.uat.collab-two-replica.plan.v1"
DRY_RUN_SCHEMA = "gb.uat.collab-two-replica.dry-run.v1"
METRICS_SCHEMA = "gb.uat.collab-two-replica.metrics.v1"
ISSUE = 3716
APPS = ("sheet", "docs", "slides")
EDITORS = tuple("editor-%d" % i for i in range(1, 6))
READER = "reader-6"
SESSIONS = EDITORS + (READER,)
METRIC_FIELDS = (
    "recovery_time_ms",
    "replay_depth",
    "lost_count",
    "duplicate_count",
    "convergence_time_ms",
)

APP_SPECS = {
    "sheet": {
        "fixture": "GB-COLLAB-SHEET-001",
        "resource_type": "sheet",
        "owner": "A",
        "failover": "B",
        "ui_path": "/suite/sheet/sheet.html",
        "ws_path": "/ws/sheet/{resource_id}",
        "load_endpoint": "/api/sheet/load?id={resource_id}",
        "ops_endpoint": "/api/sheet/{resource_id}/ops?since={cursor}",
        "edits_per_editor": 4,
        "editor_operations": [
            "cell_update",
            "offline_replay_batch",
            "same_cell_conflict_lww",
        ],
        "resync_action": "reload_authoritative_workbook_and_resume_from_version",
        "assertions": [
            "the sheet cursor advances monotonically and never moves backwards after restart",
            "every editor cell survives replay/resync exactly once with no duplicate cell row",
            "a same-cell conflict converges on the server-authoritative version without silent loss",
            "offline_replay applies retained edits once and reports applied/lost counts",
        ],
    },
    "docs": {
        "fixture": "GB-COLLAB-DOCS-001",
        "resource_type": "docs",
        "owner": "B",
        "failover": "A",
        "ui_path": "/suite/docs/docs.html",
        "ws_path": "/ws/docs/{resource_id}",
        "load_endpoint": "/api/docs/load?id={resource_id}",
        "ops_endpoint": "/api/collab/ops?resource_type=docs&resource_id={resource_id}&since={cursor}",
        "edits_per_editor": 4,
        "editor_operations": [
            "block_replace",
            "three_way_merge_local_and_remote",
            "explicit_resync_catch_up",
        ],
        "resync_action": "reload_authoritative_body_and_merge_local_blocks_once",
        "assertions": [
            "reconnect reloads the authoritative document body and advances the merge base",
            "a local offline block and a remote block both survive explicit resync",
            "duplicate block application or leftover stale marker is absent after reconvergence",
            "editor history is marked stale after remote resync without discarding local edits",
        ],
    },
    "slides": {
        "fixture": "GB-COLLAB-SLIDES-001",
        "resource_type": "slides",
        "owner": "A",
        "failover": "B",
        "ui_path": "/suite/slides/slides.html",
        "ws_path": "/ws/slides/{resource_id}",
        "load_endpoint": "/api/slides/{resource_id}",
        "ops_endpoint": "/api/collab/ops?resource_type=slides&resource_id={resource_id}&since={cursor}",
        "edits_per_editor": 4,
        "editor_operations": [
            "element_geometry_update",
            "element_text_style_update",
            "structural_slide_refresh_on_remote_add_remove",
        ],
        "resync_action": "reload_authoritative_deck_and_apply_element_delta_once",
        "assertions": [
            "reconnect fetches the authoritative deck and applies missed element deltas once",
            "element geometry, rotation, text and style converge for all five editors",
            "remote structural add/remove refreshes the current slide without duplicate elements",
            "deck model stays authoritative for later reads after resync",
        ],
    },
}

REPLICAS = {
    "A": {
        "replica_id": "uat-replica-a",
        "symbolic_host": "replica-a.staging.invalid",
        "roles": ["gateway", "realtime"],
        "api_port": 5858,
        "ui_port": 5859,
        "liveness_probe": "/health",
        "readiness_probe": "/ready",
        "restart_control": "staging.service_restart",
        "restart_timeout_ms": 30000,
    },
    "B": {
        "replica_id": "uat-replica-b",
        "symbolic_host": "replica-b.staging.invalid",
        "roles": ["gateway", "realtime"],
        "api_port": 5858,
        "ui_port": 5859,
        "liveness_probe": "/health",
        "readiness_probe": "/ready",
        "restart_control": "staging.service_restart",
        "restart_timeout_ms": 30000,
    },
}


def _metrics_schema():
    return {
        "schema": METRICS_SCHEMA,
        "type": "object",
        "additionalProperties": False,
        "required": list(METRIC_FIELDS),
        "properties": {
            "recovery_time_ms": {
                "type": "integer",
                "minimum": 0,
                "unit": "ms",
                "description": "Fault start (delay/drain/restart) to route ready and all 6 sessions reconnected/resynced.",
                "budget_max": 30000,
            },
            "replay_depth": {
                "type": "integer",
                "minimum": 0,
                "unit": "ops",
                "description": "Durable ops replayed/diffed from session cursors during reconnect/resync (max across sessions).",
            },
            "lost_count": {
                "type": "integer",
                "minimum": 0,
                "unit": "ops",
                "description": "Acknowledged or queued edits missing from converged authoritative state after replay/resync.",
            },
            "duplicate_count": {
                "type": "integer",
                "minimum": 0,
                "unit": "ops",
                "description": "Duplicate ops, cells, document blocks or slide elements observed after retry/replay.",
            },
            "convergence_time_ms": {
                "type": "integer",
                "minimum": 0,
                "unit": "ms",
                "description": "Reconnect burst completion to all 6 sessions reporting the same authoritative version and content.",
                "budget_max": 30000,
            },
        },
        "pass_criteria": {
            "lost_count": {"equals": 0},
            "duplicate_count": {"equals": 0},
            "recovery_time_ms": {"maximum": 30000},
            "convergence_time_ms": {"maximum": 30000},
            "replay_depth": {"minimum": 0},
        },
        "note": "Budgets are provisional UAT ceilings; plan/dry-run values are declarations, never measurements.",
    }


def _deployment_modes():
    return {
        "single_process": {
            "supported": True,
            "two_replica": False,
            "cross_replica_multi_writer_claimed": False,
            "notes": "Baseline reference only: room/presence/undo and the durable log share one process.",
        },
        "single_writer_routing": {
            "supported": True,
            "two_replica": True,
            "cross_replica_multi_writer_claimed": False,
            "required_for_harness": True,
            "preconditions": [
                "all writers and readers for one resource are pinned to the owning replica",
                "ownership moves only after the old owner is draining/not-ready and has no active writers",
                "the durable /api/collab/ops log and advisory-locked revision live in shared PostgreSQL",
                "presence, per-user undo and live broadcast remain owner-local and are not claimed cross-replica",
                "staging provides explicit per-resource routing/fencing; default edge HA rejects sticky sessions",
            ],
        },
        "shared_room_backend": {
            "supported": False,
            "implemented": False,
            "two_replica": False,
            "cross_replica_multi_writer_claimed": False,
            "blocker": "Live rooms, presence and per-user undo are process memory; only the durable operation log is shared.",
        },
        "unrouted_multi_replica": {
            "supported": False,
            "cross_replica_multi_writer_claimed": False,
            "blocker": "Round-robin replicas split live rooms/presence/undo and cannot claim multi-writer collaboration.",
        },
    }


def _add_step(steps, step_id, app, phase, fault_type, replica, action, params, assertions):
    steps.append({
        "id": step_id,
        "app": app,
        "phase": phase,
        "fault_type": fault_type,
        "replica": replica,
        "action": action,
        "staging_only": True,
        "params": params,
        "assertions": assertions,
        "metrics_required": list(METRIC_FIELDS),
        "abort_if": [
            "more than one replica is draining or not ready",
            "any operation is acknowledged twice for the same client_op_id",
            "reader write succeeds or a session bypasses its assigned owner",
            "metrics cannot be recorded or contain a secret/real hostname",
        ],
    })


def _build_steps(selected_apps, docs):
    steps = []
    _add_step(
        steps,
        "all-00-preflight-two-replica",
        "all",
        "preflight",
        "none",
        "A+B",
        "verify_preconditions_and_routing_table",
        {
            "require_deployment_mode": "single_writer_routing",
            "require_roles": ["gateway", "realtime"],
            "require_distinct_replica_ids": True,
            "require_shared_durable_log": True,
            "require_owner_only_profiles": True,
            "reject_production": True,
            "certify_no_multi_writer_claim": True,
            "sessions": {"editors": list(EDITORS), "reader": READER},
        },
        [
            "both replicas answer liveness and readiness with distinct replica ids",
            "no cross-replica multi-writer claim is made in the run/evidence",
            "all 6 synthetic sessions resolve to the expected resource owner",
        ],
    )
    for app in selected_apps:
        spec = APP_SPECS[app]
        owner, failover = spec["owner"], spec["failover"]
        doc = docs[app]
        prefix = "%s" % app
        burst_key = "uat-%s-%s" % (ISSUE, app)
        _add_step(
            steps,
            prefix + "-01-baseline-burst",
            app,
            "baseline",
            "none",
            owner,
            "open_six_sessions_and_apply_edit_burst",
            {
                "fixture": doc["fixture"],
                "routes": {app: {"primary": owner, "failover": failover}},
                "sessions": {"editors": list(EDITORS), "reader": READER},
                "edits_per_editor": spec["edits_per_editor"],
                "reader_writes": 0,
                "idempotency_key_prefix": burst_key,
                "seed": ISSUE,
            },
            spec["assertions"] + [
                "five editors and the sixth read-only reader all observe the baseline version",
            ],
        )
        _add_step(
            steps,
            prefix + "-02-delayed-persistence",
            app,
            "fault",
            "delayed_persistence",
            owner,
            "inject_persist_delay_then_edit_burst",
            {
                "fixture": doc["fixture"],
                "delay_ms": 1500,
                "fault_duration_ms": 6000,
                "retry_limit": 3,
                "idempotent_client_op_id": True,
                "unique_client_op_ids_per_editor": True,
                "must_revert_before_next_step": True,
                "sessions": {"editors": list(EDITORS), "reader": READER},
            },
            [
                "acks never advance a cursor past the committed durable revision",
                "retrying the same client_op_id returns the committed op without a duplicate",
                "after delay removal the converged op count matches five editors' unique edits",
            ],
        )
        _add_step(
            steps,
            prefix + "-03-controlled-drain",
            app,
            "fault",
            "controlled_drain",
            owner,
            "mark_owner_draining_and_move_routes",
            {
                "fixture": doc["fixture"],
                "drain_timeout_ms": 15000,
                "liveness_expected_status": 200,
                "readiness_expected_not_ready": True,
                "in_flight_handlers_must_settle": True,
                "new_traffic_to_draining_owner": False,
                "route_after_drain": {app: {"primary": failover, "failover": owner}},
                "active_replicas_remaining": [failover],
            },
            [
                "owner stays live but reports not-ready and is excluded from active upstreams",
                "no new session or write is accepted by the draining owner",
                "in-flight work drains within timeout and failover owns all 6 sessions",
                "durable revision remains monotonic with no split-brain owner",
            ],
        )
        _add_step(
            steps,
            prefix + "-04-restart-owner",
            app,
            "fault",
            "restart",
            owner,
            "restart_drained_replica_while_failover_serves",
            {
                "fixture": doc["fixture"],
                "graceful_timeout_ms": 15000,
                "ready_timeout_ms": 30000,
                "keep_failover_active": True,
                "require_readiness_before_route_restore": True,
                "boot_epoch_must_change": True,
                "clear_drain_after_ready": False,
            },
            [
                "owner restarts without dropping the only healthy replica",
                "failover remains live and serves all 6 sessions during downtime",
                "durable op log survives restart with unchanged committed revisions",
                "owner is ready before any route restoration is considered",
            ],
        )
        _add_step(
            steps,
            prefix + "-05-reconnect-resync",
            app,
            "recovery",
            "reconnect_resync",
            failover,
            "reconnect_sessions_and_sync_with_cursor",
            {
                "fixture": doc["fixture"],
                "sessions": {"editors": list(EDITORS), "reader": READER},
                "sync_endpoint": "/api/collab/ops/sync",
                "since": "per-session-last-applied-lamport-cursor",
                "expected_verdicts": ["resume", "resync_required"],
                "on_resync_required": spec["resync_action"],
                "ops_endpoint_template": spec["ops_endpoint"],
                "load_endpoint_template": spec["load_endpoint"],
                "offline_queue_flush": True,
                "idempotency_keys_preserved": True,
            },
            spec["assertions"] + [
                "five editors and the sixth reader all converge with lost_count == 0 and duplicate_count == 0",
                "recovery_time_ms and convergence_time_ms are measured and recorded",
            ],
        )
        _add_step(
            steps,
            prefix + "-06-reader-readonly",
            app,
            "recovery",
            "reader_enforcement",
            "A+B",
            "attempt_reader_write_and_verify_refusal",
            {
                "fixture": doc["fixture"],
                "reader": READER,
                "write_attempts_per_replica": 2,
                "replicas": ["A", "B"],
                "expected_http_status": 403,
                "expected_outcome": "read_only_refusal_no_state_change",
                "verify_reader_snapshot_matches_editors": True,
            },
            [
                "the sixth session is read-only on both replicas and cannot mutate the resource",
                "reader observes the same converged content/version as the five editors after sync",
                "refused reader writes do not alter durable op count or version",
            ],
        )
        _add_step(
            steps,
            prefix + "-07-restore-owner-handoff",
            app,
            "handoff",
            "rolling_handoff",
            owner,
            "clear_drain_and_restore_single_writer_route",
            {
                "fixture": doc["fixture"],
                "require_failover_drained_before_route_back": True,
                "route_after_restore": {app: {"primary": owner, "failover": failover}},
                "verify_no_overlapping_owner_writers": True,
                "verify_convergence_after_handoff": True,
            },
            [
                "ownership returns to the ready owner only after failover stops new traffic",
                "no session writes to two owners for the same resource during handoff",
                "converged state and cursors remain valid after route restoration",
            ],
        )
    _add_step(
        steps,
        "all-08-dual-replica-rolling-restart",
        "all",
        "handoff",
        "restart",
        "A+B",
        "rolling_restart_one_replica_at_a_time",
        {
            "order": ["A", "B"],
            "max_concurrent_unavailable_replicas": 1,
            "min_ready_replicas_at_all_times": 1,
            "drain_before_restart": True,
            "require_ready_before_next_replica": True,
            "verify_convergence_after_each_replica": True,
        },
        [
            "at least one active gateway+realtime replica serves every app throughout the roll",
            "both replicas restart once and return ready with shared durable log intact",
            "all apps still report lost_count == 0, duplicate_count == 0 and bounded convergence",
        ],
    )
    return steps


def build_plan(selected_apps=None):
    apps = list(APPS if selected_apps is None else selected_apps)
    if not apps or any(app not in APP_SPECS for app in apps):
        raise ValueError("apps must be a non-empty subset of %s" % ",".join(APPS))
    if len(set(apps)) != len(apps):
        raise ValueError("apps must not contain duplicates")
    docs = {}
    matrix = {}
    for app in apps:
        spec = APP_SPECS[app]
        docs[app] = {
            "fixture": spec["fixture"],
            "resource_type": spec["resource_type"],
            "owner_replica": spec["owner"],
            "failover_replica": spec["failover"],
            "pin_key": "resource_id",
        }
        matrix[app] = {
            "app": app,
            "fixture": spec["fixture"],
            "resource_type": spec["resource_type"],
            "owner_replica": spec["owner"],
            "failover_replica": spec["failover"],
            "ui_path": spec["ui_path"],
            "ws_path_template": spec["ws_path"],
            "load_endpoint_template": spec["load_endpoint"],
            "ops_endpoint_template": spec["ops_endpoint"],
            "sync_endpoint": "/api/collab/ops/sync",
            "state_endpoint": "/api/collab/ops/state?resource_type={resource_type}&resource_id={resource_id}",
            "editor_operations": list(spec["editor_operations"]),
            "resync_action": spec["resync_action"],
            "burst": {
                "editors": len(EDITORS),
                "edits_per_editor": spec["edits_per_editor"],
                "reader_sessions": 1,
                "reader_writes_allowed": False,
            },
            "convergence_assertions": list(spec["assertions"]),
            "fault_sequence": [
                "delayed_persistence",
                "controlled_drain",
                "restart",
                "reconnect_resync",
                "reader_enforcement",
            ],
            "metrics_required": list(METRIC_FIELDS),
        }
    participants = []
    for participant in SESSIONS:
        role = "reader" if participant == READER else "editor"
        routes = {}
        for app in apps:
            spec = APP_SPECS[app]
            routes[app] = {"primary": spec["owner"], "failover": spec["failover"]}
        participants.append({
            "id": participant,
            "role": role,
            "can_write": role == "editor",
            "profile_ref": "synthetic:" + participant,
            "routes": routes,
            "expected_sessions": 1,
        })
    steps = _build_steps(apps, docs)
    return {
        "schema": SCHEMA,
        "issue": ISSUE,
        "kind": "two-replica-rolling-restart-uat-plan",
        "offline_only": True,
        "live_uat_claimed": False,
        "network_used": False,
        "deterministic": True,
        "seed": ISSUE,
        "apps": apps,
        "replicas": {key: dict(REPLICAS[key]) for key in ("A", "B")},
        "multi_writer_policy": {
            "cross_replica_multi_writer_claimed": False,
            "rule": (
                "No multi-writer claim without a shared room/presence/undo backend or "
                "single-writer routing that pins every writer for a resource to one owner."
            ),
            "allowed_claim": (
                "Multi-user collaboration within one owning replica process; durable "
                "operation-log replay/resync across replicas."
            ),
        },
        "routing": {
            "mode": "single_writer_routing",
            "pin_key": "resource_id",
            "policy": (
                "All writers and the read-only reader for a resource route to its owner; "
                "failover happens only after draining/not-ready fencing."
            ),
            "documents": docs,
            "participants": participants,
            "summary": {
                "replicas": 2,
                "editors": len(EDITORS),
                "readers": 1,
                "sessions": len(SESSIONS),
                "routes": len(SESSIONS) * len(apps),
            },
        },
        "scenario_matrix": matrix,
        "fault_injection": {
            "staging_only": True,
            "production_allowed": False,
            "network_used_by_plan": False,
            "controls": {
                "delayed_persistence": {
                    "action": "staging_inject_persist_delay",
                    "delay_ms": 1500,
                    "duration_ms": 6000,
                    "reversible": True,
                },
                "controlled_drain": {
                    "action": "staging_edge_drain",
                    "drain_timeout_ms": 15000,
                    "liveness_stays_200": True,
                    "readiness_fails": True,
                },
                "restart": {
                    "action": "staging_service_restart",
                    "graceful_timeout_ms": 15000,
                    "ready_timeout_ms": 30000,
                    "one_replica_at_a_time": True,
                },
            },
            "steps": steps,
        },
        "metrics_schema": _metrics_schema(),
        "deployment_modes": _deployment_modes(),
        "preconditions": [
            {"id": "two-replica-topology", "requirement": "Replica A and B both run gateway+realtime with distinct replica ids on staging only."},
            {"id": "shared-durable-log", "requirement": "Both replicas share PostgreSQL and the advisory-locked durable collab_ops operation log."},
            {"id": "owner-routing-fence", "requirement": "Staging pins every writer/reader for a resource to one owner and fences ownership on drain/readiness loss."},
            {"id": "safe-fault-controls", "requirement": "Delayed persistence, drain and restart controls are explicit staging-only, reversible and bounded."},
            {"id": "synthetic-six-sessions", "requirement": "Five editor profiles and one read-only reader profile exist with owner-only local credentials outside git."},
            {"id": "no-secret-plan", "requirement": "Plan and evidence JSON contain symbolic .invalid hosts, no credentials and no production endpoints."},
        ],
        "blockers": [
            {"id": "shared-room-backend", "scope": "cross-replica multi-writer claim", "blocker": "Rooms, presence and undo are process-local; only the durable op log is shared."},
            {"id": "sticky-sessions-unsupported", "scope": "default HA edge", "blocker": "Committed botscale edge planner rejects sticky_sessions; staging must provide explicit resource-owner routing/fence."},
            {"id": "live-controls-not-in-offline-lane", "scope": "live execution", "blocker": "This offline lane does not call staging APIs, browsers or fault controls; a live lane must supply and verify them."},
            {"id": "no-live-pass-claim", "scope": "evidence", "blocker": "Plan/dry-run are not live UAT; scenario matrix stays pending until a deployed staging run records passing metrics."},
        ],
        "live_usage": {
            "offline_plan_command": "python3 scripts/uat_collab_two_replica.py --plan",
            "dry_run_command": "python3 scripts/uat_collab_two_replica.py --dry-run",
            "validate_plan_command": "python3 scripts/uat_collab_two_replica.py --validate-plan <plan.json>",
            "validate_metrics_command": "python3 scripts/uat_collab_two_replica.py --validate-metrics <metrics.json> --require-pass",
            "python_test_command": "python3 scripts/tests/test_uat_collab_two_replica.py",
            "node_test_command": "node scripts/tests/issue_3716_two_replica_harness_offline.js",
            "reconnect_test_command": "node botui/ui/suite/tests/issue_3716_collab_reconnect_resync_offline.js",
            "live_execution_status": "not-implemented-in-offline-lane",
            "live_execution_note": "Use the plan as the contract on an authorized staging stack; never target production or embed endpoints/credentials in git.",
        },
    }


def canonical_json(value):
    return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=True) + "\n"


def plan_sha256(plan):
    return hashlib.sha256(canonical_json(plan).encode("utf-8")).hexdigest()


def find_secret_leaks(text):
    patterns = [
        r"(?<![\w.])(?:\d{1,3}\.){3}\d{1,3}(?![\w.])",
        r"(?i)(?:password|passwd|token|secret|api[_-]?key|cookie|authorization)\s*[:=]\s*['\"]?[A-Za-z0-9_\-./+]{6,}",
        r"(?i)Bearer\s+[A-Za-z0-9._~+/-]{8,}",
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
        r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}",
    ]
    leaks = []
    for pattern in patterns:
        for match in re.finditer(pattern, text):
            leaks.append(match.group(0))
    for match in re.finditer(r"https?://([^/\s\"']+)", text):
        host = match.group(1).split(":", 1)[0].lower()
        if not (host.endswith(".invalid") or host in ("localhost", "127.0.0.1")):
            leaks.append(match.group(1))
    return leaks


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
    apps = plan.get("apps")
    if not isinstance(apps, list) or not apps or any(app not in APP_SPECS for app in apps):
        errors.append("plan apps must be a non-empty subset of sheet/docs/slides")
        apps = []
    if len(set(apps)) != len(apps):
        errors.append("plan apps must be unique")
    replicas = plan.get("replicas")
    if not isinstance(replicas, dict) or set(replicas) != {"A", "B"}:
        errors.append("plan must define replicas A and B")
    else:
        ids = [replicas[key].get("replica_id") for key in ("A", "B")]
        if len(set(ids)) != 2 or any(not value for value in ids):
            errors.append("replica ids must be distinct and non-empty")
        for key in ("A", "B"):
            rep = replicas[key]
            if not set(["gateway", "realtime"]).issubset(set(rep.get("roles", []))):
                errors.append("replica %s must serve gateway+realtime" % key)
            if not str(rep.get("symbolic_host", "")).endswith(".invalid"):
                errors.append("replica %s host must use .invalid placeholder" % key)
    routing = plan.get("routing", {})
    if routing.get("mode") != "single_writer_routing":
        errors.append("routing mode must be single_writer_routing")
    docs = routing.get("documents", {})
    matrix = plan.get("scenario_matrix", {})
    if set(docs) != set(apps) or set(matrix) != set(apps):
        errors.append("routing documents and scenario matrix must match apps")
    for app in apps:
        doc = docs.get(app, {})
        spec = APP_SPECS[app]
        if doc.get("fixture") != spec["fixture"]:
            errors.append("%s fixture mismatch" % app)
        if doc.get("owner_replica") != spec["owner"] or doc.get("failover_replica") != spec["failover"]:
            errors.append("%s owner/failover mismatch" % app)
        if doc.get("owner_replica") == doc.get("failover_replica"):
            errors.append("%s must have distinct owner and failover" % app)
        row = matrix.get(app, {})
        for field in ("fixture", "resource_type", "owner_replica", "failover_replica",
                      "ui_path", "ws_path_template", "load_endpoint_template",
                      "ops_endpoint_template", "sync_endpoint", "editor_operations",
                      "convergence_assertions", "fault_sequence"):
            if field not in row:
                errors.append("scenario matrix %s missing %s" % (app, field))
        if row.get("burst", {}).get("editors") != 5 or row.get("burst", {}).get("reader_writes_allowed") is not False:
            errors.append("%s burst must declare 5 editors and read-only reader" % app)
    participants = routing.get("participants", [])
    if len(participants) != 6:
        errors.append("routing table must contain 6 participants")
    ids = [item.get("id") for item in participants]
    if len(set(ids)) != len(ids) or set(ids) != set(SESSIONS):
        errors.append("participant ids must be editor-1..editor-5 plus reader-6")
    for item in participants:
        role = item.get("role")
        can_write = item.get("can_write")
        if role == "editor" and can_write is not True:
            errors.append("editor %s must be writable" % item.get("id"))
        if role == "reader" and can_write is not False:
            errors.append("reader %s must be read-only" % item.get("id"))
        if set(item.get("routes", {})) != set(apps):
            errors.append("participant %s routes must cover all apps" % item.get("id"))
        for app in apps:
            route = item.get("routes", {}).get(app, {})
            if route.get("primary") != APP_SPECS[app]["owner"] or route.get("failover") != APP_SPECS[app]["failover"]:
                errors.append("participant %s %s route must match resource owner/failover" % (item.get("id"), app))
    modes = plan.get("deployment_modes", {})
    if modes.get("shared_room_backend", {}).get("implemented") is not False:
        errors.append("shared room backend must not be claimed implemented")
    if modes.get("unrouted_multi_replica", {}).get("supported") is not False:
        errors.append("unrouted multi-replica must be unsupported")
    if modes.get("single_writer_routing", {}).get("cross_replica_multi_writer_claimed") is not False:
        errors.append("single-writer routing must not claim cross-replica multi-writer")
    if plan.get("multi_writer_policy", {}).get("cross_replica_multi_writer_claimed") is not False:
        errors.append("multi_writer_policy must not claim cross-replica multi-writer")
    if not plan.get("preconditions") or not plan.get("blockers"):
        errors.append("plan must document preconditions and blockers")
    blocker_ids = {item.get("id") for item in plan.get("blockers", []) if isinstance(item, dict)}
    for required in ("shared-room-backend", "sticky-sessions-unsupported"):
        if required not in blocker_ids:
            errors.append("blockers must include %s" % required)
    steps = plan.get("fault_injection", {}).get("steps", [])
    step_ids = [step.get("id") for step in steps]
    if not steps or len(set(step_ids)) != len(step_ids):
        errors.append("fault steps must exist with unique ids")
    by_app = {}
    for step in steps:
        by_app.setdefault(step.get("app"), []).append(step)
        for field in ("id", "app", "phase", "fault_type", "replica", "action", "params", "assertions"):
            if field not in step:
                errors.append("step %s missing %s" % (step.get("id"), field))
        if step.get("app") != "all":
            if set(step.get("metrics_required", [])) != set(METRIC_FIELDS):
                errors.append("step %s must require all metrics" % step.get("id"))
    for app in apps:
        faults = [step.get("fault_type") for step in by_app.get(app, [])]
        for required in ("delayed_persistence", "controlled_drain", "restart"):
            if required not in faults:
                errors.append("%s must include %s fault step" % (app, required))
        if "reconnect_resync" not in faults or "reader_enforcement" not in faults:
            errors.append("%s must include reconnect/resync and reader enforcement steps" % app)
    if not any(step.get("fault_type") == "restart" and step.get("app") == "all" for step in steps):
        errors.append("plan must include dual-replica rolling restart step")
    schema = plan.get("metrics_schema", {})
    if schema.get("required") != list(METRIC_FIELDS):
        errors.append("metrics_schema required fields mismatch")
    props = schema.get("properties", {})
    for field in METRIC_FIELDS:
        prop = props.get(field, {})
        if prop.get("type") != "integer" or prop.get("minimum") != 0:
            errors.append("metric %s must be non-negative integer" % field)
    criteria = schema.get("pass_criteria", {})
    if criteria.get("lost_count") != {"equals": 0} or criteria.get("duplicate_count") != {"equals": 0}:
        errors.append("metrics pass criteria must require lost_count == 0 and duplicate_count == 0")
    leaks = find_secret_leaks(canonical_json(plan))
    if leaks:
        errors.append("plan contains forbidden secret/host pattern: %s" % leaks[0])
    return errors


def validate_metrics(metrics):
    errors = []
    violations = []
    if not isinstance(metrics, dict):
        return {"valid": False, "pass": False, "errors": ["metrics must be a JSON object"], "violations": []}
    fields = METRIC_FIELDS
    for key in metrics:
        if key not in fields:
            errors.append("unknown metric field: %s" % key)
    for field in fields:
        if field not in metrics:
            errors.append("missing metric field: %s" % field)
            continue
        value = metrics[field]
        if isinstance(value, bool) or not isinstance(value, int):
            errors.append("%s must be an integer" % field)
        elif value < 0:
            errors.append("%s must be >= 0" % field)
    if errors:
        return {"valid": False, "pass": False, "errors": errors, "violations": violations}
    criteria = _metrics_schema()["pass_criteria"]
    for field, rule in criteria.items():
        value = metrics[field]
        if "equals" in rule and value != rule["equals"]:
            violations.append("%s=%s must equal %s" % (field, value, rule["equals"]))
        if "maximum" in rule and value > rule["maximum"]:
            violations.append("%s=%s exceeds max %s" % (field, value, rule["maximum"]))
        if "minimum" in rule and value < rule["minimum"]:
            violations.append("%s=%s is below min %s" % (field, value, rule["minimum"]))
    return {"valid": True, "pass": not violations, "errors": [], "violations": violations}


def build_dry_run(plan):
    steps = plan["fault_injection"]["steps"]
    seen_faults = []
    for step in steps:
        if step["fault_type"] not in seen_faults:
            seen_faults.append(step["fault_type"])
    return {
        "schema": DRY_RUN_SCHEMA,
        "issue": ISSUE,
        "mode": "dry_run",
        "network_used": False,
        "live_uat_claimed": False,
        "offline_only": True,
        "execution": "not_executed",
        "plan_schema": plan["schema"],
        "plan_sha256": plan_sha256(plan),
        "plan_valid": not validate_plan(plan),
        "validation_errors": validate_plan(plan),
        "selected_apps": list(plan["apps"]),
        "routing_summary": plan["routing"]["summary"],
        "routing_documents": plan["routing"]["documents"],
        "scenario_count": len(plan["scenario_matrix"]),
        "step_count": len(steps),
        "step_ids": [step["id"] for step in steps],
        "fault_types": seen_faults,
        "metrics_required": list(METRIC_FIELDS),
        "blockers": plan["blockers"],
        "deployment_mode": plan["routing"]["mode"],
        "cross_replica_multi_writer_claimed": False,
        "live_execution_status": plan["live_usage"]["live_execution_status"],
    }


def _parse_apps(value):
    apps = [item.strip() for item in value.split(",") if item.strip()]
    if not apps:
        raise ValueError("--apps must name at least one app")
    return apps


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--plan", action="store_true", help="emit deterministic plan JSON (default)")
    group.add_argument("--dry-run", action="store_true", help="emit offline dry-run summary JSON")
    group.add_argument("--validate-plan", metavar="FILE", help="validate a plan JSON file offline")
    group.add_argument("--validate-metrics", metavar="FILE", help="validate a metrics JSON file offline")
    parser.add_argument("--apps", default=",".join(APPS), help="comma-separated subset of sheet,docs,slides")
    parser.add_argument("--output", metavar="PATH", help="write JSON result to PATH instead of stdout")
    parser.add_argument("--require-pass", action="store_true", help="with --validate-metrics, fail on criterion violation")
    args = parser.parse_args(argv)
    exit_code = 0
    try:
        if args.validate_plan:
            plan = json.loads(Path(args.validate_plan).read_text(encoding="utf-8"))
            errors = validate_plan(plan)
            result = {"schema": "gb.uat.collab-two-replica.plan-validation.v1",
                      "valid": not errors, "errors": errors}
            exit_code = 0 if not errors else 1
        elif args.validate_metrics:
            metrics = json.loads(Path(args.validate_metrics).read_text(encoding="utf-8"))
            result = validate_metrics(metrics)
            result["schema"] = "gb.uat.collab-two-replica.metrics-validation.v1"
            exit_code = 0 if result["valid"] and (result["pass"] or not args.require_pass) else 1
        elif args.dry_run:
            plan = build_plan(_parse_apps(args.apps))
            errors = validate_plan(plan)
            if errors:
                raise ValueError("; ".join(errors))
            result = build_dry_run(plan)
        else:
            result = build_plan(_parse_apps(args.apps))
            errors = validate_plan(result)
            if errors:
                raise ValueError("; ".join(errors))
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print("ERROR: %s" % error, file=sys.stderr)
        return 2
    text = canonical_json(result)
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
