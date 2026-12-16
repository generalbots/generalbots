//! Offline regression for the Office memory-admission and tenant-fairness contract (#3717).

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const REL_GATE: &str = "botserver/crates/botcore/src/shared/memory_admission/gate.rs";
const REL_FAIRNESS: &str = "botserver/crates/botcore/src/shared/memory_admission/fairness.rs";
const REL_POLICY: &str = "botserver/crates/botcore/src/shared/memory_admission/policy.rs";
const REL_MOD: &str = "botserver/crates/botcore/src/shared/memory_admission/mod.rs";
const REL_ERROR: &str = "botserver/crates/botcore/src/shared/memory_admission/error.rs";
const REL_ROUTES: &str = "botserver/crates/botsheet/src/handlers/export_import.rs";
const REL_SHEET: &str = "botserver/crates/botsheet/src/handlers/admission.rs";
const REL_DOCS: &str = "botserver/crates/botdocs/src/handlers_api/admission.rs";
const REL_SLIDES: &str = "botserver/crates/botslides/src/handlers/admission.rs";
const REL_DRIVE: &str = "botserver/crates/botdrive/src/drive_handlers/export_admission.rs";
const REL_HEALTH: &str = "botserver/src/main_module/health.rs";

const BRIDGES: [&str; 5] = [REL_SHEET, REL_DOCS, REL_SLIDES, REL_DRIVE, REL_HEALTH];
const SOURCES: [&str; 11] = [
    REL_GATE, REL_FAIRNESS, REL_POLICY, REL_MOD, REL_ERROR, REL_ROUTES, REL_SHEET, REL_DOCS,
    REL_SLIDES, REL_DRIVE, REL_HEALTH,
];

struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let text = fs::read_to_string(root.join(rel))
        .map_err(|err| format!("cannot read {rel}: {err}"))?;
    if text.trim().is_empty() {
        return Err(format!("{rel} is empty"));
    }
    Ok(text)
}

