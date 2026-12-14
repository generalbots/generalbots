#!/usr/bin/env python3
"""Offline audit of record retention and disposal across record families (#3589).

Reads the repository only: no database, no filesystem deletion, no server and
no browser. A Vibe project owns three record families that must expire together:

* primary  — `vm_backups` rows;
* copies   — exported `{tag}-{env}.tar.gz` files;
* derived  — `vibe_projects.payload.deployments` history (plus project runs).

The audit asserts that each family has a bounded policy, that pruning removes
the copy and the primary row (not just one of them), that deleting a project
disposes of its backups and derived history, and that exported copies stay
owner-only. A real disk/database disposal still needs a live host, so that is
an explicit GAP.

Usage:
    python3 scripts/check_record_retention_audit.py [ROOT]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]

VIBE = "botserver/crates/botvibe/src"
BACKUPS = f"{VIBE}/backups.rs"
BACKUP_RETENTION = f"{VIBE}/backups/retention.rs"
BACKUP_PERMISSIONS = f"{VIBE}/backups/permissions.rs"
RETENTION = f"{VIBE}/retention.rs"
REGISTRY = f"{VIBE}/projects/registry.rs"
DEPLOYMENTS = f"{VIBE}/projects/deployments.rs"
EVICTION = f"{VIBE}/eviction.rs"
RUN_STORE = f"{VIBE}/run_store.rs"
VM_LINUX = f"{VIBE}/vm_incus/linux.rs"
MAIN_BODY = "botserver/src/main_body.rs"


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


def check_backup_policy() -> str:
    """Backups have a count cap and an age cap, both code constants."""
    assertion = "backup-retention-policy"
    text = source(BACKUP_RETENTION)
    count = line_of(text, r"pub\(crate\) const DEFAULT_KEEP_COUNT: usize = (\d+);")
    age = line_of(text, r"pub\(crate\) const DEFAULT_MAX_AGE_DAYS: i64 = (\d+);")
    selector = line_of(text, r"pub\(crate\) fn select_prunable\(")
    beyond = line_of(text, r"let beyond_count = \*rank >= max_count;")
    too_old = line_of(text, r"let too_old = max_age_days > 0 &&")
    require(
        count > 0 and age > 0 and selector > 0 and beyond > 0 and too_old > 0,
        assertion,
        "count/age caps or the pure selector are missing",
    )
    require(
        "DEFAULT_KEEP_COUNT > 0" not in text,
        assertion,
        "the count cap is documented as unbounded",
    )
    return (
        f"backups/retention.rs:{count} count cap, :{age} age cap, "
        f":{selector} selector (count at :{beyond}, age at :{too_old})"
    )


def check_copy_and_row_disposal() -> str:
    """Pruning removes the exported tarball AND the primary row."""
    assertion = "copy-and-primary-disposal"
    text = source(BACKUP_RETENTION)
    remove_copy = line_of(text, r"std::fs::remove_file\(&tarball\)")
    delete_row = line_of(text, r'"DELETE FROM vm_backups WHERE id = \$1"')
    apply = line_of(text, r"pub fn apply_retention\(")
    snapshot = line_of(text, r"linux_snapshot_delete\(&record\.container_name, &record\.tag\)")
    require(
        apply > 0 and 0 < snapshot < remove_copy < delete_row,
        assertion,
        "retention must remove the Incus snapshot, the tarball and then the row "
        f"(apply={apply}, snapshot={snapshot}, copy={remove_copy}, row={delete_row})",
    )
    backups = source(BACKUPS)
    exported = line_of(backups, r"pub fn export_snapshot\(")
    call = line_of(backups, r"self\.apply_retention\(backup\.project_id\)")
    require(
        exported > 0 and call > exported,
        assertion,
        "export_snapshot does not apply retention after creating a copy",
    )
    purge = line_of(backups, r"pub fn purge_project\(")
    purge_snapshot = line_of(backups, r"linux_snapshot_delete\(&record\.container_name, &record\.tag\)")
    purge_copy = line_of(backups, r"std::fs::remove_file\(&tarball\)")
    purge_row = line_of(backups, r'"DELETE FROM vm_backups WHERE project_id = \$1"')
    purge_dir = line_of(backups, r"std::fs::remove_dir_all\(&root\)")
    require(
        purge > 0
        and purge < purge_snapshot < purge_copy < purge_row < purge_dir,
        assertion,
        "purge_project must remove snapshots, copies, rows, then the directory "
        f"(purge={purge}, snapshot={purge_snapshot}, copy={purge_copy}, row={purge_row}, dir={purge_dir})",
    )
    linux = source(VM_LINUX)
    require(
        line_of(linux, r"pub\(crate\) fn linux_snapshot_delete\(") > 0,
        assertion,
        "VmLifecycle has no snapshot delete primitive",
    )
    return (
        f"backups/retention.rs:{snapshot} snapshot -> :{remove_copy} copy -> :{delete_row} row; "
        f"backups.rs:{exported} export -> :{call} apply; :{purge} purge_project "
        f"({VM_LINUX}:{line_of(linux, r'fn linux_snapshot_delete')} delete primitive)"
    )


def check_copy_permissions() -> str:
    """An exported VM image is never world-readable."""
    assertion = "exported-copy-private"
    text = source(BACKUP_PERMISSIONS)
    mode = line_of(text, r"BACKUP_FILE_MODE: u32 = 0o600")
    create = line_of(text, r"pub\(crate\) fn create_private_file\(")
    enforce = line_of(text, r"pub\(crate\) fn enforce_private_file\(")
    require(
        mode > 0 and create > 0 and enforce > 0,
        assertion,
        "0600 staging/enforcement for exported copies is missing",
    )
    backups = source(BACKUPS)
    require(
        line_of(backups, r"create_private_file\(&target\)") > 0
        and line_of(backups, r"enforce_private_file\(&target\)") > 0,
        assertion,
        "export_snapshot does not stage and re-assert the private mode",
    )
    return (
        f"backups/permissions.rs:{mode} 0o600, :{create} stage, :{enforce} enforce; "
        f"backups.rs:{line_of(backups, r'create_private_file')} export wiring"
    )


def check_derived_history_cap() -> str:
    """Deployment history is trimmed atomically, keeping the rollback target."""
    assertion = "derived-history-bounded"
    retention = source(RETENTION)
    declared = line_of(retention, r"pub const MAX_DEPLOYMENT_RECORDS: usize = (\d+);")
    require(declared > 0, assertion, "MAX_DEPLOYMENT_RECORDS is not declared")
    registry = source(DEPLOYMENTS)
    append = line_of(registry, r"pub fn append_deployment\(")
    limit = line_of(registry, r"LIMIT \$3")
    bind = line_of(registry, r"crate::retention::MAX_DEPLOYMENT_RECORDS as i64")
    ordinal = line_of(registry, r"WITH ORDINALITY AS element\(value, ordinality\)")
    newest = line_of(registry, r"ORDER BY element\.ordinality DESC")
    require(
        append > 0 and 0 < ordinal < newest < limit and bind > 0,
        assertion,
        "append_deployment must trim to a bounded newest-first window "
        f"(append={append}, ordinal={ordinal}, newest={newest}, limit={limit}, bind={bind})",
    )
    return (
        f"retention.rs:{declared} cap; projects/deployments.rs:{append} append, :{ordinal} ordinality -> "
        f":{newest} newest -> :{limit} limit (bound at :{bind})"
    )


def check_project_deletion_disposes() -> str:
    """Deleting a project disposes backups, databases, runs and history."""
    assertion = "project-deletion-disposes"
    eviction = source(EVICTION)
    purge = line_of(eviction, r"purge_project\(p\.id\)")
    databases = line_of(eviction, r"drop_project_databases\(lifecycle\.pool\(\), p\.branch_id, &p\.name\)")
    runs = line_of(eviction, r"delete_runs_for_project\(lifecycle\.pool\(\), p\.id\)")
    require(
        purge > 0 and databases > purge and runs > databases,
        assertion,
        "delete_project_assets must dispose backups, then databases, then runs "
        f"(backups={purge}, databases={databases}, runs={runs})",
    )
    registry = source(REGISTRY)
    require(
        line_of(registry, r'"DELETE FROM vibe_projects WHERE id = \$1"') > 0,
        assertion,
        "project deletion no longer removes the payload holding derived history",
    )
    run_store = source(RUN_STORE)
    require(
        line_of(run_store, r"pub fn delete_runs_for_project\(") > 0,
        assertion,
        "run history disposal helper is missing",
    )
    main_body = source(MAIN_BODY)
    require(
        line_of(main_body, r"cleanup_expired\(&retention_pool\)") > 0,
        assertion,
        "background run_events retention is no longer scheduled",
    )
    return (
        f"eviction.rs:{purge} backup disposal -> :{databases} databases -> :{runs} runs; "
        f"registry.rs:{line_of(registry, r'DELETE FROM vibe_projects')} project row; "
        f"main_body.rs:{line_of(main_body, r'cleanup_expired')} run-event retention"
    )


def gap_live_disposal() -> str:
    """What only a live host can prove."""
    return (
        "Physical disposal needs a live host: after pruning/deleting, the row count "
        "in `vm_backups`, the tarballs under the backup root and the deployment "
        "array length in `vibe_projects.payload` must be inspected on a real "
        "PostgreSQL + disk. This audit proves the committed policy and wiring only "
        "(GAP: live retention/disposal drill)."
    )


def main() -> int:
    checks = (
        ("backup-retention-policy", check_backup_policy),
        ("copy-and-primary-disposal", check_copy_and_row_disposal),
        ("exported-copy-private", check_copy_permissions),
        ("derived-history-bounded", check_derived_history_cap),
        ("project-deletion-disposes", check_project_deletion_disposes),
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
    print(f"[GAP ] live-retention-disposal — {gap_live_disposal()}")
    if failures:
        print(f"RESULT: FAIL ({len(failures)} violated assertion(s))")
        return 1
    print(
        f"RESULT: PASS ({len(checks)}/{len(checks)} assertions) — 1 documented GAP, "
        "no live disk or database evidence claimed"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
