use super::baseline_core::{tail_lines, Options, Totals, BROWSER_CONTRACTS};
use serde_json::{json, Value};
use std::path::Path;

pub fn classify_app_contract(
    script_exists: bool,
    status: Option<i32>,
    timed_out: bool,
) -> &'static str {
    if !script_exists {
        "missing"
    } else if status == Some(0) {
        "passed"
    } else if timed_out {
        "timeout"
    } else {
        "static-failure"
    }
}

pub fn notices(tests_dir: &Path, with_app_contract: bool) -> Vec<String> {
    let mut out = Vec::new();
    if !with_app_contract {
        out.push("#3462 app-contract not requested (--with-app-contract)".to_string());
    }
    for name in BROWSER_CONTRACTS {
        if !tests_dir.join(name).exists() {
            out.push(format!("browser contract missing in this branch: {name}"));
        }
    }
    out
}

pub fn build_report(
    label: &str,
    opts: &Options,
    totals_value: &Totals,
    entries: &[(String, String, String, String)],
) -> Value {
    // entries: (file, category, status, output)
    let tests: Vec<Value> = entries
        .iter()
        .map(|(file, category, status, output)| {
            json!({
                "file": file,
                "category": category,
                "status": status,
                "duration_ms": 0,
                "output_tail": if status == "passed" { String::new() } else { tail_lines(output, 30) },
            })
        })
        .collect();
    let categories: Vec<Value> = ["node", "browser", "shared-ui", "app-contract"]
        .iter()
        .filter_map(|category| {
            let mut cat_totals = Totals::default();
            let mut count = 0;
            for (_, entry_cat, status, _) in entries {
                if entry_cat == category {
                    cat_totals.add(status);
                    count += 1;
                }
            }
            if count > 0 {
                Some(json!({"category": category, "totals": totals_json(&cat_totals)}))
            } else {
                None
            }
        })
        .collect();
    json!({
        "issue": 3556,
        "label": label,
        "options": {
            "only": opts.only.clone(),
            "with_app_contract": opts.with_app_contract,
            "require_all": opts.require_all,
        },
        "totals": totals_json(totals_value),
        "categories": categories,
        "tests": tests,
    })
}

fn totals_json(t: &Totals) -> Value {
    json!({
        "passed": t.passed,
        "failed": t.failed,
        "launch-failure": t.launch_failure,
        "timeout": t.timeout,
        "missing": t.missing,
        "static-failure": t.static_failure,
        "skipped": t.skipped,
    })
}
