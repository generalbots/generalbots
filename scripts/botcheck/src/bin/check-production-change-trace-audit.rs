//! Offline audit of the production change trace request -> deploy -> rollback (#3588).
//!
//! Reads the repository only: no server, no Vibe VM, no browser, no network.
//! It asserts that every production change can be reconstructed from committed
//! code. The live deploy/rollback run is reported as an explicit GAP.
//!
//! Usage: check-production-change-trace-audit [ROOT] [--self-test]

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const TRACE: &str = "botserver/crates/botvibe/src/change_trace.rs";
const ENTRY: &str = "botserver/crates/botvibe/src/publish/publish_entry.rs";
const FLOW: &str = "botserver/crates/botvibe/src/publish/publish_flow.rs";
const DEPLOYMENTS: &str = "botserver/crates/botvibe/src/projects/deployments.rs";
const OPS_TOOLS: &str = "botserver/crates/botvibe/src/ops_tools/mod.rs";
const OPS_API: &str = "botserver/crates/botvibe/src/ops_api.rs";
const OPS_METRICS: &str = "botserver/crates/botanalytics/src/ops_metrics.rs";
const RUNBOOK: &str = "botbook/src/10-configuration-deployment/operations/runbook-deploy-rollback.md";

fn require(condition: bool, assertion: &str, detail: String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(format!("{assertion}: {detail}")) }
}

fn source(root: &Path, rel: &str) -> Result<String, String> {
    match fs::read_to_string(root.join(rel)) {
        Ok(text) => Ok(text),
        Err(error) => Err(format!("source-readable: cannot read {rel}: {error}")),
    }
}

fn line_of(text: &str, pattern: &str) -> Result<usize, String> {
    let re = Regex::new(pattern).map_err(|error| format!("invalid regex {pattern}: {error}"))?;
    for (index, line) in text.lines().enumerate() {
        if re.is_match(line) {
            return Ok(index + 1);
        }
    }
    Ok(0)
}

