//! Offline audit of record retention and disposal across record families (#3589).
//!
//! Port of scripts/check_record_retention_audit.py: no database, no filesystem
//! deletion, no server and no browser; reads the committed repository only.

use regex::Regex;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const BACKUPS: &str = "botserver/crates/botvibe/src/backups.rs";
const BACKUP_RETENTION: &str = "botserver/crates/botvibe/src/backups/retention.rs";
const BACKUP_PERMISSIONS: &str = "botserver/crates/botvibe/src/backups/permissions.rs";
const RETENTION: &str = "botserver/crates/botvibe/src/retention.rs";
const REGISTRY: &str = "botserver/crates/botvibe/src/projects/registry.rs";
const DEPLOYMENTS: &str = "botserver/crates/botvibe/src/projects/deployments.rs";
const EVICTION: &str = "botserver/crates/botvibe/src/eviction.rs";
const RUN_STORE: &str = "botserver/crates/botvibe/src/run_store.rs";
const VM_LINUX: &str = "botserver/crates/botvibe/src/vm_incus/linux.rs";
const MAIN_BODY: &str = "botserver/src/main_body.rs";
const GAP_NAME: &str = "live-retention-disposal";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn resolve_root(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        absolute
    } else {
        normalized
    }
}

fn py_splitlines(src: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = src.char_indices().peekable();
    while let Some((index, ch)) = iter.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        if let Some(line) = src.get(start..index) {
            lines.push(line);
        }
        let mut next_start = index + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(next_index, '\n')) = iter.peek() {
                iter.next();
                next_start = next_index + 1;
            }
        }
        start = next_start;
    }
    if start < src.len() {
        if let Some(line) = src.get(start..) {
            lines.push(line);
        }
    }
    lines
}

fn line_of(text: &str, pattern: &str) -> usize {
    let regex = match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(_) => return 0,
    };
    for (number, line) in py_splitlines(text).into_iter().enumerate() {
        if regex.is_match(line) {
            return number + 1;
        }
    }
    0
}

fn require(condition: bool, assertion: &str, detail: String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("{assertion}: {detail}"))
    }
}

fn source(root: &Path, rel: &str) -> Result<String, String> {
    match fs::read_to_string(root.join(rel)) {
        Ok(text) => Ok(text),
        Err(error) => Err(format!("source-readable: cannot read {rel}: {error}")),
    }
}

fn check_backup_policy(root: &Path) -> Result<String, String> {
    let assertion = "backup-retention-policy";
    let text = source(root, BACKUP_RETENTION)?;
    let count = line_of(&text, r"pub\(crate\) const DEFAULT_KEEP_COUNT: usize = (\d+);");
    let age = line_of(&text, r"pub\(crate\) const DEFAULT_MAX_AGE_DAYS: i64 = (\d+);");
    let selector = line_of(&text, r"pub\(crate\) fn select_prunable\(");
    let beyond = line_of(&text, r"let beyond_count = \*rank >= max_count;");
    let too_old = line_of(&text, r"let too_old = max_age_days > 0 &&");
    require(
        count > 0 && age > 0 && selector > 0 && beyond > 0 && too_old > 0,
        assertion,
        "count/age caps or the pure selector are missing".to_string(),
    )?;
    require(
        !text.contains("DEFAULT_KEEP_COUNT > 0"),
        assertion,
        "the count cap is documented as unbounded".to_string(),
    )?;
    Ok(format!(
        "backups/retention.rs:{count} count cap, :{age} age cap, :{selector} selector (count at :{beyond}, age at :{too_old})"
    ))
}

