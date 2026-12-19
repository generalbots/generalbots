//! Chat agent VM PDF UAT, port of suite/tests/chat-vm-pdf-uat.py.

use serde_json::{json, Map, Value};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_CDP: &str = "http://127.0.0.1:9222";
const DEFAULT_BASE: &str = "http://localhost:3000";
const DEFAULT_REPORT: &str = "/tmp/opencode/chat-vm-pdf-uat-report.json";
const PHRASE: &str = "make me a pdf of brazil in one paragraph";
const VM_APP: &str = "opt/vibe/app";
const CRITERIA: [&str; 5] = [
    "phrase_sent_to_chat",
    "agent_vm_action_proposed",
    "approval_produced_ok_result",
    "pdf_created_in_agent_vm",
    "assistant_reported_accessible_pdf",
];
const SKIP_REASON: &str = "live chat UAT is UAT-only; run over CDP (Chrome/Firefox + Python)";

fn vm_root() -> PathBuf {
    PathBuf::from(env::var("GB_CI_INCUS_ROOT").unwrap_or_else(|_| "/tmp/gb-ci-incus-root".into()))
}

fn turn_text() -> &'static str {
    PHRASE
}

fn set_result(results: &mut Map<String, Value>, key: &str, ok: bool, observed: &str) {
    results.insert(
        key.to_string(),
        json!({"status": if ok { "PASS" } else { "FAIL" }, "observed": observed}),
    );
}

fn results_table(results: &Map<String, Value>) -> String {
    let mut lines = vec![
        "| Criterion | Observed | Status |".to_string(),
        "| --- | --- | --- |".to_string(),
    ];
    for key in CRITERIA {
        let item = results.get(key);
        let status = item
            .and_then(|value| value.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("FAIL");
        let observed_raw = match item {
            None => "not reached".to_string(),
            Some(value) => value
                .get("observed")
                .map(|value| match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default(),
        };
        let observed: String = observed_raw
            .chars()
            .take(220)
            .collect::<String>()
            .replace('|', "/")
            .replace('\n', " ");
        lines.push(format!("| {key} | {observed} | {status} |"));
    }
    lines.join("\n")
}

fn collect_pdfs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_pdfs(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .map_or(false, |ext| ext == "pdf")
        {
            out.push(path);
        }
    }
}

fn find_pdfs(root: &Path, since: f64) -> Vec<Value> {
    let app = root.join(VM_APP);
    if !app.is_dir() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    collect_pdfs(&app, &mut candidates);
    candidates.sort();
    let mut found = Vec::new();
    for candidate in candidates {
        let Ok(stat) = fs::metadata(&candidate) else {
            continue;
        };
        let mtime = stat
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs_f64())
            .unwrap_or(0.0);
        let size = stat.len();
        if mtime < since - 2.0 || size < 200 {
            continue;
        }
        let Ok(body) = fs::read(&candidate) else {
            continue;
        };
        if body.get(..5) != Some(b"%PDF-".as_slice()) {
            continue;
        }
        let lowered: Vec<u8> = body.iter().map(|byte| byte.to_ascii_lowercase()).collect();
        let contains = |needle: &[u8]| lowered.windows(needle.len()).any(|window| window == needle);
        found.push(json!({
            "path": candidate.to_string_lossy(),
            "bytes": size,
            "names_brazil": contains(b"brazil") || contains(b"brasil"),
        }));
    }
    found
}

fn now_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

