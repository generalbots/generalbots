#!/usr/bin/env python3
"""Deterministic sample-tenant fixture helper for #4792 C7 offline evidence.

Default mode is a network-free, secrets-free --plan/--dry-run manifest with the
sample-tenant scope, deterministic GB-COLLAB-* and office fixture row ids,
idempotent seed/rerun expectations, owner/branch isolation checks and the
post-run cleanup contract (404/list clean).

Live modes are explicit and loopback-only:
  --probe   read-only GET checks against the local API + owner-only cookie file
  --cleanup delete disposable fixtures (notes/drive files) and verify 404/list
Both require BOTSERVER_ENV in development/local/test and an http:// loopback
API base. Output never contains cookies, tokens, passwords or response bodies.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import os
import sys
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uat_sample_tenant_fixture_lib import (  # noqa: E402
    DEFAULT_TIMEOUT_S, DELETE_OK, MAX_CONFIG_BYTES, MAX_DISPOSABLES_BYTES,
    MAX_REQUESTS, MAX_TIMEOUT_S, MIN_TIMEOUT_S, FixtureError, LoopbackTransport,
    analyze_seed_state, assert_no_secrets, cleanup_disposables, compare_probe_runs,
    default_config, execute_probes, expected_rows, find_secret_leaks, load_baseline,
    load_config, load_cookie_header, load_disposables, validate_config,
    validate_disposables, validate_loopback_url,
)

SCHEMA = "gb-sample-tenant-fixture/v1"
ISSUE, CASE = 4792, "C7"
MARKER = "gb-sample"
NAMESPACE_OID = uuid.UUID("6ba7b812-9dad-11d1-80b4-00c04fd430c8")
SAMPLE_TENANT_ID = "70000000-0000-0000-0000-000000000001"
SAMPLE_ORG_ID = "70000000-0000-0000-0000-000000000002"
SAMPLE_BRANCH_ID = "70000000-0000-0000-0000-000000000003"
SAMPLE_BOT_ID = "70000000-0000-0000-0000-000000000004"
SAMPLE_USER_ID = "70000000-0000-0000-0000-000000000010"
OTHER_BRANCH_ID = "70000000-0000-0000-0000-000000000099"
COLLAB_IDS = (
    "GB-COLLAB-DOCS-001", "GB-COLLAB-SHEET-001", "GB-COLLAB-SLIDES-001",
    "GB-COLLAB-DRIVE-001", "GB-COLLAB-DRIVE-EDIT-001", "GB-COLLAB-CALENDAR-001",
    "GB-COLLAB-TASKS-001", "GB-COLLAB-NOTES-001", "GB-COLLAB-GOALS-001",
    "GB-COLLAB-MEET-001", "GB-COLLAB-MINUTES-001", "GB-COLLAB-P2P-001",
)
ROW_SPECS = (
    ("GB-COLLAB-DOCS-001", "docs", "office", "drive_files", "GB-COLLAB-DOCS-001", "file:/docs/GB-COLLAB-DOCS-001.md"),
    ("GB-COLLAB-DOCS-001", "docs", "office", "drive_shares", "collab-share-GB-COLLAB-DOCS-001", "share:write"),
    ("GB-COLLAB-SHEET-001", "sheet", "office", "drive_files", "GB-COLLAB-SHEET-001", "file:/sheets/GB-COLLAB-SHEET-001.xlsx"),
    ("GB-COLLAB-SHEET-001", "sheet", "office", "drive_shares", "collab-share-GB-COLLAB-SHEET-001", "share:write"),
    ("GB-COLLAB-SLIDES-001", "slides", "office", "drive_files", "GB-COLLAB-SLIDES-001", "file:/slides/GB-COLLAB-SLIDES-001.pptx"),
    ("GB-COLLAB-SLIDES-001", "slides", "office", "drive_shares", "collab-share-GB-COLLAB-SLIDES-001", "share:write"),
    ("GB-COLLAB-DRIVE-001", "drive", "office", "drive_files", "GB-COLLAB-DRIVE-001", "file:/drive/GB-COLLAB-DRIVE-001.txt"),
    ("GB-COLLAB-DRIVE-001", "drive", "office", "drive_shares", "collab-share-GB-COLLAB-DRIVE-001", "share:read"),
    ("GB-COLLAB-DRIVE-EDIT-001", "drive", "office", "drive_files", "GB-COLLAB-DRIVE-EDIT-001", "file:/drive/GB-COLLAB-DRIVE-EDIT-001.txt"),
    ("GB-COLLAB-DRIVE-EDIT-001", "drive", "office", "drive_shares", "collab-share-GB-COLLAB-DRIVE-EDIT-001", "share:write"),
    ("GB-COLLAB-CALENDAR-001", "calendar", "calendar", "calendar_events", "collab-event", "recurring:weekly:pending_attendee"),
    ("GB-COLLAB-CALENDAR-001", "calendar", "calendar", "calendar_event_attendees", "collab-attendee", "attendee:pending"),
    ("GB-COLLAB-CALENDAR-001", "calendar", "calendar", "calendar_event_reminders", "collab-reminder", "reminder:15m"),
    ("GB-COLLAB-CALENDAR-001", "calendar", "calendar", "calendar_shares", "collab-share", "share:write"),
    ("GB-COLLAB-TASKS-001", "tasks", "tasks", "tasks", "collab-task", "assignee:sample_user"),
    ("GB-COLLAB-NOTES-001", "notes", "notes", "app_notes", "collab-note", "owner:sample_user"),
    ("GB-COLLAB-GOALS-001", "goals", "goals", "okr_objectives", "collab-objective", "visibility:private"),
    ("GB-COLLAB-MEET-001", "meet", "meet", "meeting_rooms", "collab-room", "room:branch_scoped"),
    ("GB-COLLAB-MINUTES-001", "meet", "meet", "meet_minutes", "collab-minutes", "status:published"),
    ("GB-COLLAB-MINUTES-001", "meet", "meet", "minutes_actions", "collab-action", "status:open"),
)
OFFICE_SPECS = (
    ("docs-brief", "drive_files", "/docs/Sample Project Brief.md", "Sample Project Brief.md", "file"),
    ("sheet-tracker", "drive_files", "/sheets/Sample Tracker.xlsx", "Sample Tracker.xlsx", "file"),
    ("slides-recap", "drive_files", "/slides/Sample Recap.pptx", "Sample Recap.pptx", "file"),
    ("paper-note", "drive_files", "/papers/Sample Meeting Note.md", "Sample Meeting Note.md", "file"),
    ("drive-share", "drive_shares", "/docs/Sample Project Brief.md", "sample-colleague@example.com", "share:read"),
    ("drive-star", "drive_starred", "/docs/Sample Project Brief.md", "Sample Project Brief.md", "star"),
)
PROBES = (
    ("office-docs-files", "/api/files/list?path=/docs", ("GB-COLLAB-DOCS-001.md", "Sample Project Brief.md")),
    ("office-sheets-files", "/api/files/list?path=/sheets", ("GB-COLLAB-SHEET-001.xlsx", "Sample Tracker.xlsx")),
    ("office-slides-files", "/api/files/list?path=/slides", ("GB-COLLAB-SLIDES-001.pptx", "Sample Recap.pptx")),
    ("office-drive-files", "/api/files/list?path=/drive", ("GB-COLLAB-DRIVE-001.txt", "GB-COLLAB-DRIVE-EDIT-001.txt")),
    ("office-papers-files", "/api/files/list?path=/papers", ("Sample Meeting Note.md",)),
    ("collab-notes", "/api/notes", ("GB-COLLAB-NOTES-001",)),
    ("collab-goals", "/api/goals/objectives", ("GB-COLLAB-GOALS-001",)),
    ("collab-calendar", "/api/calendar/events", ("GB-COLLAB-CALENDAR-001",)),
    ("collab-tasks", "/api/tasks", ("GB-COLLAB-TASKS-001",)),
    ("collab-meet-rooms", "/api/meet/rooms", ("GB-COLLAB-MEET-001",)),
    ("collab-meet-minutes", "/api/meet/minutes/bot/" + SAMPLE_BOT_ID, ("GB-COLLAB-MINUTES-001",)),
)


def row_id(branch_id: str, module: str, key: str) -> str:
    return str(uuid.uuid5(NAMESPACE_OID, f"{MARKER}:{branch_id}:{module}:{key}"))


def run_id(branch_id: str) -> str:
    return str(uuid.uuid5(NAMESPACE_OID, f"{MARKER}:run:{branch_id}"))


def branch_suffix(branch_id: str) -> str:
    return branch_id.replace("-", "")[:8]


def collaborator_email(branch_id: str) -> str:
    return f"collab-{branch_id.replace('-', '')}@example.com"


def canonical_hash(value) -> str:
    text = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def build_fixtures(branch_id: str, owner_id: str) -> tuple[list[dict], list[dict]]:
    collab = []
    for fixture_id in COLLAB_IDS:
        rows = [{"module": module, "table": table, "key": key,
                 "row_id": row_id(branch_id, module, key), "note": note}
                for fid, _surface, module, table, key, note in ROW_SPECS if fid == fixture_id]
        surface = next((spec[1] for spec in ROW_SPECS if spec[0] == fixture_id), "canvas")
        collab.append({
            "id": fixture_id, "surface": surface,
            "kind": "client_created" if fixture_id == "GB-COLLAB-P2P-001" else "seeded",
            "branch_id": branch_id, "owner_id": owner_id, "rows": rows,
            "cleanup": "operator_created_canvas_delete_after_run" if fixture_id == "GB-COLLAB-P2P-001" else "seed_owned_by_sample_branch",
        })
    office = [{"id": f"office:{key}", "key": key, "module": "office", "table": table,
               "path": path, "name": name, "note": note, "branch_id": branch_id,
               "owner_id": owner_id, "row_id": row_id(branch_id, "office", key)}
              for key, table, path, name, note in OFFICE_SPECS]
    return collab, office


def build_probes() -> dict:
    return {"actor": "sample", "method": "GET", "auth": "owner_only_local_cookie",
            "requests": [{"id": pid, "method": "GET", "path": path, "expect_status": 200,
                          "expected": list(expected)} for pid, path, expected in PROBES]}


def build_isolation(scope: dict, collab: list[dict], office: list[dict]) -> dict:
    branch, other, owner = scope["branch_id"], OTHER_BRANCH_ID, scope["user_id"]
    rows = [row for fixture in collab for row in fixture["rows"]]
    rows += [{"row_id": item["row_id"]} for item in office]
    other_specs = (
        [("office", fixture_id) for fixture_id in COLLAB_IDS if fixture_id != "GB-COLLAB-P2P-001"]
        + [(item["module"], item["key"]) for item in office]
        + [("calendar", "collab-event"), ("calendar", "collab-attendee"),
           ("calendar", "collab-reminder"), ("calendar", "collab-share"),
           ("tasks", "collab-task"), ("notes", "collab-note"),
           ("goals", "collab-objective"), ("meet", "collab-room"),
           ("meet", "collab-minutes"), ("meet", "collab-action")]
    )
    other_ids = {row_id(other, module, key) for module, key in other_specs}
    own_ids = {row["row_id"] for row in rows}
    collisions = len(own_ids & other_ids)
    email, other_email = collaborator_email(branch), collaborator_email(other)
    checks = [
        {"id": "fixture_ids_unique", "passed": len({f["id"] for f in collab}) == len(COLLAB_IDS)},
        {"id": "row_ids_unique_in_branch", "passed": len(own_ids) == len(rows)},
        {"id": "row_ids_branch_scoped", "passed": collisions == 0},
        {"id": "owner_is_sample_user", "passed": all(f["owner_id"] == owner for f in collab)
         and all(item["owner_id"] == owner for item in office)},
        {"id": "branch_is_sample_branch", "passed": all(f["branch_id"] == branch for f in collab)
         and all(item["branch_id"] == branch for item in office)},
        {"id": "collaborator_email_branch_scoped", "passed": email != other_email
         and email == f"collab-{branch.replace('-', '')}@example.com"
         and email.endswith("@example.com")},
        {"id": "other_branch_scope_distinct", "passed": branch != other and owner != branch},
    ]
    return {"sample_branch_id": branch, "other_branch_id": other, "owner_id": owner,
            "collaborator_email": email, "other_collaborator_email": other_email,
            "cross_branch_collisions": collisions, "checks": checks}


def build_manifest(config: dict | None = None) -> dict:
    cfg = validate_config(config or {})
    scope = {"tenant_id": SAMPLE_TENANT_ID, "org_id": SAMPLE_ORG_ID, "branch_id": SAMPLE_BRANCH_ID,
             "bot_id": SAMPLE_BOT_ID, "user_id": SAMPLE_USER_ID,
             "branch_suffix": branch_suffix(SAMPLE_BRANCH_ID),
             "workspace_slug": "sample", "run_id": run_id(SAMPLE_BRANCH_ID)}
    collab, office = build_fixtures(scope["branch_id"], scope["user_id"])
    isolation = build_isolation(scope, collab, office)
    if not all(check["passed"] for check in isolation["checks"]):
        raise FixtureError("deterministic isolation checks failed")
    row_count = sum(len(item["rows"]) for item in collab) + len(office)
    commands = [
        {"step": "preview", "command": f"botserver sampledata preview --branch {scope['branch_id']}",
         "expect": {"exit_code": 0, "branch": scope["branch_id"]}},
        {"step": "enable_first", "command": f"botserver sampledata enable --branch {scope['branch_id']} --yes --overlay all",
         "expect": {"exit_code": 0, "seeded_rows": row_count}},
        {"step": "enable_rerun", "command": f"botserver sampledata enable --branch {scope['branch_id']} --yes --overlay all",
         "expect": {"exit_code": 0, "inserted_rows": 0}},
        {"step": "status", "command": f"botserver sampledata status --branch {scope['branch_id']}",
         "expect": {"exit_code": 0, "duplicates": 0}},
    ]
    manifest = {
        "schema": SCHEMA, "issue": ISSUE, "case": CASE, "kind": "sample-tenant-fixture-plan",
        "live_uat_claimed": False, "mode": "dry-run", "network_used": False,
        "scope": scope, "fixtures": collab, "office_fixtures": office,
        "fixture_catalog_hash": canonical_hash({"collab": collab, "office": office}),
        "seed_plan": {"marker": MARKER, "run_id": scope["run_id"], "expected_rows": row_count,
                      "idempotent_rule": "ON CONFLICT (id) DO NOTHING; rerun inserts 0 rows",
                      "commands": commands},
        "isolation": isolation, "probes": build_probes(),
        "idempotence": {"compare": "probe baseline vs rerun probe counts per expected token",
                        "pass_rule": "no added, removed, changed or duplicated fixture tokens",
                        "expected_rows": row_count},
        "cleanup": {"disposables_schema": "gb-sample-disposables/v1",
                    "delete_status_ok": list(DELETE_OK),
                    "post_delete_metadata_status": 404, "list_must_be_clean": True,
                    "notes_list_path": "/api/notes", "drive_delete_path": "/api/files/delete",
                    "drive_metadata_path": "/api/files/metadata",
                    "drive_list_path": "/api/files/list",
                    "p2p_fixture_cleanup_required": "GB-COLLAB-P2P-001"},
        "provisioning": {"api_base": cfg["api_base"], "max_requests": cfg["max_requests"],
                         "timeout_s": cfg["timeout_s"], "plan": [step["step"] for step in commands]},
    }
    assert_no_secrets(manifest, "manifest")
    return manifest


def render_manifest(manifest: dict) -> str:
    assert_no_secrets(manifest, "manifest")
    return json.dumps(manifest, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def _live_transport(args, config: dict):
    if os.environ.get("BOTSERVER_ENV", "development") not in {"development", "local", "test"}:
        raise FixtureError("live modes are restricted to development/local/test environments")
    api_base = args.api_base or config["api_base"]
    if not api_base:
        raise FixtureError("live mode requires --api-base or config.api_base on loopback")
    if args.cookie_dir and args.cookie_file:
        raise FixtureError("use either --cookie-file or --cookie-dir, not both")
    if args.cookie_file:
        cookie_path = Path(args.cookie_file)
    elif args.cookie_dir:
        root = Path(args.cookie_dir)
        if not root.is_dir():
            raise FixtureError("cookie_dir must be a directory of local UAT browser profiles")
        cookie_path = root / (args.actor or "sample") / "Cookies.json"
        if not cookie_path.exists():
            raise FixtureError(f"cookie_dir is missing Cookies.json for actor {args.actor}")
    else:
        raise FixtureError("live mode requires --cookie-file or --cookie-dir with owner-only cookies")
    return LoopbackTransport(api_base, load_cookie_header(cookie_path), config["timeout_s"], config["max_requests"])


def _parse_args(argv=None):
    parser = argparse.ArgumentParser(description="Deterministic #4792 C7 sample-tenant fixture helper")
    parser.add_argument("--plan", action="store_true", help="emit the network-free dry-run plan (default)")
    parser.add_argument("--dry-run", action="store_true", help="emit the network-free dry-run plan (default)")
    parser.add_argument("--probe", action="store_true", help="read-only loopback API fixture presence probe")
    parser.add_argument("--baseline", help="previous --probe output JSON to verify idempotent rerun")
    parser.add_argument("--cleanup", action="store_true", help="delete disposable fixtures and verify 404/list clean")
    parser.add_argument("--disposables", help="secrets-free JSON list of disposable notes/drive files")
    parser.add_argument("--config", help="bounded secrets-free JSON config")
    parser.add_argument("--api-base", help="explicit loopback local API base")
    parser.add_argument("--cookie-file", help="owner-only local UAT browser cookie JSON")
    parser.add_argument("--cookie-dir", help="directory of owner-only local UAT profiles with <actor>/Cookies.json")
    parser.add_argument("--actor", default="sample", help="cookie_dir profile name (default: sample)")
    parser.add_argument("--output", default="-", help="manifest output path, or - for stdout")
    return parser.parse_args(argv)


def main(argv=None) -> int:
    args = _parse_args(argv)
    try:
        modes = sum(bool(flag) for flag in (args.plan, args.dry_run, args.probe, args.cleanup))
        if modes > 1:
            raise FixtureError("choose only one of --plan/--dry-run, --probe or --cleanup")
        if args.baseline and not args.probe:
            raise FixtureError("--baseline is only valid with --probe")
        if args.disposables and not args.cleanup:
            raise FixtureError("--disposables is only valid with --cleanup")
        if args.cleanup and args.baseline:
            raise FixtureError("--cleanup cannot be combined with --baseline")
        config = load_config(args.config)
        if args.api_base is not None:
            config["api_base"] = validate_loopback_url(args.api_base)
        config = validate_config(config)
        manifest = build_manifest(config)
        output_rc = 0
        if args.probe or args.cleanup:
            transport = _live_transport(args, config)
            manifest["mode"] = "probe" if args.probe else "cleanup"
            manifest["network_used"] = True
            if args.probe:
                observed = execute_probes(manifest, transport)
                rerun = compare_probe_runs(manifest, load_baseline(args.baseline), observed) if args.baseline else None
                manifest["observed"] = observed
                manifest["rerun"] = rerun
                manifest["live_uat_claimed"] = bool(observed["passed"] and (rerun is None or rerun["passed"]))
            else:
                if not args.disposables:
                    raise FixtureError("--cleanup requires --disposables")
                disposables = load_disposables(args.disposables)
                result = cleanup_disposables(manifest, transport, disposables)
                manifest["cleanup_result"] = result
                manifest["requests"] = transport.requests
                manifest["live_uat_claimed"] = bool(result["verified"])
                output_rc = 0 if result["verified"] else 1
        rendered = render_manifest(manifest)
        if args.output == "-":
            sys.stdout.write(rendered)
        else:
            Path(args.output).write_text(rendered, encoding="utf-8")
        return output_rc
    except FixtureError as error:
        sys.stderr.write(f"uat_sample_tenant_fixture: {error}\n")
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