fn check_copy_and_row_disposal(root: &Path) -> Result<String, String> {
    let assertion = "copy-and-primary-disposal";
    let text = source(root, BACKUP_RETENTION)?;
    let remove_copy = line_of(&text, r"std::fs::remove_file\(&tarball\)");
    let delete_row = line_of(&text, r#""DELETE FROM vm_backups WHERE id = \$1""#);
    let apply = line_of(&text, r"pub fn apply_retention\(");
    let snapshot =
        line_of(&text, r"linux_snapshot_delete\(&record\.container_name, &record\.tag\)");
    require(
        apply > 0 && 0 < snapshot && snapshot < remove_copy && remove_copy < delete_row,
        assertion,
        format!(
            "retention must remove the Incus snapshot, the tarball and then the row (apply={apply}, snapshot={snapshot}, copy={remove_copy}, row={delete_row})"
        ),
    )?;
    let backups = source(root, BACKUPS)?;
    let exported = line_of(&backups, r"pub fn export_snapshot\(");
    let call = line_of(&backups, r"self\.apply_retention\(backup\.project_id\)");
    require(
        exported > 0 && call > exported,
        assertion,
        "export_snapshot does not apply retention after creating a copy".to_string(),
    )?;
    let purge = line_of(&backups, r"pub fn purge_project\(");
    let purge_snapshot =
        line_of(&backups, r"linux_snapshot_delete\(&record\.container_name, &record\.tag\)");
    let purge_copy = line_of(&backups, r"std::fs::remove_file\(&tarball\)");
    let purge_row = line_of(&backups, r#""DELETE FROM vm_backups WHERE project_id = \$1""#);
    let purge_dir = line_of(&backups, r"std::fs::remove_dir_all\(&root\)");
    require(
        purge > 0
            && purge < purge_snapshot
            && purge_snapshot < purge_copy
            && purge_copy < purge_row
            && purge_row < purge_dir,
        assertion,
        format!(
            "purge_project must remove snapshots, copies, rows, then the directory (purge={purge}, snapshot={purge_snapshot}, copy={purge_copy}, row={purge_row}, dir={purge_dir})"
        ),
    )?;
    let linux = source(root, VM_LINUX)?;
    require(
        line_of(&linux, r"pub\(crate\) fn linux_snapshot_delete\(") > 0,
        assertion,
        "VmLifecycle has no snapshot delete primitive".to_string(),
    )?;
    let linux_delete = line_of(&linux, r"fn linux_snapshot_delete");
    Ok(format!(
        "backups/retention.rs:{snapshot} snapshot -> :{remove_copy} copy -> :{delete_row} row; backups.rs:{exported} export -> :{call} apply; :{purge} purge_project ({VM_LINUX}:{linux_delete} delete primitive)"
    ))
}

fn check_copy_permissions(root: &Path) -> Result<String, String> {
    let assertion = "exported-copy-private";
    let text = source(root, BACKUP_PERMISSIONS)?;
    let mode = line_of(&text, r"BACKUP_FILE_MODE: u32 = 0o600");
    let create = line_of(&text, r"pub\(crate\) fn create_private_file\(");
    let enforce = line_of(&text, r"pub\(crate\) fn enforce_private_file\(");
    require(
        mode > 0 && create > 0 && enforce > 0,
        assertion,
        "0600 staging/enforcement for exported copies is missing".to_string(),
    )?;
    let backups = source(root, BACKUPS)?;
    require(
        line_of(&backups, r"create_private_file\(&target\)") > 0
            && line_of(&backups, r"enforce_private_file\(&target\)") > 0,
        assertion,
        "export_snapshot does not stage and re-assert the private mode".to_string(),
    )?;
    let wiring = line_of(&backups, r"create_private_file");
    Ok(format!(
        "backups/permissions.rs:{mode} 0o600, :{create} stage, :{enforce} enforce; backups.rs:{wiring} export wiring"
    ))
}

fn check_derived_history_cap(root: &Path) -> Result<String, String> {
    let assertion = "derived-history-bounded";
    let retention = source(root, RETENTION)?;
    let declared = line_of(
        &retention,
        r"pub const MAX_DEPLOYMENT_RECORDS: usize = (\d+);",
    );
    require(
        declared > 0,
        assertion,
        "MAX_DEPLOYMENT_RECORDS is not declared".to_string(),
    )?;
    let registry = source(root, DEPLOYMENTS)?;
    let append = line_of(&registry, r"pub fn append_deployment\(");
    let limit = line_of(&registry, r"LIMIT \$3");
    let bind = line_of(&registry, r"crate::retention::MAX_DEPLOYMENT_RECORDS as i64");
    let ordinal = line_of(
        &registry,
        r"WITH ORDINALITY AS element\(value, ordinality\)",
    );
    let newest = line_of(&registry, r"ORDER BY element\.ordinality DESC");
    require(
        append > 0 && 0 < ordinal && ordinal < newest && newest < limit && bind > 0,
        assertion,
        format!(
            "append_deployment must trim to a bounded newest-first window (append={append}, ordinal={ordinal}, newest={newest}, limit={limit}, bind={bind})"
        ),
    )?;
    Ok(format!(
        "retention.rs:{declared} cap; projects/deployments.rs:{append} append, :{ordinal} ordinality -> :{newest} newest -> :{limit} limit (bound at :{bind})"
    ))
}

fn check_project_deletion_disposes(root: &Path) -> Result<String, String> {
    let assertion = "project-deletion-disposes";
    let eviction = source(root, EVICTION)?;
    let purge = line_of(&eviction, r"purge_project\(p\.id\)");
    let databases = line_of(
        &eviction,
        r"drop_project_databases\(lifecycle\.pool\(\), p\.branch_id, &p\.name\)",
    );
    let runs = line_of(
        &eviction,
        r"delete_runs_for_project\(lifecycle\.pool\(\), p\.id\)",
    );
    require(
        purge > 0 && databases > purge && runs > databases,
        assertion,
        format!(
            "delete_project_assets must dispose backups, then databases, then runs (backups={purge}, databases={databases}, runs={runs})"
        ),
    )?;
    let registry = source(root, REGISTRY)?;
    require(
        line_of(
            &registry,
            r#""DELETE FROM vibe_projects WHERE id = \$1""#,
        ) > 0,
        assertion,
        "project deletion no longer removes the payload holding derived history".to_string(),
    )?;
    let run_store = source(root, RUN_STORE)?;
    require(
        line_of(&run_store, r"pub fn delete_runs_for_project\(") > 0,
        assertion,
        "run history disposal helper is missing".to_string(),
    )?;
    let main_body = source(root, MAIN_BODY)?;
    require(
        line_of(&main_body, r"cleanup_expired\(&retention_pool\)") > 0,
        assertion,
        "background run_events retention is no longer scheduled".to_string(),
    )?;
    let project_row = line_of(&registry, r"DELETE FROM vibe_projects");
    let retention_line = line_of(&main_body, r"cleanup_expired");
    Ok(format!(
        "eviction.rs:{purge} backup disposal -> :{databases} databases -> :{runs} runs; registry.rs:{project_row} project row; main_body.rs:{retention_line} run-event retention"
    ))
}

fn gap_live_disposal() -> &'static str {
    "Physical disposal needs a live host: after pruning/deleting, the row count in `vm_backups`, the tarballs under the backup root and the deployment array length in `vibe_projects.payload` must be inspected on a real PostgreSQL + disk. This audit proves the committed policy and wiring only (GAP: live retention/disposal drill)."
}

fn run_checks(root: &Path) -> Vec<(&'static str, Result<String, String>)> {
    vec![
        ("backup-retention-policy", check_backup_policy(root)),
        ("copy-and-primary-disposal", check_copy_and_row_disposal(root)),
        ("exported-copy-private", check_copy_permissions(root)),
        ("derived-history-bounded", check_derived_history_cap(root)),
        ("project-deletion-disposes", check_project_deletion_disposes(root)),
    ]
}

fn write_fixture(root: &Path, rel: &str, content: &str) -> Result<(), Box<dyn Error>> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

fn self_test_fixture(root: &Path) -> Result<bool, Box<dyn Error>> {
    write_fixture(
        root,
        BACKUP_RETENTION,
        "pub(crate) const DEFAULT_KEEP_COUNT: usize = 5;\npub(crate) const DEFAULT_MAX_AGE_DAYS: i64 = 30;\npub(crate) fn select_prunable() {}\nlet beyond_count = *rank >= max_count;\nlet too_old = max_age_days > 0 &&\npub fn apply_retention() {}\nlinux_snapshot_delete(&record.container_name, &record.tag)\nstd::fs::remove_file(&tarball)\n\"DELETE FROM vm_backups WHERE id = $1\"\n",
    )?;
    write_fixture(
        root,
        BACKUPS,
        "pub fn export_snapshot() {}\nself.apply_retention(backup.project_id)\npub fn purge_project() {}\nlinux_snapshot_delete(&record.container_name, &record.tag)\nstd::fs::remove_file(&tarball)\n\"DELETE FROM vm_backups WHERE project_id = $1\"\nstd::fs::remove_dir_all(&root)\ncreate_private_file(&target)\nenforce_private_file(&target)\n",
    )?;
    write_fixture(
        root,
        VM_LINUX,
        "pub(crate) fn linux_snapshot_delete() {}\n",
    )?;
    write_fixture(
        root,
        BACKUP_PERMISSIONS,
        "BACKUP_FILE_MODE: u32 = 0o600\npub(crate) fn create_private_file() {}\npub(crate) fn enforce_private_file() {}\n",
    )?;
    write_fixture(
        root,
        RETENTION,
        "pub const MAX_DEPLOYMENT_RECORDS: usize = 20;\n",
    )?;
    write_fixture(
        root,
        DEPLOYMENTS,
        "pub fn append_deployment() {}\nWITH ORDINALITY AS element(value, ordinality)\nORDER BY element.ordinality DESC\nLIMIT $3\ncrate::retention::MAX_DEPLOYMENT_RECORDS as i64\n",
    )?;
    write_fixture(
        root,
        EVICTION,
        "purge_project(p.id);\ndrop_project_databases(lifecycle.pool(), p.branch_id, &p.name);\ndelete_runs_for_project(lifecycle.pool(), p.id);\n",
    )?;
    write_fixture(
        root,
        REGISTRY,
        "\"DELETE FROM vibe_projects WHERE id = $1\"\n",
    )?;
    write_fixture(
        root,
        RUN_STORE,
        "pub fn delete_runs_for_project() {}\n",
    )?;
    write_fixture(root, MAIN_BODY, "cleanup_expired(&retention_pool)\n")?;

    let mut ok = true;
    for (name, result) in run_checks(root) {
        if let Err(error) = result {
            eprintln!("check_record_retention_audit --self-test: {name} failed on good fixture: {error}");
            ok = false;
        }
    }
    write_fixture(
        root,
        EVICTION,
        "drop_project_databases(lifecycle.pool(), p.branch_id, &p.name);\ndelete_runs_for_project(lifecycle.pool(), p.id);\n",
    )?;
    match check_project_deletion_disposes(root) {
        Ok(_) => {
            eprintln!("check_record_retention_audit --self-test: missing backup disposal was accepted");
            ok = false;
        }
        Err(error) => {
            if !error.starts_with("project-deletion-disposes:") {
                eprintln!("check_record_retention_audit --self-test: unexpected error: {error}");
                ok = false;
            }
        }
    }
    if ok {
        println!("check_record_retention_audit --self-test: OK");
    }
    Ok(ok)
}

fn self_test() -> Result<bool, Box<dyn Error>> {
    let base = env::temp_dir().join(format!(
        "check-record-retention-audit-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base)?;
    let result = self_test_fixture(&base);
    let _ = fs::remove_dir_all(&base);
    result
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() == 1 && args[0] == "--self-test" {
        return Ok(if self_test()? {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let root = match args.first() {
        Some(value) => resolve_root(Path::new(value)),
        None => resolve_root(&repo_root()),
    };
    let checks = run_checks(&root);
    let total = checks.len();
    let mut failures = 0usize;
    for (name, result) in checks {
        match result {
            Ok(detail) => println!("[PASS] {name} — {detail}"),
            Err(error) => {
                failures += 1;
                println!("[FAIL] {error}");
            }
        }
    }
    println!("[GAP ] {GAP_NAME} — {}", gap_live_disposal());
    if failures > 0 {
        println!("RESULT: FAIL ({failures} violated assertion(s))");
        return Ok(ExitCode::FAILURE);
    }
    println!(
        "RESULT: PASS ({total}/{total} assertions) — 1 documented GAP, no live disk or database evidence claimed"
    );
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-record-retention-audit: {error}");
            ExitCode::FAILURE
        }
    }
}
