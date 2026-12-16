#!/usr/bin/env python3
"""Offline regression for the Office memory-admission and tenant-fairness contract (#3717).

Read-only and CI-friendly: it never starts a server, a browser or cargo, and it
never fabricates an RSS number. It pins the source-level invariants that the
measured soak depends on:

  1. ONE GATE     - exactly one process-wide ``MemoryAdmission`` lives in
                    ``botcore``; Docs, Sheets, Slides, Drive and the health
                    snapshot delegate to it instead of keeping a crate-local
                    gate that reserves the same headroom again.
  2. SHARED PEAK  - every permit reserves its estimated peak in one fairness
                    ledger and releases it on drop, so import, recalc and
                    export cannot overcommit the process budget independently.
  3. TENANT SHARE - a single tenant is capped at a share of the heavy leases,
                    and its id is hashed before it becomes a ledger key, so no
                    tenant string reaches memory or the observable snapshot.
  4. BOUNDED QUEUE- waiting work is bounded by upload bytes (and by a count for
                    zero-byte work), refusing with the retryable 429 contract.
  5. ROUTES       - each export/import entry point reaches exactly one guarded
                    dispatch, matching the real ``botsheet`` dispatcher rather
                    than a stale call-site count.

``--root`` points the audit at a modified copy; ``--self-test`` plants a
regression in a temporary copy and proves the audit fails closed.
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
import tempfile
from pathlib import Path
from typing import NamedTuple

DEFAULT_ROOT = Path(__file__).resolve().parent.parent

REL_GATE = "botserver/crates/botcore/src/shared/memory_admission/gate.rs"
REL_FAIRNESS = "botserver/crates/botcore/src/shared/memory_admission/fairness.rs"
REL_POLICY = "botserver/crates/botcore/src/shared/memory_admission/policy.rs"
REL_MOD = "botserver/crates/botcore/src/shared/memory_admission/mod.rs"
REL_ERROR = "botserver/crates/botcore/src/shared/memory_admission/error.rs"
REL_ROUTES = "botserver/crates/botsheet/src/handlers/export_import.rs"
REL_SHEET = "botserver/crates/botsheet/src/handlers/admission.rs"
REL_DOCS = "botserver/crates/botdocs/src/handlers_api/admission.rs"
REL_SLIDES = "botserver/crates/botslides/src/handlers/admission.rs"
REL_DRIVE = "botserver/crates/botdrive/src/drive_handlers/export_admission.rs"
REL_HEALTH = "botserver/src/main_module/health.rs"

BRIDGES = (REL_SHEET, REL_DOCS, REL_SLIDES, REL_DRIVE, REL_HEALTH)
SOURCES = (REL_GATE, REL_FAIRNESS, REL_POLICY, REL_MOD, REL_ERROR, REL_ROUTES) + BRIDGES


class AuditError(Exception):
    """An input file was missing or empty, so the audit would be vacuous."""


class Check(NamedTuple):
    name: str
    ok: bool
    detail: str


def read(root: Path, rel: str) -> str:
    try:
        text = (root / rel).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        raise AuditError("cannot read {}: {}".format(rel, exc)) from exc
    if not text.strip():
        raise AuditError("{} is empty".format(rel))
    return text


def audit(root: Path) -> list[Check]:
    gate = read(root, REL_GATE)
    fairness = read(root, REL_FAIRNESS)
    policy = read(root, REL_POLICY)
    module = read(root, REL_MOD)
    error = read(root, REL_ERROR)
    routes = read(root, REL_ROUTES)
    bridges = {rel: read(root, rel) for rel in BRIDGES}
    checks: list[Check] = []
    add = checks.append

    per_crate = [rel for rel, text in bridges.items() if "OnceLock<MemoryAdmission>" in text]
    delegating = [rel for rel, text in bridges.items() if "process_admission()" in text]
    add(Check(
        "one_gate.process_wide_instance",
        "static PROCESS_ADMISSION: OnceLock<MemoryAdmission>" in gate
        and "pub fn process_admission()" in gate
        and gate.count("MemoryAdmission::from_system") == 1
        and gate.count("static PROCESS_ADMISSION") == 1,
        "{} process-wide OnceLock instance".format(REL_GATE),
    ))
    add(Check(
        "one_gate.bridges_delegate",
        not per_crate and len(delegating) == len(BRIDGES),
        "delegating={} per-crate OnceLock={}".format(
            len(delegating), ", ".join(per_crate) if per_crate else "none"
        ),
    ))
    add(Check(
        "one_gate.fairness_exported",
        "mod fairness;" in module and "pub use fairness::*;" in module,
        "{} exports the fairness ledger".format(REL_MOD),
    ))

    add(Check(
        "fairness.aggregate_budget",
        "let requested_total = reserved.saturating_add(peak_bytes);" in fairness
        and "if requested_total > self.budget_bytes" in fairness
        and "FairnessRefusal::OverBudget" in fairness
        and "reserved_peak_bytes" in fairness,
        "{} refuses when the aggregate peak exceeds one budget".format(REL_FAIRNESS),
    ))
    add(Check(
        "fairness.tenant_share",
        "held >= self.max_leases_per_tenant" in fairness
        and "FairnessRefusal::TenantShare" in fairness
        and "max_leases_per_tenant: usize" in fairness,
        "{} caps one tenant's heavy leases".format(REL_FAIRNESS),
    ))
    add(Check(
        "fairness.releases_on_drop",
        "impl Drop for MemoryLease" in fairness
        and "self.fairness.release(self.tenant, self.peak_bytes)" in fairness,
        "{} releases the reservation on every exit".format(REL_FAIRNESS),
    ))
    add(Check(
        "fairness.tenant_ids_are_hashed",
        "HashMap<u64, usize>" in fairness
        and "fn tenant_key(tenant: &str) -> u64" in fairness
        and "HashMap<String" not in fairness
        and "self: &Arc<Self>" in fairness,
        "{} keys the ledger by a hash, never by a tenant string".format(REL_FAIRNESS),
    ))
    add(Check(
        "fairness.policy_derives_share",
        "(capacity / 2).max(1)" in policy
        and "pub fn max_leases_per_tenant(&self)" in policy
        and "pub fn queue_bytes_limit(&self, class: WorkClass)" in policy,
        "{} derives the share and queue bound from policy".format(REL_POLICY),
    ))

    add(Check(
        "gate.reserves_peak_once",
        "self.gate.fairness.reserve(tenant, peak)" in gate
        and "let lease = match self.gate.fairness.reserve" in gate
        and "lease: MemoryLease," in gate
        and "pub fn reserved_peak_bytes(&self)" in gate,
        "{} reserves before the first allocation and holds the lease".format(REL_GATE),
    ))
    add(Check(
        "gate.snapshot_exposes_fairness",
        all(field in gate for field in (
            "reserved_peak_bytes", "peak_reserved_bytes", "queued_bytes",
            "tenant_buckets", "busiest_tenant_leases", "max_leases_per_tenant",
            "budget_refusals_total", "tenant_refusals_total",
            "queue_full_refusals_total")),
        "{} publishes numeric fairness counters only".format(REL_GATE),
    ))
    add(Check(
        "gate.queue_bounded_by_memory",
        "const MAX_QUEUED_PER_CLASS" in gate
        and "queued_bytes: [AtomicU64; 6]" in gate
        and "queue_bytes_limits: [u64; 6]" in gate
        and "queued_before.saturating_add(payload_bytes) > self.gate.queue_bytes_limits[index]"
        in gate
        and "queue_full_refusals.fetch_add" in gate,
        "{} bounds waiting work by bytes and by count".format(REL_GATE),
    ))
    add(Check(
        "gate.typed_refusal_contract_unchanged",
        "PAYLOAD_TOO_LARGE" in error
        and "INSUFFICIENT_STORAGE" in error
        and "TOO_MANY_REQUESTS" in error
        and "office_busy" in error,
        "{} keeps 413/507/429 and office_busy".format(REL_ERROR),
    ))

    exports = len(re.findall(r"admit\(\s*WorkClass::OfficeExport", routes))
    imports = len(re.findall(r"admit\(WorkClass::SheetsImport", routes))
    add(Check(
        "routes.one_guarded_dispatch_per_entry_point",
        exports == 1 and imports == 1
        and "pub async fn handle_export_sheet(" in routes
        and "export_sheet_inner(State(state.clone())" in routes
        and "pub async fn handle_import_sheet(" in routes
        and routes.count("let permit = admit(") == 2,
        "{} export wrapper delegates to one guarded dispatch, import admits once "
        "(export admits={}, import admits={})".format(REL_ROUTES, exports, imports),
    ))
    return checks


def run(root: Path) -> int:
    try:
        checks = audit(root)
    except AuditError as exc:
        print("FAIL audit input error: {}".format(exc))
        return 1
    failed = [check for check in checks if not check.ok]
    print("=== Office admission / tenant-fairness audit (#3717) ===")
    print("  root: {} | assertions: {} | passed: {}".format(
        root, len(checks), len(checks) - len(failed)))
    for check in checks:
        print("  {} {}: {}".format("PASS" if check.ok else "FAIL", check.name, check.detail))
    print("RESULT: {}".format("FAIL" if failed else "PASS"))
    return 1 if failed else 0


def copy_tree(source: Path) -> Path:
    target = Path(tempfile.mkdtemp(prefix="gb-admission-audit-"))
    for rel in SOURCES:
        destination = target / rel
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / rel, destination)
    return target


def plant(root: Path, rel: str, old: str, new: str) -> None:
    path = root / rel
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise AuditError("self-test could not find {!r} in {}".format(old, rel))
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


def self_test(root: Path) -> int:
    mutations = [
        ("per-crate gate", REL_SHEET, "process_admission()", "MemoryAdmission::from_system()"),
        ("no aggregate budget", REL_FAIRNESS,
         "if requested_total > self.budget_bytes", "if false && requested_total > self.budget_bytes"),
        ("string tenant keys", REL_FAIRNESS, "HashMap<u64, usize>", "HashMap<String, usize>"),
        ("unbounded queue", REL_GATE,
         "queued_before.saturating_add(payload_bytes) > self.gate.queue_bytes_limits[index]",
         "false"),
        ("second export dispatch", REL_ROUTES,
         "let permit = admit(",
         "let _dup = admit(WorkClass::OfficeExport, 0, None).await;\n    let permit = admit("),
    ]
    failures = 0
    planted_count = 0
    for label, rel, old, new in mutations:
        if old == new:
            continue
        planted_count += 1
        workspace = copy_tree(root)
        try:
            plant(workspace, rel, old, new)
            planted = audit(workspace)
            if all(check.ok for check in planted):
                print("SELF-TEST FAIL: audit stayed green after: {}".format(label))
                failures += 1
            else:
                print("self-test ok: audit failed closed on: {}".format(label))
        except AuditError as exc:
            print("SELF-TEST FAIL: {} ({})".format(label, exc))
            failures += 1
        finally:
            shutil.rmtree(workspace, ignore_errors=True)

    clean = audit(root)
    if not all(check.ok for check in clean):
        print("SELF-TEST FAIL: the unmodified tree does not pass")
        failures += 1
    if failures:
        print("self-test: {} mutation(s) not caught".format(failures))
        return 1
    print("self-test: {} mutations caught, clean tree passes".format(planted_count))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT,
                        help="workspace root (point at a copy for non-vacuity probes)")
    parser.add_argument("--self-test", action="store_true",
                        help="plant regressions in a temporary copy and require a FAIL")
    args = parser.parse_args()
    if args.self_test:
        return self_test(args.root)
    return run(args.root)


if __name__ == "__main__":
    sys.exit(main())