fn check_request_provenance(root: &Path) -> Result<String, String> {
    let assertion = "deploy-request-provenance";
    let entry = source(root, ENTRY)?;
    let flow = source(root, FLOW)?;
    require(
        line_of(&entry, r#""deploy_rev":\s*shipped_rev"#)? > 0,
        assertion,
        format!("{ENTRY} does not write the resolved deploy revision into history"),
    )?;
    require(
        line_of(&entry, r#""approved":\s*approved"#)? > 0,
        assertion,
        format!("{ENTRY} does not record whether production was approved"),
    )?;
    require(
        line_of(&entry, r#""requested_env":\s*env\.clone\(\)"#)? > 0
            && line_of(&entry, r#""approved":\s*approved"#)? > 0,
        assertion,
        format!("{ENTRY} does not write requested_env/approval into history"),
    )?;
    require(
        line_of(&entry, r"deploy_revision\(&project,\s*deploy_rev\.as_deref\(\)\)")? > 0,
        assertion,
        format!("{ENTRY} no longer resolves the requested revision via the deploy-source API"),
    )?;
    require(
        line_of(&flow, r#""deploy_rev":\s*deploy_rev\.clone\(\)\.unwrap_or_default\(\)"#)? > 0
            && line_of(&flow, r#""requested_env":\s*env"#)? > 0
            && line_of(&flow, r#""approved":\s*approved"#)? > 0,
        assertion,
        format!("{FLOW} (site/promote path) does not record request provenance"),
    )?;
    Ok(format!(
        "{ENTRY}:{} revision resolve -> :{} history; {FLOW}:{} site history",
        line_of(&entry, r"deploy_revision\(")?,
        line_of(&entry, r#""deploy_rev""#)?,
        line_of(&flow, r#""deploy_rev""#)?,
    ))
}

fn check_trace_validator(root: &Path) -> Result<String, String> {
    let assertion = "trace-validator-rules";
    let text = source(root, TRACE)?;
    for code in [
        "missing_deploy_rev",
        "missing_requested_env",
        "production_not_approved",
        "missing_rollback_of",
        "rollback_target_missing",
        "rollback_target_not_deploy",
        "history_out_of_order",
    ] {
        let pattern = format!(r#""{code}""#);
        require(
            line_of(&text, &pattern)? > 0,
            assertion,
            format!("validator does not report {code}"),
        )?;
    }
    let validate = line_of(&text, r"pub fn validate_trace\(")?;
    let target = line_of(&text, r"pub fn validate_rollback_target\(")?;
    let record = line_of(&text, r"pub fn rollback_record\(")?;
    require(
        validate > 0 && target > 0 && record > 0,
        assertion,
        "validate_trace / validate_rollback_target / rollback_record missing".to_string(),
    )?;
    require(
        line_of(&text, r#""rollback_of":\s*text\(target, "at"\)"#)? > 0,
        assertion,
        "rollback_record does not name the deploy it reverses".to_string(),
    )?;
    Ok(format!(
        "change_trace.rs:{validate} validate_trace, :{target} target gate, :{record} rollback record with rollback_of"
    ))
}

fn check_tool_rollback_path(root: &Path) -> Result<String, String> {
    let assertion = "tool-rollback-provenance";
    let text = source(root, OPS_TOOLS)?;
    let Some(list_at) = text.find("async fn do_rollback") else {
        return Err(format!("{assertion}: do_rollback not found"));
    };
    let body = &text[list_at..];
    let gate = line_of(body, r"change_trace::validate_rollback_target\(target, &env\)")?;
    let publish = line_of(body, r"crate::publish::do_publish\(")?;
    let revision = line_of(body, r#""deploy_rev":\s*target\.get\("deploy_rev"\)"#)?;
    let record = line_of(body, r"change_trace::rollback_record\(&env, target, index\)")?;
    let append = line_of(body, r"append_deployment\(pid, &note\)")?;
    require(
        0 < gate && gate < revision && revision < publish && publish < record && record < append,
        assertion,
        format!(
            "rollback order must be gate -> recorded revision -> redeploy -> record -> append (got {gate}/{revision}/{publish}/{record}/{append})"
        ),
    )?;
    require(
        line_of(body, r"PUBLISH_PRODUCTION_STAMP")? > 0,
        assertion,
        "the tool rollback does not stamp production approval on the redeploy".to_string(),
    )?;
    let history = source(root, OPS_TOOLS)?;
    require(
        line_of(&history, r"change_trace::validate_trace\(&rows\)")? > 0,
        assertion,
        "publish/history does not expose the provenance report".to_string(),
    )?;
    let base = text[..list_at].bytes().filter(|&byte| byte == b'\n').count() + 1;
    Ok(format!(
        "ops_tools/mod.rs:{} target gate -> :{} redeploy (rev at :{}) -> :{} record -> :{} append",
        base + gate - 1,
        base + publish - 1,
        base + revision - 1,
        base + record - 1,
        base + append - 1,
    ))
}

fn check_http_rollback_path(root: &Path) -> Result<String, String> {
    let assertion = "http-rollback-provenance";
    let text = source(root, OPS_API)?;
    let route = line_of(
        &text,
        r#""/api/vibe/projects/:project_id/deployments/:index/rollback""#,
    )?;
    require(route > 0, assertion, "rollback route is not registered".to_string())?;
    let Some(start) = text.find("async fn rollback(") else {
        return Err(format!("{assertion}: rollback handler not found"));
    };
    let body = &text[start..];
    let admin = line_of(body, r"ProjectRole::Admin")?;
    let production = line_of(body, r#"list_deployments\(pid, Some\("production"\)\)"#)?;
    let gate = line_of(
        body,
        r#"change_trace::validate_rollback_target\(&target, "production"\)"#,
    )?;
    let publish = line_of(body, r"crate::publish::do_publish\(args")?;
    let record = line_of(
        body,
        r#"change_trace::rollback_record\("production", &target, idx\)"#,
    )?;
    let append = line_of(body, r"append_deployment\(pid, &note\)")?;
    require(
        admin > 0
            && 0 < production
            && production < gate
            && gate < publish
            && publish < record
            && record < append,
        assertion,
        format!(
            "HTTP rollback must be admin-gated, production-scoped, validated, redeployed and recorded (admin={admin}, production={production}, gate={gate}, publish={publish}, record={record}, append={append})"
        ),
    )?;
    let history = line_of(&text, r"change_trace::validate_trace\(&rows\)")?;
    require(
        history > 0,
        assertion,
        "deployment history response omits the provenance report".to_string(),
    )?;
    let base = text[..start].bytes().filter(|&byte| byte == b'\n').count() + 1;
    Ok(format!(
        "ops_api.rs:{route} route, :{} admin, :{} production scope, :{} gate, :{} recorded rollback",
        base + admin - 1,
        base + production - 1,
        base + gate - 1,
        base + record - 1,
    ))
}

fn check_deploy_and_version_apis(root: &Path) -> Result<String, String> {
    let assertion = "existing-deploy-version-apis";
    let registry = source(root, DEPLOYMENTS)?;
    require(
        line_of(&registry, r"pub fn append_deployment\(")? > 0
            && line_of(&registry, r"pub fn list_deployments\(")? > 0,
        assertion,
        "deployment history API missing from ProjectRegistry".to_string(),
    )?;
    require(
        line_of(
            &registry,
            r"rows\.sort_by\(\|a, b\| deploy_at\(b\)\.cmp\(deploy_at\(a\)\)\)",
        )? > 0,
        assertion,
        "list_deployments no longer returns newest first (trace order contract)".to_string(),
    )?;
    let metrics = source(root, OPS_METRICS)?;
    let marker = line_of(
        &metrics,
        r"INSERT INTO ops_deploy_markers \(version, commit_hash, build_date\)",
    )?;
    let build = line_of(&metrics, r"pub fn build_version\(\)")?;
    require(
        marker > 0 && build > 0,
        assertion,
        "the boot deploy marker / build version API is missing".to_string(),
    )?;
    let runbook = source(root, RUNBOOK)?;
    require(
        runbook.contains("ops_deploy_markers") && runbook.contains("Rollback of the rollback"),
        assertion,
        "the deploy/rollback runbook no longer documents the version markers".to_string(),
    )?;
    Ok(format!(
        "projects/deployments.rs:{} append / :{} list; ops_metrics.rs:{marker} marker, :{build} build_version",
        line_of(&registry, r"pub fn append_deployment\(")?,
        line_of(&registry, r"pub fn list_deployments\(")?,
    ))
}

fn gap_live_trace(root: &Path) -> Result<String, String> {
    let entry = source(root, ENTRY)?;
    let api = source(root, OPS_API)?;
    Ok(format!(
        "A real request->deploy->rollback across the deployment API needs a live Vibe project and VM: {ENTRY}:{} posts to the deployment API, {OPS_API}:{} then redeploys. This audit proves the committed chain and its gates, not the live run (GAP: live deploy/rollback UAT + ops_deploy_markers row).",
        line_of(&entry, r"/api/deployment/deploy")?,
        line_of(&api, r"validate_rollback_target")?,
    ))
}

type Check = fn(&Path) -> Result<String, String>;

fn checks() -> [(&'static str, Check); 5] {
    [
        ("deploy-request-provenance", check_request_provenance),
        ("trace-validator-rules", check_trace_validator),
        ("tool-rollback-provenance", check_tool_rollback_path),
        ("http-rollback-provenance", check_http_rollback_path),
        ("existing-deploy-version-apis", check_deploy_and_version_apis),
    ]
}

const FIXTURES: [(&str, &str); 8] = [
    (ENTRY, "let payload = json!({\n    \"requested_env\": env.clone(),\n    \"approved\": approved,\n    \"deploy_rev\": shipped_rev,\n});\nlet rev = deploy_revision(&project, deploy_rev.as_deref());\nlet url = \"/api/deployment/deploy\";\n"),
    (FLOW, "let payload = json!({\n    \"deploy_rev\": deploy_rev.clone().unwrap_or_default(),\n    \"requested_env\": env,\n    \"approved\": approved,\n});\n"),
    (TRACE, "const CODES: [&str; 7] = [\n    \"missing_deploy_rev\",\n    \"missing_requested_env\",\n    \"production_not_approved\",\n    \"missing_rollback_of\",\n    \"rollback_target_missing\",\n    \"rollback_target_not_deploy\",\n    \"history_out_of_order\",\n];\npub fn validate_trace() {}\npub fn validate_rollback_target() {}\npub fn rollback_record() {\n    json!({ \"rollback_of\": text(target, \"at\") });\n}\n"),
    (OPS_TOOLS, "pub fn history(rows: Rows) { change_trace::validate_trace(&rows); }\nasync fn do_rollback(target: &Target, env: Env) {\n    let stamp = PUBLISH_PRODUCTION_STAMP;\n    change_trace::validate_rollback_target(target, &env);\n    let note = json!({ \"deploy_rev\": target.get(\"deploy_rev\") });\n    crate::publish::do_publish(target).await;\n    let record = change_trace::rollback_record(&env, target, index);\n    append_deployment(pid, &note);\n}\n"),
    (OPS_API, "pub fn history(rows: Rows) { change_trace::validate_trace(&rows); }\n// \"/api/vibe/projects/:project_id/deployments/:index/rollback\"\nasync fn rollback(pid: Id, args: Args) {\n    require(ProjectRole::Admin);\n    let deployments = list_deployments(pid, Some(\"production\"));\n    change_trace::validate_rollback_target(&target, \"production\");\n    crate::publish::do_publish(args).await;\n    let record = change_trace::rollback_record(\"production\", &target, idx);\n    append_deployment(pid, &note);\n}\n"),
    (DEPLOYMENTS, "pub fn append_deployment() {}\npub fn list_deployments() {}\nfn sort(rows: &mut Vec<Row>) {\n    rows.sort_by(|a, b| deploy_at(b).cmp(deploy_at(a)));\n}\n"),
    (OPS_METRICS, "const SQL: &str = \"INSERT INTO ops_deploy_markers (version, commit_hash, build_date) VALUES ($1, $2, $3)\";\npub fn build_version() -> String { String::new() }\n"),
    (RUNBOOK, "# Runbook\nCheck ops_deploy_markers and \"Rollback of the rollback\".\n"),
];

fn resolve_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    match fs::canonicalize(&absolute) {
        Ok(canonical) => canonical,
        Err(_) => normalize_path(&absolute),
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

fn write_fixtures(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    for (relative, content) in FIXTURES {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
    }
    Ok(())
}

fn self_test() -> Result<bool, Box<dyn std::error::Error>> {
    let root = env::temp_dir().join(format!(
        "check-production-change-trace-audit-selftest-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    let mut ok = true;
    write_fixtures(&root)?;
    let all_checks = checks();
    for &(name, check) in &all_checks {
        if let Err(error) = check(&root) {
            eprintln!("check_production_change_trace_audit --self-test: FAIL — good fixture failed {name}: {error}");
            ok = false;
        }
    }
    let mutations: [(&str, &str, &str, &str); 5] = [
        (ENTRY, "    \"deploy_rev\": shipped_rev,\n", "", "deploy-request-provenance"),
        (TRACE, "    \"missing_rollback_of\",\n", "", "trace-validator-rules"),
        (OPS_TOOLS, "    let record = change_trace::rollback_record(&env, target, index);\n", "", "tool-rollback-provenance"),
        (OPS_API, "    let deployments = list_deployments(pid, Some(\"production\"));\n", "", "http-rollback-provenance"),
        (RUNBOOK, "Rollback of the rollback", "", "existing-deploy-version-apis"),
    ];
    for (relative, from, to, expected) in mutations {
        if let Err(error) = write_fixtures(&root) {
            let _ = fs::remove_dir_all(&root);
            return Err(error);
        }
        let path = root.join(relative);
        let original = fs::read_to_string(&path)?;
        fs::write(&path, original.replacen(from, to, 1))?;
        let check = all_checks
            .iter()
            .find(|(name, _)| *name == expected)
            .map(|(_, check)| *check);
        match check {
            Some(check) => match check(&root) {
                Err(error) if error.starts_with(&format!("{expected}: ")) => {}
                Err(error) => {
                    eprintln!("check_production_change_trace_audit --self-test: FAIL — mutation tripped wrong assertion: {error}");
                    ok = false;
                }
                Ok(_) => {
                    eprintln!("check_production_change_trace_audit --self-test: FAIL — mutation did not trip {expected}");
                    ok = false;
                }
            },
            None => {
                eprintln!("check_production_change_trace_audit --self-test: FAIL — missing check {expected}");
                ok = false;
            }
        }
    }
    let _ = fs::remove_dir_all(&root);
    if ok {
        println!("check_production_change_trace_audit --self-test: OK");
    }
    Ok(ok)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--self-test") {
        return Ok(if self_test()? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = match args.first() {
        Some(value) => resolve_path(Path::new(value)),
        None => resolve_path(&default_root),
    };
    let all_checks = checks();
    let mut failures: Vec<String> = Vec::new();
    for &(name, check) in &all_checks {
        match check(&root) {
            Ok(detail) => println!("[PASS] {name} — {detail}"),
            Err(error) => {
                failures.push(error.clone());
                println!("[FAIL] {error}");
            }
        }
    }
    let gap = match gap_live_trace(&root) {
        Ok(text) => text,
        Err(error) => error,
    };
    println!("[GAP ] live-request-deploy-rollback — {gap}");
    if failures.is_empty() {
        println!(
            "RESULT: PASS ({}/{} assertions) — 1 documented GAP, no live VM or browser evidence claimed",
            all_checks.len(),
            all_checks.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        println!("RESULT: FAIL ({} violated assertion(s))", failures.len());
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-production-change-trace-audit: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_test_passes() -> Result<(), Box<dyn std::error::Error>> {
        assert!(self_test()?);
        Ok(())
    }
}
