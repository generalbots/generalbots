#!/usr/bin/env python3
"""Support validator for the #4721 (Q05) office_release_gates.json contract.

Cargo-free and dependency-free; imported by
issue_4721_q05_release_gates_contract_offline.py.
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
POLICY_PATH = ROOT / "botserver/crates/botsecurity-core/src/office_release_gates.json"
GATE_SOURCE_PATH = ROOT / "botserver/crates/botsecurity-core/src/office_release_gates.rs"
DECISION_SOURCE_PATH = ROOT / "botserver/crates/botsecurity-core/src/office_release_gates_decision.rs"
ROLLOUT_SOURCE_PATH = ROOT / "botserver/crates/botsecurity-core/src/office_release_rollout.rs"
OUTCOME_JS_PATH = ROOT / "botui/ui/suite/js/office-save-outcome.js"
BOTBOOK_PATH = ROOT / "botbook/src/07-user-interface/apps/office-release.md"

FORMATS = ["docs", "sheets", "slides", "project"]
OPERATIONS = ["open", "edit", "save", "export", "undo"]
FLAG_PREFIX = "GB_OFFICE_RELEASE_"
MPP_CODE = "mpp_native_write_disabled"
DISABLED_CODE = "office_release_native_write_disabled"
ENABLED_NATIVE = ["docx", "xlsx", "pptx", "html", "xml", "csv", "json"]
DISABLED_NATIVE = {
    "mpp": MPP_CODE,
    "doc": DISABLED_CODE,
    "xls": DISABLED_CODE,
    "ppt": DISABLED_CODE,
}
ROOT_KEYS = {
    "version",
    "issue",
    "task",
    "fail_closed",
    "evidence",
    "mpp_native_write",
    "native_write",
    "legacy_policy",
    "rollback_policy",
    "formats",
    "operations",
    "capabilities",
}
TYPED_REFUSAL_CODES = [
    "office_release_rollback_active",
    "office_release_config_invalid",
    "office_release_policy_not_fail_closed",
    "office_release_feature_disabled",
    "office_release_disabled",
    "office_release_opt_in_missing",
    "office_release_opt_in_required",
    "office_release_tenant_required",
    "office_release_tenant_not_opted_in",
    "office_release_shadow_disabled",
    "office_release_shadow_read_only",
    "office_release_write_not_allowed",
    "office_release_unsupported",
    "office_release_legacy_unsupported",
    "office_release_unknown_format",
    "office_release_unknown_operation",
    "office_release_unknown_capability",
    "office_release_ambiguous_capability",
    "office_release_unknown_output",
    DISABLED_CODE,
    "office_release_output_format_mismatch",
    MPP_CODE,
]
FRONTEND_ONLY_CODES = {"office_release_write_not_allowed"}


def is_nonempty_str(value):
    return isinstance(value, str) and bool(value.strip())


def is_str_list(value, allow_empty=False):
    if not isinstance(value, list):
        return False
    if not allow_empty and not value:
        return False
    return all(is_nonempty_str(item) for item in value)


def rejection_schema_errors(errors, label, value, expected_keys):
    if not isinstance(value, dict):
        errors.append(f"{label} must be an object")
        return False
    keys = set(value)
    missing = sorted(expected_keys - keys)
    unexpected = sorted(keys - expected_keys)
    if missing:
        errors.append(f"{label} missing keys: {missing}")
    if unexpected:
        errors.append(f"{label} unexpected keys: {unexpected}")
    return not missing and not unexpected


def validate_policy(policy):
    errors = []
    if not isinstance(policy, dict):
        return ["policy root must be a JSON object"]
    keys = set(policy)
    missing = sorted(ROOT_KEYS - keys)
    unexpected = sorted(keys - ROOT_KEYS)
    if missing:
        errors.append(f"root missing keys: {missing}")
    if unexpected:
        errors.append(f"root unexpected keys: {unexpected}")
    if policy.get("version") != 1:
        errors.append("version must be 1")
    if policy.get("issue") != 4721:
        errors.append("issue must be 4721")
    if policy.get("task") != "Q05":
        errors.append("task must be Q05")
    if policy.get("fail_closed") is not True:
        errors.append("fail_closed must be true")

    evidence_keys = {"status", "live_proof", "tested_build", "known_limitations"}
    if rejection_schema_errors(errors, "evidence", policy.get("evidence"), evidence_keys):
        evidence = policy["evidence"]
        if evidence.get("status") != "contract-only":
            errors.append("evidence.status must stay contract-only")
        if evidence.get("live_proof") != "not-run":
            errors.append("evidence.live_proof must stay not-run (no fabricated live proof)")
        if "tested_build" not in evidence or evidence.get("tested_build") is not None:
            errors.append("evidence.tested_build must stay null (no fabricated tested build)")
        if not is_str_list(evidence.get("known_limitations")):
            errors.append("evidence.known_limitations must list non-empty limitation strings")

    mpp_keys = {"enabled", "code", "reason"}
    if rejection_schema_errors(errors, "mpp_native_write", policy.get("mpp_native_write"), mpp_keys):
        mpp_policy = policy["mpp_native_write"]
        if mpp_policy.get("enabled") is not False:
            errors.append("mpp_native_write.enabled must stay false")
        if mpp_policy.get("code") != MPP_CODE:
            errors.append(f"mpp_native_write.code must be {MPP_CODE}")
        reason = mpp_policy.get("reason")
        if not is_nonempty_str(reason) or "disabled" not in reason or "desktop round trip" not in reason:
            errors.append("mpp_native_write.reason must explain disabled desktop round trip")

    legacy_keys = {
        "preserved",
        "more_capable",
        "silent_fallback",
        "original_download_preserved",
        "draft_recovery_preserved",
    }
    if rejection_schema_errors(errors, "legacy_policy", policy.get("legacy_policy"), legacy_keys):
        expected = {
            "preserved": True,
            "more_capable": True,
            "silent_fallback": False,
            "original_download_preserved": True,
            "draft_recovery_preserved": True,
        }
        for key, value in expected.items():
            if policy["legacy_policy"].get(key) is not value:
                errors.append(f"legacy_policy.{key} must be {str(value).lower()}")

    rollback_keys = {
        "stops_new_writer_immediately",
        "original_download_preserved",
        "draft_recovery_preserved",
        "silent_fallback",
    }
    if rejection_schema_errors(errors, "rollback_policy", policy.get("rollback_policy"), rollback_keys):
        expected = {
            "stops_new_writer_immediately": True,
            "original_download_preserved": True,
            "draft_recovery_preserved": True,
            "silent_fallback": False,
        }
        for key, value in expected.items():
            if policy["rollback_policy"].get(key) is not value:
                errors.append(f"rollback_policy.{key} must be {str(value).lower()}")

    if policy.get("formats") != FORMATS:
        errors.append(f"formats must be {FORMATS}")
    if policy.get("operations") != OPERATIONS:
        errors.append(f"operations must be {OPERATIONS}")

    capabilities = policy.get("capabilities")
    if not isinstance(capabilities, list):
        errors.append("capabilities must be an array")
        capabilities = []
    if len(capabilities) != 20:
        errors.append(f"capabilities must contain 20 rows for 4 formats x 5 operations (got {len(capabilities)})")

    pairs = set()
    flags = set()
    for index, row in enumerate(capabilities):
        label = f"capabilities[{index}]"
        if not isinstance(row, dict):
            errors.append(f"{label} must be an object")
            continue
        row_keys = {"format", "operation", "renderer", "version", "legacy", "rust"}
        extra_keys = set(row) - row_keys
        if extra_keys - {"note"}:
            errors.append(f"{label} unexpected keys: {sorted(extra_keys - {'note'})}")
        missing_keys = sorted(row_keys - set(row))
        if missing_keys:
            errors.append(f"{label} missing keys: {missing_keys}")
            continue
        fmt = row.get("format")
        op = row.get("operation")
        if fmt not in FORMATS:
            errors.append(f"{label} unknown format {fmt!r}")
            continue
        if op not in OPERATIONS:
            errors.append(f"{label} unknown operation {op!r}")
            continue
        pair = (fmt, op)
        if pair in pairs:
            errors.append(f"{label} duplicate capability row {fmt}/{op}")
        pairs.add(pair)
        if not is_nonempty_str(row.get("renderer")):
            errors.append(f"{fmt}/{op} renderer must be a non-empty string")
        if not is_nonempty_str(row.get("version")):
            errors.append(f"{fmt}/{op} version must be a non-empty string")
        if "note" in row and not is_nonempty_str(row.get("note")):
            errors.append(f"{fmt}/{op} note must be a non-empty string when present")

        legacy_keys = {"route", "stage", "more_capable"}
        rust_keys = {
            "route",
            "stage",
            "wired",
            "route_status",
            "feature_flag",
            "opt_in_flag",
            "shadow_flag",
        }
        if not rejection_schema_errors(errors, f"{fmt}/{op} legacy", row.get("legacy"), legacy_keys):
            continue
        if not rejection_schema_errors(errors, f"{fmt}/{op} rust", row.get("rust"), rust_keys):
            continue
        legacy = row["legacy"]
        rust = row["rust"]
        legacy_stage = legacy.get("stage")
        if legacy_stage not in ("legacy_stable", "unsupported"):
            errors.append(f"{fmt}/{op} legacy.stage invalid: {legacy_stage!r}")
        if not isinstance(legacy.get("more_capable"), bool):
            errors.append(f"{fmt}/{op} legacy.more_capable must be boolean")
        if legacy_stage == "legacy_stable":
            if not is_nonempty_str(legacy.get("route")):
                errors.append(f"{fmt}/{op} legacy_stable row needs a non-empty legacy.route")
            if legacy.get("more_capable") is not True:
                errors.append(f"{fmt}/{op} legacy_stable row must keep more_capable true")
        elif legacy_stage == "unsupported":
            if legacy.get("route") is not None:
                errors.append(f"{fmt}/{op} unsupported legacy row must have null route")
            if legacy.get("more_capable") is not False:
                errors.append(f"{fmt}/{op} unsupported legacy row must set more_capable false")

        rust_stage = rust.get("stage")
        allowed_stages = ("stable", "opt_in_test_tenants", "shadow_read_only", "disabled", "unsupported")
        if rust_stage not in allowed_stages:
            errors.append(f"{fmt}/{op} rust.stage invalid: {rust_stage!r}")
        if rust_stage == "stable":
            errors.append(f"{fmt}/{op} must not claim stable Rust release")
        if rust_stage == "disabled":
            errors.append(f"{fmt}/{op} must use opt-in/shadow/unsupported instead of disabled")
        route = rust.get("route")
        if not is_nonempty_str(route) or not route.startswith(fmt):
            errors.append(f"{fmt}/{op} rust.route must start with {fmt!r}")
        feature_flag = rust.get("feature_flag")
        if not is_nonempty_str(feature_flag) or not feature_flag.startswith(FLAG_PREFIX):
            errors.append(f"{fmt}/{op} feature_flag must start with {FLAG_PREFIX}")
        for flag_name in ("feature_flag", "opt_in_flag", "shadow_flag"):
            flag = rust.get(flag_name)
            if flag is None:
                continue
            if not is_nonempty_str(flag) or not flag.startswith(FLAG_PREFIX):
                errors.append(f"{fmt}/{op} {flag_name} must start with {FLAG_PREFIX}")
            elif flag in flags:
                errors.append(f"{fmt}/{op} duplicate release flag {flag}")
            else:
                flags.add(flag)

        wired = rust.get("wired")
        expected_wired = fmt == "docs" and op == "save"
        if wired is not expected_wired:
            errors.append(f"only docs/save may be wired; {fmt}/{op} wired={wired!r}")
        if not isinstance(wired, bool):
            errors.append(f"{fmt}/{op} wired must be boolean")
        expected_status = "wired" if expected_wired else "contract_only_unwired"
        if rust.get("route_status") != expected_status:
            errors.append(f"{fmt}/{op} route_status must be {expected_status}")

        if op == "open":
            if rust_stage != "opt_in_test_tenants":
                errors.append(f"{fmt}/open rust.stage must be opt_in_test_tenants")
            if not is_nonempty_str(rust.get("opt_in_flag")):
                errors.append(f"{fmt}/open needs opt_in_flag")
            if rust.get("shadow_flag") is not None:
                errors.append(f"{fmt}/open shadow_flag must be null")
        elif fmt == "docs" and op == "save":
            if rust_stage != "opt_in_test_tenants":
                errors.append("docs/save rust.stage must be opt_in_test_tenants")
            if not is_nonempty_str(rust.get("opt_in_flag")):
                errors.append("docs/save needs opt_in_flag")
            if rust.get("shadow_flag") is not None:
                errors.append("docs/save shadow_flag must be null")
        elif fmt == "slides" and op == "undo":
            if legacy_stage != "unsupported" or rust_stage != "unsupported":
                errors.append("slides/undo must stay unsupported on both routes")
            if rust.get("opt_in_flag") is not None or rust.get("shadow_flag") is not None:
                errors.append("slides/undo must not declare opt-in or shadow flags")
        else:
            if rust_stage != "shadow_read_only":
                errors.append(f"{fmt}/{op} rust.stage must be shadow_read_only")
            if not is_nonempty_str(rust.get("shadow_flag")):
                errors.append(f"{fmt}/{op} needs shadow_flag")
            if rust.get("opt_in_flag") is not None:
                errors.append(f"{fmt}/{op} opt_in_flag must be null for shadow row")

    expected_pairs = {(fmt, op) for fmt in FORMATS for op in OPERATIONS}
    missing_pairs = sorted(expected_pairs - pairs)
    if missing_pairs:
        errors.append(f"missing capability pairs: {missing_pairs}")
    if len(pairs) != 20:
        errors.append(f"unique capability pairs must be 20 (got {len(pairs)})")

    native = policy.get("native_write")
    if not isinstance(native, dict):
        errors.append("native_write must be an object")
    else:
        expected_native = set(ENABLED_NATIVE) | set(DISABLED_NATIVE)
        if set(native) != expected_native:
            errors.append(
                f"native_write keys drifted: missing={sorted(expected_native - set(native))}, "
                f"unexpected={sorted(set(native) - expected_native)}"
            )
        native_keys = {
            "format",
            "product_format",
            "native_write",
            "enabled",
            "code",
            "reason",
            "extension",
            "content_type",
            "format_versions",
            "corpus_refs",
            "aliases",
        }
        for key in sorted(expected_native & set(native)):
            label = f"native_write.{key}"
            entry = native[key]
            if not rejection_schema_errors(errors, label, entry, native_keys):
                continue
            if entry.get("format") != key:
                errors.append(f"{label}.format must match key {key!r}")
            if entry.get("product_format") not in FORMATS:
                errors.append(f"{label}.product_format invalid: {entry.get('product_format')!r}")
            if not isinstance(entry.get("native_write"), bool) or not isinstance(entry.get("enabled"), bool):
                errors.append(f"{label} native_write/enabled must be booleans")
            elif entry.get("native_write") is not entry.get("enabled"):
                errors.append(f"{label} native_write and enabled must agree")
            if not is_nonempty_str(entry.get("extension")):
                errors.append(f"{label}.extension must be non-empty")
            if not is_nonempty_str(entry.get("content_type")):
                errors.append(f"{label}.content_type must be non-empty")
            if not is_str_list(entry.get("format_versions")):
                errors.append(f"{label}.format_versions must be non-empty strings")
            if not isinstance(entry.get("corpus_refs"), list) or not all(
                is_nonempty_str(item) for item in entry.get("corpus_refs", [])
            ):
                errors.append(f"{label}.corpus_refs must be a string list")
            if not isinstance(entry.get("aliases"), list) or not all(
                is_nonempty_str(item) for item in entry.get("aliases", [])
            ):
                errors.append(f"{label}.aliases must be a string list")
            if key in ENABLED_NATIVE:
                if entry.get("enabled") is not True or entry.get("native_write") is not True:
                    errors.append(f"{label} must stay enabled")
                if entry.get("code") is not None or entry.get("reason") is not None:
                    errors.append(f"{label} enabled output must not carry a refusal code/reason")
                if not entry.get("corpus_refs"):
                    errors.append(f"{label} enabled output needs corpus_refs")
            else:
                if entry.get("enabled") is not False or entry.get("native_write") is not False:
                    errors.append(f"{label} must stay disabled")
                expected_code = DISABLED_NATIVE[key]
                if entry.get("code") != expected_code:
                    errors.append(f"{label}.code must be typed refusal {expected_code} (got {entry.get('code')!r})")
                if not is_nonempty_str(entry.get("reason")):
                    errors.append(f"{label}.reason must explain the typed refusal")
        if isinstance(native.get("mpp"), dict) and isinstance(policy.get("mpp_native_write"), dict):
            if native["mpp"].get("enabled") is not policy["mpp_native_write"].get("enabled"):
                errors.append("native_write.mpp.enabled must match mpp_native_write.enabled")
            if native["mpp"].get("code") != policy["mpp_native_write"].get("code"):
                errors.append("native_write.mpp.code must match mpp_native_write.code")
    return errors


def parse_no_duplicate_keys(path):
    def hook(pairs):
        obj = {}
        for key, value in pairs:
            if key in obj:
                raise ValueError(f"duplicate JSON key {key!r} in {path}")
            obj[key] = value
        return obj

    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=hook)