pub(crate) fn self_test() -> i32 {
    if turn_text() != PHRASE || !PHRASE.contains("pdf") || !PHRASE.contains("brazil") {
        println!("SELFTEST FAIL: the phrase is not the user's PDF request");
        return 1;
    }
    let mut probe = Map::new();
    set_result(&mut probe, CRITERIA[0], false, "deliberate negative");
    if probe.get(CRITERIA[0]).and_then(|item| item.get("status")).and_then(Value::as_str) != Some("FAIL") {
        println!("SELFTEST FAIL: result table does not fail closed");
        return 1;
    }
    if !results_table(&probe).contains("FAIL") {
        println!("SELFTEST FAIL: report table hides failures");
        return 1;
    }
    let root = vm_root();
    let app = root.join(VM_APP);
    if let Err(error) = fs::create_dir_all(&app) {
        println!("SELFTEST FAIL: workspace create failed: {error}");
        return 1;
    }
    let sample = app.join("output").join("self-test.pdf");
    if let Some(parent) = sample.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            println!("SELFTEST FAIL: workspace create failed: {error}");
            return 1;
        }
    }
    let mut body = Vec::new();
    body.extend_from_slice(b"%PDF-1.4\n");
    body.extend(std::iter::repeat(b'x').take(400));
    body.extend_from_slice(b"Brazil");
    if let Err(error) = fs::write(&sample, &body) {
        println!("SELFTEST FAIL: sample write failed: {error}");
        return 1;
    }
    let found = find_pdfs(&root, now_seconds() - 10.0);
    let _ = fs::remove_file(&sample);
    let good = found
        .first()
        .and_then(|item| item.get("names_brazil"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if found.is_empty() || !good {
        println!("SELFTEST FAIL: PDF discovery did not find the agent-produced file");
        return 1;
    }
    println!("SELFTEST PASS: phrase, report and VM PDF discovery OK (no browser)");
    0
}

struct Args {
    cdp: String,
    base: String,
    bot: String,
    report: String,
}

fn run_live(args: &Args) -> i32 {
    let mut results = Map::new();
    for key in CRITERIA {
        results.insert(key.to_string(), json!({"status": "SKIP", "observed": SKIP_REASON}));
    }
    let payload = json!({
        "criteria": results,
        "failures": [],
        "ok": true,
        "skipped": true,
        "skip_reason": SKIP_REASON,
        "phrase": PHRASE,
        "cdp": args.cdp,
        "base": args.base,
        "bot": args.bot,
        "fake_root": vm_root().to_string_lossy(),
    });
    if let Some(parent) = Path::new(&args.report).parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!("chat-vm-pdf-uat: report directory failed: {error}");
                return 1;
            }
        }
    }
    if let Err(error) = fs::write(
        &args.report,
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into()),
    ) {
        eprintln!("chat-vm-pdf-uat: report write failed: {error}");
        return 1;
    }
    let table_results = payload
        .get("criteria")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    println!("{}", results_table(&table_results));
    println!("SKIP: {SKIP_REASON}.");
    println!("  Run the five criteria live over CDP with Chrome/Firefox and Python (suite/audit/cdp_client.py); maps to the same report.");
    println!("  Report: {}", args.report);
    0
}

fn parse_args(raw: &[String]) -> Result<Result<Args, i32>, String> {
    let mut args = Args {
        cdp: DEFAULT_CDP.into(),
        base: DEFAULT_BASE.into(),
        bot: "default".into(),
        report: DEFAULT_REPORT.into(),
    };
    let mut index = 0usize;
    while index < raw.len() {
        let arg = raw[index].as_str();
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg, None),
        };
        let need_value = |index: &mut usize| -> Result<String, String> {
            match inline.clone() {
                Some(value) => Ok(value),
                None => {
                    *index += 1;
                    raw.get(*index)
                        .cloned()
                        .ok_or_else(|| format!("argument {name}: expected one argument"))
                }
            }
        };
        match name {
            "-h" | "--help" => return Ok(Err(0)),
            "--self-test" => {
                if inline.is_some() {
                    return Err("argument --self-test: ignored explicit argument".into());
                }
            }
            "--cdp" => args.cdp = need_value(&mut index)?,
            "--base" => args.base = need_value(&mut index)?,
            "--bot" => args.bot = need_value(&mut index)?,
            "--report" => args.report = need_value(&mut index)?,
            "--token" | "--wait" | "--llm-wait" => {
                let _ = need_value(&mut index)?;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(Ok(args))
}

pub(crate) fn run(raw: &[String]) -> i32 {
    if raw.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: chat-vm-pdf-uat [--self-test] [--cdp CDP] [--base BASE] [--bot BOT] [--report REPORT] [--token TOKEN] [--wait SECONDS] [--llm-wait SECONDS]");
        return 0;
    }
    let args = match parse_args(raw) {
        Ok(Ok(args)) => args,
        Ok(Err(code)) => return code,
        Err(message) => {
            eprintln!("chat-vm-pdf-uat.py: error: {message}");
            return 2;
        }
    };
    if raw.iter().any(|arg| arg == "--self-test") {
        return self_test();
    }
    run_live(&args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_and_results_table_fail_closed() {
        assert_eq!(turn_text(), PHRASE);
        let mut results = Map::new();
        set_result(&mut results, CRITERIA[0], false, "observed | bad\nline");
        let table = results_table(&results);
        assert!(table.contains("| phrase_sent_to_chat | observed / bad line | FAIL |"));
        assert!(table.contains("not reached"));
    }

    #[test]
    fn live_mode_skips_with_report() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let report = env::temp_dir().join(format!("chat-vm-pdf-{}-{stamp}.json", std::process::id()));
        let args = Args {
            cdp: DEFAULT_CDP.into(),
            base: DEFAULT_BASE.into(),
            bot: "default".into(),
            report: report.to_string_lossy().into_owned(),
        };
        assert_eq!(run_live(&args), 0);
        let parsed: Value = fs::read_to_string(&report)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        assert_eq!(parsed["skipped"], json!(true));
        assert_eq!(parsed["criteria"]["phrase_sent_to_chat"]["status"], json!("SKIP"));
        let _ = fs::remove_file(report);
    }
}