fn audit(root: &Path) -> Result<Vec<Check>, String> {
    let gate = read(root, REL_GATE)?;
    let fairness = read(root, REL_FAIRNESS)?;
    let policy = read(root, REL_POLICY)?;
    let module = read(root, REL_MOD)?;
    let error = read(root, REL_ERROR)?;
    let routes = read(root, REL_ROUTES)?;
    let mut bridges: Vec<(&str, String)> = Vec::new();
    for rel in BRIDGES {
        bridges.push((rel, read(root, rel)?));
    }
    let mut checks: Vec<Check> = Vec::new();

    let per_crate: Vec<&str> = bridges
        .iter()
        .filter(|(_, text)| text.contains("OnceLock<MemoryAdmission>"))
        .map(|(rel, _)| *rel)
        .collect();
    let delegating = bridges
        .iter()
        .filter(|(_, text)| text.contains("process_admission()"))
        .count();
    checks.push(Check {
        name: "one_gate.process_wide_instance",
        ok: gate.contains("static PROCESS_ADMISSION: OnceLock<MemoryAdmission>")
            && gate.contains("pub fn process_admission()")
            && gate.matches("MemoryAdmission::from_system").count() == 1
            && gate.matches("static PROCESS_ADMISSION").count() == 1,
        detail: format!("{REL_GATE} process-wide OnceLock instance"),
    });
    checks.push(Check {
        name: "one_gate.bridges_delegate",
        ok: per_crate.is_empty() && delegating == BRIDGES.len(),
        detail: format!(
            "delegating={} per-crate OnceLock={}",
            delegating,
            if per_crate.is_empty() { "none".to_string() } else { per_crate.join(", ") }
        ),
    });
    checks.push(Check {
        name: "one_gate.fairness_exported",
        ok: module.contains("mod fairness;") && module.contains("pub use fairness::*;"),
        detail: format!("{REL_MOD} exports the fairness ledger"),
    });

    checks.push(Check {
        name: "fairness.aggregate_budget",
        ok: fairness.contains("let requested_total = reserved.saturating_add(peak_bytes);")
            && fairness.contains("if requested_total > self.budget_bytes")
            && fairness.contains("FairnessRefusal::OverBudget")
            && fairness.contains("reserved_peak_bytes"),
        detail: format!("{REL_FAIRNESS} refuses when the aggregate peak exceeds one budget"),
    });
    checks.push(Check {
        name: "fairness.tenant_share",
        ok: fairness.contains("held >= self.max_leases_per_tenant")
            && fairness.contains("FairnessRefusal::TenantShare")
            && fairness.contains("max_leases_per_tenant: usize"),
        detail: format!("{REL_FAIRNESS} caps one tenant's heavy leases"),
    });
    checks.push(Check {
        name: "fairness.releases_on_drop",
        ok: fairness.contains("impl Drop for MemoryLease")
            && fairness.contains("self.fairness.release(self.tenant, self.peak_bytes)"),
        detail: format!("{REL_FAIRNESS} releases the reservation on every exit"),
    });
    checks.push(Check {
        name: "fairness.tenant_ids_are_hashed",
        ok: fairness.contains("HashMap<u64, usize>")
            && fairness.contains("fn tenant_key(tenant: &str) -> u64")
            && !fairness.contains("HashMap<String")
            && fairness.contains("self: &Arc<Self>"),
        detail: format!("{REL_FAIRNESS} keys the ledger by a hash, never by a tenant string"),
    });
    checks.push(Check {
        name: "fairness.policy_derives_share",
        ok: policy.contains("(capacity / 2).max(1)")
            && policy.contains("pub fn max_leases_per_tenant(&self)")
            && policy.contains("pub fn queue_bytes_limit(&self, class: WorkClass)"),
        detail: format!("{REL_POLICY} derives the share and queue bound from policy"),
    });

    checks.push(Check {
        name: "gate.reserves_peak_once",
        ok: gate.contains("self.gate.fairness.reserve(tenant, peak)")
            && gate.contains("let lease = match self.gate.fairness.reserve")
            && gate.contains("lease: MemoryLease,")
            && gate.contains("pub fn reserved_peak_bytes(&self)"),
        detail: format!("{REL_GATE} reserves before the first allocation and holds the lease"),
    });
    let snapshot_fields = [
        "reserved_peak_bytes",
        "peak_reserved_bytes",
        "queued_bytes",
        "tenant_buckets",
        "busiest_tenant_leases",
        "max_leases_per_tenant",
        "budget_refusals_total",
        "tenant_refusals_total",
        "queue_full_refusals_total",
    ];
    checks.push(Check {
        name: "gate.snapshot_exposes_fairness",
        ok: snapshot_fields.iter().all(|field| gate.contains(field)),
        detail: format!("{REL_GATE} publishes numeric fairness counters only"),
    });
    checks.push(Check {
        name: "gate.queue_bounded_by_memory",
        ok: gate.contains("const MAX_QUEUED_PER_CLASS")
            && gate.contains("queued_bytes: [AtomicU64; 6]")
            && gate.contains("queue_bytes_limits: [u64; 6]")
            && gate.contains("queued_before.saturating_add(payload_bytes) > self.gate.queue_bytes_limits[index]")
            && gate.contains("queue_full_refusals.fetch_add"),
        detail: format!("{REL_GATE} bounds waiting work by bytes and by count"),
    });
    checks.push(Check {
        name: "gate.typed_refusal_contract_unchanged",
        ok: error.contains("PAYLOAD_TOO_LARGE")
            && error.contains("INSUFFICIENT_STORAGE")
            && error.contains("TOO_MANY_REQUESTS")
            && error.contains("office_busy"),
        detail: format!("{REL_ERROR} keeps 413/507/429 and office_busy"),
    });

    let export_re = Regex::new(r"admit\(\s*WorkClass::OfficeExport")
        .map_err(|err| format!("cannot compile export regex: {err}"))?;
    let import_re = Regex::new(r"admit\(WorkClass::SheetsImport")
        .map_err(|err| format!("cannot compile import regex: {err}"))?;
    let exports = export_re.find_iter(&routes).count();
    let imports = import_re.find_iter(&routes).count();
    checks.push(Check {
        name: "routes.one_guarded_dispatch_per_entry_point",
        ok: exports == 1
            && imports == 1
            && routes.contains("pub async fn handle_export_sheet(")
            && routes.contains("export_sheet_inner(State(state.clone())")
            && routes.contains("pub async fn handle_import_sheet(")
            && routes.matches("let permit = admit(").count() == 2,
        detail: format!(
            "{REL_ROUTES} export wrapper delegates to one guarded dispatch, import admits once (export admits={exports}, import admits={imports})"
        ),
    });
    Ok(checks)
}

