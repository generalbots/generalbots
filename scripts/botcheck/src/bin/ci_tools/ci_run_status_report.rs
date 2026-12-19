use super::super::util::sha256_hex;
use super::{summarize, validate_pages, JobEntry, RunSummary};
use serde_json::Value;

pub(super) fn print_report(summary: &RunSummary) {
    println!(
        "{} run {} @ {}: {}/{}",
        summary.name,
        summary.id,
        summary.head_sha,
        summary.status,
        summary.conclusion
    );
    println!(
        "  jobs: total={} active={} success={} failed={} cancelled={} skipped={} other={}",
        summary.counts.total,
        summary.counts.active,
        summary.counts.success,
        summary.counts.failure,
        summary.counts.cancelled,
        summary.counts.skipped,
        summary.counts.other
    );
    println!("  {}", summary.url);
    let groups: [(&str, &Vec<JobEntry>); 3] = [
        ("FAILED", &summary.failed_jobs),
        ("ACTIVE", &summary.active_jobs),
        ("CANCELLED", &summary.cancelled_jobs),
    ];
    for (label, entries) in groups {
        if entries.is_empty() {
            continue;
        }
        println!("  {label} ({}):", entries.len());
        for entry in entries {
            println!(
                "    - {}: {}/{} {}",
                entry.name, entry.status, entry.conclusion, entry.url
            );
        }
    }
}

enum Json {
    Str(String),
    Num(i64),
    Arr(Vec<Json>),
    Obj(Vec<(&'static str, Json)>),
}

fn write_json(value: &Json, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Json::Str(text) => match serde_json::to_string(text) {
            Ok(encoded) => out.push_str(&encoded),
            Err(_) => out.push_str("\"\""),
        },
        Json::Num(number) => out.push_str(&number.to_string()),
        Json::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(indent + 2));
                write_json(item, indent + 2, out);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad);
            out.push(']');
        }
        Json::Obj(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                out.push_str(&" ".repeat(indent + 2));
                out.push('"');
                out.push_str(*key);
                out.push_str("\": ");
                write_json(item, indent + 2, out);
                if index + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad);
            out.push('}');
        }
    }
}

fn entry_json(entry: &JobEntry) -> Json {
    Json::Obj(vec![
        ("name", Json::Str(entry.name.clone())),
        ("status", Json::Str(entry.status.clone())),
        ("conclusion", Json::Str(entry.conclusion.clone())),
        ("url", Json::Str(entry.url.clone())),
    ])
}

fn summary_json(summary: &RunSummary) -> Json {
    Json::Obj(vec![
        ("id", Json::Str(summary.id.clone())),
        ("name", Json::Str(summary.name.clone())),
        ("status", Json::Str(summary.status.clone())),
        ("conclusion", Json::Str(summary.conclusion.clone())),
        ("head_sha", Json::Str(summary.head_sha.clone())),
        ("url", Json::Str(summary.url.clone())),
        (
            "counts",
            Json::Obj(vec![
                ("total", Json::Num(summary.counts.total)),
                ("active", Json::Num(summary.counts.active)),
                ("success", Json::Num(summary.counts.success)),
                ("failure", Json::Num(summary.counts.failure)),
                ("cancelled", Json::Num(summary.counts.cancelled)),
                ("skipped", Json::Num(summary.counts.skipped)),
                ("other", Json::Num(summary.counts.other)),
            ]),
        ),
        (
            "active_jobs",
            Json::Arr(summary.active_jobs.iter().map(entry_json).collect()),
        ),
        (
            "failed_jobs",
            Json::Arr(summary.failed_jobs.iter().map(entry_json).collect()),
        ),
        (
            "cancelled_jobs",
            Json::Arr(summary.cancelled_jobs.iter().map(entry_json).collect()),
        ),
    ])
}

pub(super) fn print_json(summaries: &[RunSummary]) {
    let value = if summaries.len() > 1 {
        Json::Arr(summaries.iter().map(summary_json).collect())
    } else {
        match summaries.first() {
            Some(summary) => summary_json(summary),
            None => Json::Arr(Vec::new()),
        }
    };
    let mut out = String::new();
    write_json(&value, 0, &mut out);
    println!("{out}");
}

pub(super) fn self_test() -> Result<(), String> {
    let mut jobs = Vec::new();
    for index in 0..56 {
        let completed = index < 43;
        let status = if completed { "completed" } else { "in_progress" };
        let conclusion = if completed {
            Value::String("success".to_string())
        } else {
            Value::Null
        };
        jobs.push(serde_json::json!({
            "name": format!("job-{index}"),
            "status": status,
            "conclusion": conclusion,
            "html_url": format!("https://example.test/job/{index}"),
        }));
    }
    let pages = Value::Array(vec![
        serde_json::json!({"total_count": 56, "jobs": jobs[..20].to_vec()}),
        serde_json::json!({"total_count": 56, "jobs": jobs[20..].to_vec()}),
    ]);
    let (total, merged) = validate_pages(&pages, "test").map_err(|error| error.0)?;
    let run = serde_json::json!({
        "id": 1,
        "name": "CI",
        "status": "in_progress",
        "conclusion": null,
        "head_sha": "a".repeat(40),
        "html_url": "https://example.test/run/1",
    });
    let result = summarize(&run, &merged, total);
    if result.counts.total != 56 {
        return Err(format!(
            "self-test: total was {}, expected 56",
            result.counts.total
        ));
    }
    if result.counts.active != 13 {
        return Err(format!(
            "self-test: active was {}, expected 13",
            result.counts.active
        ));
    }
    if result.counts.success != 43 {
        return Err(format!(
            "self-test: success was {}, expected 43",
            result.counts.success
        ));
    }
    let bad_payloads = [
        serde_json::json!({"message": "Moved Permanently", "url": "https://example.test"}),
        serde_json::json!({"total_count": 56}),
        serde_json::json!({"jobs": [], "total_count": "56"}),
    ];
    for bad in bad_payloads {
        if validate_pages(&serde_json::json!([bad]), "test").is_ok() {
            return Err("self-test: accepted unusable payload".to_string());
        }
    }
    let partial = serde_json::json!([{"total_count": 56, "jobs": jobs[..20].to_vec()}]);
    if validate_pages(&partial, "test").is_ok() {
        return Err("self-test: accepted a partial job list".to_string());
    }
    let digest = sha256_hex(b"probe");
    if digest.len() != 64 {
        return Err("self-test: sha256 helper failed".to_string());
    }
    println!("ci_run_status: self-test OK (total=56, active=13, redirect rejected)");
    Ok(())
}

