use crate::{catalog, runtimes};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

type Counts = BTreeMap<String, usize>;
const BASELINE: &str = "scripts/botcheck/runtime-baseline.json";

fn key(f: &runtimes::Finding) -> String {
    format!("{} {} {}", f.kind, f.signature, f.path)
}

fn counts(findings: &[runtimes::Finding]) -> Counts {
    let mut result = Counts::new();
    for f in findings {
        *result.entry(key(f)).or_default() += 1;
    }
    result
}

// Additions fail even if an unrelated item disappeared. Line shifts do not spend a new entry.
fn regressions<'a>(
    findings: &'a [runtimes::Finding],
    mut allowed: Counts,
) -> Vec<&'a runtimes::Finding> {
    findings
        .iter()
        .filter(|finding| {
            let count = allowed.entry(key(finding)).or_default();
            if *count == 0 {
                true
            } else {
                *count -= 1;
                false
            }
        })
        .collect()
}

pub fn inventory(root: &Path, paths: &[String], json: bool) -> Result<bool, String> {
    let findings = runtimes::scan(root, paths)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&counts(&findings)).map_err(|e| e.to_string())?
        );
    } else {
        for f in findings {
            println!("{}:{} {} {}", f.path, f.line, f.kind, f.signature);
        }
    }
    Ok(true)
}

pub fn check(root: &Path, paths: &[String], options: &[&str], json: bool) -> Result<bool, String> {
    let strict = options.contains(&"--strict");
    let names: Vec<_> = options
        .iter()
        .copied()
        .filter(|s| *s != "--strict")
        .collect();
    let (ui, runtimes) = match names.as_slice() {
        [] => (true, true),
        ["inventory"] => (true, false),
        ["runtimes"] => (false, true),
        _ => return Err("expected guard [inventory|runtimes] [--strict]".into()),
    };
    let pending = if ui {
        Some(catalog::validate(paths, root)?.len())
    } else {
        None
    };
    let offline_report = if ui {
        Some(crate::offline::validate(root, paths)?)
    } else {
        None
    };
    let findings = if runtimes {
        runtimes::scan(root, paths)?
    } else {
        Vec::new()
    };
    let allowed: Counts = if runtimes && !strict {
        let bytes = std::fs::read(root.join(BASELINE)).map_err(|e| format!("{BASELINE}: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("{BASELINE}: {e}"))?
    } else {
        Counts::new()
    };
    let failures = regressions(&findings, allowed);
    let offline_pending = offline_report
        .as_ref()
        .map(|report| report.pending_review)
        .unwrap_or(0);
    let pass = failures.is_empty()
        && (!strict || (pending.unwrap_or_default() == 0 && offline_pending == 0));
    if json {
        println!(
            "{}",
            json!({"pass":pass,"strict":strict,"pending_files":pending,
            "offline_inventory":offline_report,
            "runtime_findings":findings.len(),"violations":failures})
        );
    } else {
        if let Some(count) = pending {
            println!(
                "UI inventory: {} registered cases, {count} pending files",
                catalog::CASES.len()
            );
        }
        if let Some(report) = &offline_report {
            crate::offline::print_report(report, false)?;
        }
        if runtimes {
            println!(
                "{} runtime findings, {} outside allowance",
                findings.len(),
                failures.len()
            );
        }
        for f in failures {
            eprintln!("{}:{} {}", f.path, f.line, f.kind);
        }
    }
    Ok(pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_lines_is_allowed_but_adding_or_moving_files_is_not() {
        let mut f = runtimes::Finding {
            path: "tool.sh".into(),
            line: 2,
            kind: "python-command".into(),
            signature: "abc".into(),
        };
        let allowed = counts(&[f.clone()]);
        f.line += 12;
        assert!(regressions(&[f.clone()], allowed.clone()).is_empty());
        assert_eq!(
            regressions(&[f.clone(), f.clone()], allowed.clone()).len(),
            1
        );
        f.path = "new.sh".into();
        assert_eq!(regressions(&[f], allowed).len(), 1);
    }
}
