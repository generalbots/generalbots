"""Deterministic #4752 Mail wave4 retest plan, dry-run and validator."""
from __future__ import annotations

import hashlib
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uat_mail_wave4_lib import (  # noqa: E402
    ISSUE, assert_no_secrets, canonical_json, find_secret_leaks, validate_live_config,
)
from uat_mail_wave4_steps import (  # noqa: E402
    DELETE_CONTRACT, EVIDENCE_DIR, FIXTURE_EXPECTED, PRIMARY_CONTRACT, ROUTE,
    SIGNATURE_DEFAULT_CONTRACT, WAVE3_DIR, build_steps,
)

SCHEMA = "gb.uat.mail-wave4.plan.v1"
DRY_RUN_SCHEMA = "gb.uat.mail-wave4.dry-run.v1"
TOPICS = (
    "preflight_identity_and_pool",
    "fixture_seed_auth_idempotency",
    "fixture_primary_account",
    "signature_default",
    "mail_list_folders_read_search",
    "mail_compose_draft_send",
    "mail_reply_all_forward_send",
    "mail_labels",
    "mail_rules",
    "mail_signatures",
    "bulk_checkbox_select_action_delete",
    "delete_twice_404",
    "content_after_delete_404",
    "foreign_isolation",
    "offline_unreachable_metadata",
    "cleanup_rows_and_primary",
    "own_tab_close",
)
def build_plan():
    steps = build_steps()
    coverage = {topic: sorted(s["id"] for s in steps if topic in s["topics"]) for topic in TOPICS}
    return {
        "schema": SCHEMA,
        "issue": ISSUE,
        "kind": "mail-wave4-retest-plan",
        "title": "Mail wave4 live retest plan (browser + API)",
        "offline_only": True,
        "live_uat_claimed": False,
        "browser_uat_claimed": False,
        "api_live_executed": False,
        "network_used": False,
        "deterministic": True,
        "seed": ISSUE,
        "wave3_evidence_dir": WAVE3_DIR,
        "evidence_dir": EVIDENCE_DIR,
        "wave3_blockers": [
            "UI bulk checkbox selection stayed 0 and hid the action bar",
            "second DELETE /api/ui/email/:id/delete returned 200 instead of 404",
            "GET /api/ui/email/content/:id after delete returned 500 instead of 404",
            "GET /api/email/signatures/default returned 404 while list showed a default",
            "fixture seed demoted the owner real primary mailbox",
        ],
        "browser_contract": {
            "driver": "python-cdp",
            "browser": "chromium",
            "forbidden_automation": ["playwright", "puppeteer", "selenium"],
            "shared_pool_owner": "rodriguez",
            "pool": "existing shared headless single-process Chromium",
            "default_context_only": True,
            "lp_default_context": "1",
            "loopback_cdp_only": True,
            "cdp_url_default": "ws://127.0.0.1:9222/",
            "own_target_only": True,
            "own_target_per_step": True,
            "close_own_target": True,
            "never_close_shared_browser": True,
            "never_navigate_or_close_foreign_target": True,
            "one_short_action_per_script": True,
            "route": ROUTE,
            "screenshot_dir": EVIDENCE_DIR + "screenshots/",
            "raw_dir": EVIDENCE_DIR + "raw/",
            "tab_lifecycle": [
                "connect to existing loopback shared Chromium with LP_DEFAULT_CONTEXT=1",
                "create one own target in the default context and record its targetId",
                "run one short Python CDP action per script, print state, stop",
                "close only the recorded own targetId via browser-level Target.closeTarget",
                "never close the Chromium process or another lane's target",
            ],
        },
        "config_contract": {
            "loopback_hosts": ["localhost", "127.0.0.1", "::1"],
            "scheme": "http",
            "explicit_port_required": True,
            "userinfo_in_url_forbidden": True,
            "query_fragment_path_forbidden": True,
            "default_api_base": "http://127.0.0.1:3000",
            "cdp_url_default": "ws://127.0.0.1:9222/",
            "session_file": "owner-only JSON cookie list outside repository (mode 0600; value never printed)",
            "session_file_mode": "0600",
            "session_domain_scope": "localhost or 127.0.0.1",
            "redaction_guard": {
                "description": "output never carries session header values, private keys, bearer strings, URL userinfo or raw response bodies",
                "applies_to": ["plan", "dry_run", "live_api_report"],
            },
        },
        "fixture": {
            "endpoint": "/api/ui/email/fixture",
            "method": "POST",
            "unauth_status": 401,
            "authed_status": 200,
            "expected": dict(FIXTURE_EXPECTED),
            "idempotency": "same-locale rerun created=0 with identical account/message/draft/label/rule/signature ids",
            "locale_parity": "pt-BR seed created=0 localized copy with stable ids; return to en restores English copy",
            "primary_account": dict(PRIMARY_CONTRACT),
        },
        "signature_default": dict(SIGNATURE_DEFAULT_CONTRACT),
        "delete_contract": dict(DELETE_CONTRACT),
        "topic_order": list(TOPICS),
        "topic_coverage": coverage,
        "steps": steps,
        "cleanup": {
            "scope": "only fixture/synthetic rows owned by this run",
            "messages": "delete every message in fixture account across all folders including trash",
            "metadata": ["fixture/UAT draft", "fixture/UAT labels", "fixture/UAT rules", "fixture/UAT signatures", "Work/Finance/UAT folders"],
            "account": "DELETE fixture account; preserve active real accounts and restore/preserve active real primary",
            "browser": "close only own recorded targetId; never close shared Chromium process",
            "final_assertions": ["fixture rows zero", "labels/rules/signatures empty or fixture absent", "custom folders gone",
                                 "queue empty", "real primary active", "own target closed"],
        },
        "live_usage": {
            "offline_plan": "python3 scripts/uat_mail_wave4.py --plan",
            "dry_run": "python3 scripts/uat_mail_wave4.py --dry-run",
            "validate_plan": "python3 scripts/uat_mail_wave4.py --validate-plan <plan.json>",
            "python_tests": "python3 scripts/tests/test_uat_mail_wave4.py",
            "node_contract": "node scripts/tests/issue_4752_mail_wave4_offline.js",
            "live_api": "python3 scripts/uat_mail_wave4.py --live-api --base-url http://127.0.0.1:3000 --session-file <owner-only-session.json> --output ~/.cache/vibe/opencode/uat_parallel/4752/verify_wave4/live_api.json",
            "live_browser": "live lane executes W4 browser steps one short Python CDP action at a time on its own target using the rodriguez shared pool and writes raw/screenshot evidence",
            "live_api_scope": "loopback API subset runs W4-01,03-11,13-16,18-21,25-27; browser-only steps remain for the live CDP lane",
            "live_claim": "plan and dry-run never claim live or browser UAT; live-api report never claims browser UAT",
        },
        "preconditions": [
            "local stack running on loopback and Mail feature enabled",
            "owner-only loopback session file outside repository for live-api",
            "existing rodriguez shared Chromium on loopback with default context for browser lane",
            "authorized local fixtures only; no external delivery or production account changes",
        ],
        "residuals": [
            "live browser execution of W4-02,08-14,16-19,22-23,28 is not performed by the offline lane",
            "foreign user isolation W4-22 needs a second authorized local session",
            "full browser UI bulk selection/delete PASS requires live Chromium evidence",
        ],
    }


