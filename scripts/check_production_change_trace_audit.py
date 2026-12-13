#!/usr/bin/env python3
"""Offline audit of the production change trace request -> deploy -> rollback (#3588).

Reads the repository only: no server, no Vibe VM, no browser, no network. It
asserts that every production change can be reconstructed from committed code:
the deploy request records its revision and environment, a deploy writes that
provenance into the deployment history, and both rollback paths (the
`publish/rollback` tool and the HTTP route) validate a recorded deploy and
append a rollback entry naming it. It also proves the existing version/deploy
APIs those records rely on (the `ops_deploy_markers` boot marker and the
`publish/history` deployment list) are still wired.

The audit cannot prove a real deploy/rollback against a live VM; that is
reported as an explicit GAP and never as a PASS.

Usage:
    python3 scripts/check_production_change_trace_audit.py [ROOT]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]

VIBE = "botserver/crates/botvibe/src"
TRACE = f"{VIBE}/change_trace.rs"
ENTRY = f"{VIBE}/publish/publish_entry.rs"
FLOW = f"{VIBE}/publish/publish_flow.rs"
DEPLOYMENTS = f"{VIBE}/projects/deployments.rs"
OPS_TOOLS = f"{VIBE}/ops_tools/mod.rs"
OPS_API = f"{VIBE}/ops_api.rs"
OPS_METRICS = "botserver/crates/botanalytics/src/ops_metrics.rs"
RUNBOOK = "botbook/src/10-configuration-deployment/operations/runbook-deploy-rollback.md"


def require(condition: bool, assertion: str, detail: str) -> None:
    if not condition:
        raise AssertionError(f"{assertion}: {detail}")


def source(rel: str) -> str:
    path = ROOT / rel
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        raise AssertionError(f"source-readable: cannot read {rel}: {exc}") from exc


def line_of(text: str, pattern: str) -> int:
    for number, line in enumerate(text.splitlines(), 1):
        if re.search(pattern, line):
            return number
    return 0


def locs(text: str, pattern: str) -> list[int]:
    return [n for n, line in enumerate(text.splitlines(), 1) if re.search(pattern, line)]


def check_request_provenance() -> str:
    """A deploy request records the revision, requested env and approval."""
    assertion = "deploy-request-provenance"
    entry = source(ENTRY)
    flow = source(FLOW)
    require(
        line_of(entry, r'"deploy_rev":\s*shipped_rev') > 0,
        assertion,
        f"{ENTRY} does not write the resolved deploy revision into history",
    )
    require(
        line_of(entry, r'"approved":\s*approved') > 0,
        assertion,
        f"{ENTRY} does not record whether production was approved",
    )
    require(
        line_of(entry, r'"requested_env":\s*env\.clone\(\)') > 0
        and line_of(entry, r'"approved":\s*approved') > 0,
        assertion,
        f"{ENTRY} does not write requested_env/approval into history",
    )
    require(
        line_of(entry, r"deploy_revision\(&project,\s*deploy_rev\.as_deref\(\)\)") > 0,
        assertion,
        f"{ENTRY} no longer resolves the requested revision via the deploy-source API",
    )
    require(
        line_of(flow, r'"deploy_rev":\s*deploy_rev\.clone\(\)\.unwrap_or_default\(\)') > 0
        and line_of(flow, r'"requested_env":\s*env') > 0
        and line_of(flow, r'"approved":\s*approved') > 0,
        assertion,
        f"{FLOW} (site/promote path) does not record request provenance",
    )
    return (
        f"{ENTRY}:{line_of(entry, r'deploy_revision\(')} revision resolve -> "
        f":{line_of(entry, r'\"deploy_rev\"')} history; "
        f"{FLOW}:{line_of(flow, r'\"deploy_rev\"')} site history"
    )


def check_trace_validator() -> str:
    """The trace validator is pure and rejects the broken-chain cases."""
    assertion = "trace-validator-rules"
    text = source(TRACE)
    for code in (
        "missing_deploy_rev",
        "missing_requested_env",
        "production_not_approved",
        "missing_rollback_of",
        "rollback_target_missing",
        "rollback_target_not_deploy",
        "history_out_of_order",
    ):
        require(
            line_of(text, rf'"{code}"') > 0,
            assertion,
            f"validator does not report {code}",
        )
    validate = line_of(text, r"pub fn validate_trace\(")
    target = line_of(text, r"pub fn validate_rollback_target\(")
    record = line_of(text, r"pub fn rollback_record\(")
    require(
        validate > 0 and target > 0 and record > 0,
        assertion,
        "validate_trace / validate_rollback_target / rollback_record missing",
    )
    require(
        line_of(text, r'"rollback_of":\s*text\(target, "at"\)') > 0,
        assertion,
        "rollback_record does not name the deploy it reverses",
    )
    return (
        f"change_trace.rs:{validate} validate_trace, :{target} target gate, "
        f":{record} rollback record with rollback_of"
    )


def check_tool_rollback_path() -> str:
    """publish/rollback validates the target, redeploys, then records."""
    assertion = "tool-rollback-provenance"
    text = source(OPS_TOOLS)
    list_at = text.find("async fn do_rollback")
    require(list_at >= 0, assertion, "do_rollback not found")
    body = text[list_at:]
    gate = line_of(body, r"change_trace::validate_rollback_target\(target, &env\)")
    publish = line_of(body, r"crate::publish::do_publish\(")
    revision = line_of(body, r'"deploy_rev":\s*target\.get\("deploy_rev"\)')
    record = line_of(body, r"change_trace::rollback_record\(&env, target, index\)")
    append = line_of(body, r"append_deployment\(pid, &note\)")
    require(
        0 < gate < revision < publish < record < append,
        assertion,
        "rollback order must be gate -> recorded revision -> redeploy -> record -> append "
        f"(got {gate}/{revision}/{publish}/{record}/{append})",
    )
    require(
        line_of(body, r"PUBLISH_PRODUCTION_STAMP") > 0,
        assertion,
        "the tool rollback does not stamp production approval on the redeploy",
    )
    history = source(OPS_TOOLS)
    require(
        line_of(history, r"change_trace::validate_trace\(&rows\)") > 0,
        assertion,
        "publish/history does not expose the provenance report",
    )
    base = text.count("\n", 0, list_at) + 1
    return (
        f"ops_tools/mod.rs:{base + gate - 1} target gate -> :{base + publish - 1} redeploy "
        f"(rev at :{base + revision - 1}) -> :{base + record - 1} record "
        f"-> :{base + append - 1} append"
    )


def check_http_rollback_path() -> str:
    """The HTTP route gates by admin, filters production, and records too."""
    assertion = "http-rollback-provenance"
    text = source(OPS_API)
    route = line_of(text, r'"/api/vibe/projects/:project_id/deployments/:index/rollback"')
    require(route > 0, assertion, "rollback route is not registered")
    start = text.find("async fn rollback(")
    require(start >= 0, assertion, "rollback handler not found")
    body = text[start:]
    base = text.count("\n", 0, start) + 1
    admin = line_of(body, r"ProjectRole::Admin")
    production = line_of(body, r'list_deployments\(pid, Some\("production"\)\)')
    gate = line_of(body, r"change_trace::validate_rollback_target\(&target, \"production\"\)")
    publish = line_of(body, r"crate::publish::do_publish\(args")
    record = line_of(body, r"change_trace::rollback_record\(\"production\", &target, idx\)")
    append = line_of(body, r"append_deployment\(pid, &note\)")
    require(
        admin > 0 and 0 < production < gate < publish < record < append,
        assertion,
        "HTTP rollback must be admin-gated, production-scoped, validated, redeployed and recorded "
        f"(admin={admin}, production={production}, gate={gate}, publish={publish}, record={record}, append={append})",
    )
    history = line_of(text, r"change_trace::validate_trace\(&rows\)")
    require(history > 0, assertion, "deployment history response omits the provenance report")
    base = text.count("\n", 0, start) + 1
    return (
        f"ops_api.rs:{route} route, :{base + admin - 1} admin, :{base + production - 1} "
        f"production scope, :{base + gate - 1} gate, :{base + record - 1} recorded rollback"
    )


def check_deploy_and_version_apis() -> str:
    """The records ride existing deploy/version APIs, not a parallel store."""
    assertion = "existing-deploy-version-apis"
    registry = source(DEPLOYMENTS)
    require(
        line_of(registry, r"pub fn append_deployment\(") > 0
        and line_of(registry, r"pub fn list_deployments\(") > 0,
        assertion,
        "deployment history API missing from ProjectRegistry",
    )
    require(
        line_of(registry, r"rows\.sort_by\(\|a, b\| deploy_at\(b\)\.cmp\(deploy_at\(a\)\)\)") > 0,
        assertion,
        "list_deployments no longer returns newest first (trace order contract)",
    )
    metrics = source(OPS_METRICS)
    marker = line_of(metrics, r"INSERT INTO ops_deploy_markers \(version, commit_hash, build_date\)")
    build = line_of(metrics, r"pub fn build_version\(\)")
    require(
        marker > 0 and build > 0,
        assertion,
        "the boot deploy marker / build version API is missing",
    )
    runbook = source(RUNBOOK)
    require(
        "ops_deploy_markers" in runbook and "Rollback of the rollback" in runbook,
        assertion,
        "the deploy/rollback runbook no longer documents the version markers",
    )
    return (
        f"projects/deployments.rs:{line_of(registry, r'pub fn append_deployment\(')} append / "
        f":{line_of(registry, r'pub fn list_deployments\(')} list; "
        f"ops_metrics.rs:{marker} marker, :{build} build_version"
    )


def gap_live_trace() -> str:
    """What only a live project can prove."""
    entry = source(ENTRY)
    api = source(OPS_API)
    return (
        "A real request->deploy->rollback across the deployment API needs a live "
        "Vibe project and VM: "
        f"{ENTRY}:{line_of(entry, r'/api/deployment/deploy')} posts to the deployment API, "
        f"{OPS_API}:{line_of(api, r'validate_rollback_target')} then redeploys. "
        "This audit proves the committed chain and its gates, not the live run "
        "(GAP: live deploy/rollback UAT + ops_deploy_markers row)."
    )


def main() -> int:
    checks = (
        ("deploy-request-provenance", check_request_provenance),
        ("trace-validator-rules", check_trace_validator),
        ("tool-rollback-provenance", check_tool_rollback_path),
        ("http-rollback-provenance", check_http_rollback_path),
        ("existing-deploy-version-apis", check_deploy_and_version_apis),
    )
    failures: list[str] = []
    for name, check in checks:
        try:
            detail = check()
        except AssertionError as exc:
            failures.append(str(exc))
            print(f"[FAIL] {exc}")
        else:
            print(f"[PASS] {name} — {detail}")
    print(f"[GAP ] live-request-deploy-rollback — {gap_live_trace()}")
    if failures:
        print(f"RESULT: FAIL ({len(failures)} violated assertion(s))")
        return 1
    print(
        f"RESULT: PASS ({len(checks)}/{len(checks)} assertions) — 1 documented GAP, "
        "no live VM or browser evidence claimed"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