fn run(root: &Path) -> ExitCode {
    let checks = match audit(root) {
        Ok(checks) => checks,
        Err(error) => {
            println!("FAIL audit input error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let failed = checks.iter().filter(|check| !check.ok).count();
    println!("=== Office admission / tenant-fairness audit (#3717) ===");
    println!(
        "  root: {} | assertions: {} | passed: {}",
        root.display(),
        checks.len(),
        checks.len().saturating_sub(failed)
    );
    for check in &checks {
        println!(
            "  {} {}: {}",
            if check.ok { "PASS" } else { "FAIL" },
            check.name,
            check.detail
        );
    }
    println!("RESULT: {}", if failed > 0 { "FAIL" } else { "PASS" });
    if failed > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos(),
        Err(_) => 0,
    };
    let path = env::temp_dir().join(format!("{prefix}{}_{nanos}", std::process::id()));
    fs::create_dir_all(&path).map_err(|err| format!("cannot create temp dir: {err}"))?;
    Ok(path)
}

fn copy_tree(source: &Path) -> Result<PathBuf, String> {
    let target = temp_dir("gb-admission-audit-")?;
    for rel in SOURCES {
        let destination = target.join(rel);
        if let Some(parent) = destination.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                let _ = fs::remove_dir_all(&target);
                return Err(format!("cannot create {}: {err}", parent.display()));
            }
        }
        if let Err(err) = fs::copy(source.join(rel), &destination) {
            let _ = fs::remove_dir_all(&target);
            return Err(format!("cannot copy {rel}: {err}"));
        }
    }
    Ok(target)
}

fn plant(root: &Path, rel: &str, old: &str, new: &str) -> Result<(), String> {
    let path = root.join(rel);
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("cannot read {rel}: {err}"))?;
    if !text.contains(old) {
        return Err(format!("self-test could not find '{old}' in {rel}"));
    }
    fs::write(&path, text.replacen(old, new, 1))
        .map_err(|err| format!("cannot write {rel}: {err}"))?;
    Ok(())
}

fn self_test(root: &Path) -> ExitCode {
    let mutations: [(&str, &str, &str, &str); 5] = [
        ("per-crate gate", REL_SHEET, "process_admission()", "MemoryAdmission::from_system()"),
        (
            "no aggregate budget",
            REL_FAIRNESS,
            "if requested_total > self.budget_bytes",
            "if false && requested_total > self.budget_bytes",
        ),
        ("string tenant keys", REL_FAIRNESS, "HashMap<u64, usize>", "HashMap<String, usize>"),
        (
            "unbounded queue",
            REL_GATE,
            "queued_before.saturating_add(payload_bytes) > self.gate.queue_bytes_limits[index]",
            "false",
        ),
        (
            "second export dispatch",
            REL_ROUTES,
            "let permit = admit(",
            "let _dup = admit(WorkClass::OfficeExport, 0, None).await;\n    let permit = admit(",
        ),
    ];
    let mut failures = 0usize;
    let mut planted_count = 0usize;
    for (label, rel, old, new) in mutations {
        if old == new {
            continue;
        }
        planted_count += 1;
        let workspace = match copy_tree(root) {
            Ok(workspace) => workspace,
            Err(error) => {
                println!("SELF-TEST FAIL: {label} ({error})");
                failures += 1;
                continue;
            }
        };
        let outcome = plant(&workspace, rel, old, new).and_then(|_| audit(&workspace));
        match outcome {
            Ok(planted) if planted.iter().all(|check| check.ok) => {
                println!("SELF-TEST FAIL: audit stayed green after: {label}");
                failures += 1;
            }
            Ok(_) => println!("self-test ok: audit failed closed on: {label}"),
            Err(error) => {
                println!("SELF-TEST FAIL: {label} ({error})");
                failures += 1;
            }
        }
        let _ = fs::remove_dir_all(&workspace);
    }
    match audit(root) {
        Ok(clean) if clean.iter().all(|check| check.ok) => {}
        Ok(_) => {
            println!("SELF-TEST FAIL: the unmodified tree does not pass");
            failures += 1;
        }
        Err(error) => {
            println!("SELF-TEST FAIL: cannot audit clean tree ({error})");
            failures += 1;
        }
    }
    if failures > 0 {
        println!("self-test: {failures} mutation(s) not caught");
        return ExitCode::FAILURE;
    }
    println!("self-test: {planted_count} mutations caught, clean tree passes");
    ExitCode::SUCCESS
}

fn parse_args() -> Result<(PathBuf, bool), ExitCode> {
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = default_root;
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test_flag = true;
        } else if arg == "--root" {
            index += 1;
            match args.get(index) {
                Some(value) => root = PathBuf::from(value),
                None => {
                    eprintln!("error: argument --root: expected one argument");
                    return Err(ExitCode::from(2));
                }
            }
        } else if let Some(value) = arg.strip_prefix("--root=") {
            root = PathBuf::from(value);
        } else if arg == "-h" || arg == "--help" {
            println!("usage: check-office-admission-fairness [-h] [--root ROOT] [--self-test]");
            return Err(ExitCode::SUCCESS);
        } else {
            eprintln!("error: unrecognized arguments: {arg}");
            return Err(ExitCode::from(2));
        }
        index += 1;
    }
    Ok((root, self_test_flag))
}

fn main() -> ExitCode {
    let (root, self_test_flag) = match parse_args() {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    if self_test_flag {
        self_test(&root)
    } else {
        run(&root)
    }
}