def plan_sha256(plan) -> str:
    return hashlib.sha256(canonical_json(plan).encode("utf-8")).hexdigest()


def build_dry_run(plan=None):
    plan = plan or build_plan()
    return {
        "schema": DRY_RUN_SCHEMA,
        "issue": ISSUE,
        "mode": "dry_run",
        "execution": "not_executed",
        "offline_only": True,
        "live_uat_claimed": False,
        "browser_uat_claimed": False,
        "api_live_executed": False,
        "network_used": False,
        "deterministic": True,
        "plan_schema": SCHEMA,
        "plan_sha256": plan_sha256(plan),
        "plan_valid": not validate_plan(plan),
        "step_count": len(plan["steps"]),
        "steps": plan["steps"],
        "cleanup": plan["cleanup"],
        "live_usage": plan["live_usage"],
        "note": "Offline dry-run orders wave4 browser+API steps; NOT_RUN is not a verdict and this output is not live UAT evidence.",
    }


def validate_plan(plan) -> list[str]:
    errors: list[str] = []
    if not isinstance(plan, dict):
        return ["plan must be a JSON object"]
    if plan.get("schema") != SCHEMA:
        errors.append(f"plan schema must be {SCHEMA}")
    if plan.get("issue") != ISSUE:
        errors.append(f"plan issue must be {ISSUE}")
    if plan.get("offline_only") is not True or plan.get("network_used") is not False:
        errors.append("plan must be offline-only with network_used false")
    if plan.get("live_uat_claimed") is not False or plan.get("browser_uat_claimed") is not False:
        errors.append("plan must not claim live or browser UAT")
    leaks = find_secret_leaks(plan)
    if leaks:
        errors.append(f"plan contains forbidden data: {leaks[0]}")
    try:
        assert_no_secrets(plan, "plan")
    except Exception as error:  # noqa: BLE001
        if str(error) not in " ".join(errors):
            errors.append(str(error))
    if canonical_json(plan) != canonical_json(build_plan()):
        errors.append("plan does not match the deterministic #4752 wave4 contract")
    steps = plan.get("steps")
    if not isinstance(steps, list) or not steps:
        errors.append("plan must list ordered steps")
        return errors
    ids = [s.get("id") for s in steps if isinstance(s, dict)]
    if len(ids) != len(set(ids)):
        errors.append("step ids must be unique")
    if [s.get("order") for s in steps] != list(range(1, len(steps) + 1)):
        errors.append("step order must be contiguous from 1")
    coverage = plan.get("topic_coverage", {})
    for topic in TOPICS:
        if not coverage.get(topic):
            errors.append(f"topic {topic} has no step coverage")
    try:
        validate_live_config(plan["config_contract"]["default_api_base"],
                             plan["config_contract"]["cdp_url_default"])
    except Exception as error:  # noqa: BLE001
        errors.append(f"loopback config invalid: {error}")
    return errors
