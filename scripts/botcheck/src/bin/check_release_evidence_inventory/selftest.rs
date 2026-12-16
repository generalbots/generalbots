//! Fail-closed synthetic self-test for the release evidence gate.

use super::date::parse_date;
use super::derive::derive_inventory;
use super::entries::validate_inventory;
use super::selftest_fixture::{
    fixture_inventory, mutate_entry, remove_entry, write_fixture_root,
};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn make_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    for _ in 0..1000 {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let dir = base.join(format!(
            "{prefix}-{}-{nanos}-{counter}",
            std::process::id()
        ));
        if fs::create_dir(&dir).is_ok() {
            return Ok(dir);
        }
    }
    Err("cannot create temporary directory".to_string())
}

pub fn self_test() -> i32 {
    let revision = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let old_revision = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let today = match parse_date("2026-12-16") {
        Some(date) => date,
        None => return 1,
    };
    let base = fixture_inventory(revision);
    let tmp = match make_temp_dir("release-evidence-inventory-selftest") {
        Ok(path) => path,
        Err(error) => {
            eprintln!("check_release_evidence_inventory self-test: {error}");
            return 1;
        }
    };
    if let Err(error) = write_fixture_root(&tmp) {
        eprintln!("check_release_evidence_inventory self-test: fixture setup failed: {error}");
        let _ = fs::remove_dir_all(&tmp);
        return 1;
    }
    let derived = match derive_inventory(&tmp) {
        Ok(derived) => derived,
        Err(error) => {
            eprintln!("check_release_evidence_inventory self-test: {error}");
            let _ = fs::remove_dir_all(&tmp);
            return 1;
        }
    };
    let mut checks = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut expect = |name: &str, errors: &[String], expected_fragment: Option<&str>| {
        checks += 1;
        match expected_fragment {
            None => {
                if !errors.is_empty() {
                    failures.push(format!("{name}: expected pass, got: {}", errors.join("; ")));
                }
            }
            Some(fragment) => {
                if !errors.iter().any(|error| error.contains(fragment)) {
                    failures.push(format!(
                        "{name}: expected fragment `{fragment}`, got: {}",
                        if errors.is_empty() {
                            "(no errors)".to_string()
                        } else {
                            errors.join("; ")
                        }
                    ));
                }
            }
        }
    };

    expect(
        "complete fixture passes",
        &validate_inventory(&base, &derived, revision, today),
        None,
    );

    let mut copy = base.clone();
    let removed = remove_entry(&mut copy, "beta", "package");
    expect(
        "missing package coverage",
        &if removed {
            validate_inventory(&copy, &derived, revision, today)
        } else {
            vec!["fixture removal failed".to_string()]
        },
        Some("package `beta` lacks"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "chat", "app", "owner", json!("wrong-team"));
    expect(
        "app owner must match registry",
        &validate_inventory(&copy, &derived, revision, today),
        Some("does not match registry owner"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "chat", "app", "supported_status", json!("preview"));
    expect(
        "app status must match registry",
        &validate_inventory(&copy, &derived, revision, today),
        Some("does not match registry status"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "alpha", "package", "state", json!("missing"));
    let _ = mutate_entry(&mut copy, "alpha", "package", "result", json!("incomplete"));
    let _ = mutate_entry(&mut copy, "alpha", "package", "reference", Value::Null);
    expect(
        "missing evidence fails closed",
        &validate_inventory(&copy, &derived, revision, today),
        Some("state is `missing`"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "alpha", "package", "state", json!("stale"));
    let _ = mutate_entry(&mut copy, "alpha", "package", "revision", json!(old_revision));
    let _ = mutate_entry(&mut copy, "alpha", "package", "date", json!("2026-11-01"));
    expect(
        "stale evidence fails closed",
        &validate_inventory(&copy, &derived, revision, today),
        Some("state is `stale`"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "alpha", "package", "revision", json!(old_revision));
    expect(
        "previous candidate evidence cannot carry forward",
        &validate_inventory(&copy, &derived, revision, today),
        Some("collected evidence revision"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "alpha", "package", "result", json!("fail"));
    expect(
        "failed evidence remains failed",
        &validate_inventory(&copy, &derived, revision, today),
        Some("result is `fail`"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "alpha", "package", "date", json!("2026-01-01"));
    expect(
        "old collected evidence is stale",
        &validate_inventory(&copy, &derived, revision, today),
        Some("max_age_days"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(
        &mut copy,
        "alpha",
        "package",
        "required_evidence_class",
        json!("written_procedure"),
    );
    let _ = mutate_entry(
        &mut copy,
        "alpha",
        "package",
        "evidence_class",
        json!("written_procedure"),
    );
    expect(
        "written procedure cannot satisfy evidence",
        &validate_inventory(&copy, &derived, revision, today),
        Some("written procedure"),
    );

    let mut copy = base.clone();
    let removed = remove_entry(&mut copy, "service-availability", "availability");
    expect(
        "availability category coverage",
        &if removed {
            validate_inventory(&copy, &derived, revision, today)
        } else {
            vec!["fixture removal failed".to_string()]
        },
        Some("`availability` component evidence"),
    );

    expect(
        "candidate revision mismatch",
        &validate_inventory(&base, &derived, old_revision, today),
        Some("does not match candidate revision"),
    );

    let mut copy = base.clone();
    if let Some(basis) = copy
        .get_mut("candidate")
        .and_then(Value::as_object_mut)
        .and_then(|candidate| candidate.get_mut("inventory_basis"))
        .and_then(Value::as_object_mut)
    {
        basis.insert("package_count".to_string(), json!(3));
    }
    expect(
        "inventory basis counts must match candidate",
        &validate_inventory(&copy, &derived, revision, today),
        Some("package_count"),
    );

    let mut copy = base.clone();
    if let Some(changes) = copy
        .get_mut("inventory_changes")
        .and_then(Value::as_object_mut)
    {
        changes.insert(
            "retired".to_string(),
            json!([{"id": "beta", "kind": "package", "reason": "Synthetic fixture."}]),
        );
    }
    expect(
        "retired subject cannot remain in candidate",
        &validate_inventory(&copy, &derived, revision, today),
        Some("retired package `beta` is still present"),
    );

    let mut copy = base.clone();
    if let Some(entries) = copy.get_mut("entries").and_then(Value::as_array_mut) {
        if let Some(first) = entries.first().cloned() {
            entries.push(first);
        }
    }
    expect(
        "duplicate evidence entry rejected",
        &validate_inventory(&copy, &derived, revision, today),
        Some("duplicate evidence entry"),
    );

    let mut copy = base.clone();
    if let Some(map) = copy.as_object_mut() {
        map.insert("extra".to_string(), json!(true));
    }
    expect(
        "unknown field rejected",
        &validate_inventory(&copy, &derived, revision, today),
        Some("unknown field `extra`"),
    );

    let mut copy = base.clone();
    if let Some(build_run) = copy
        .get_mut("candidate")
        .and_then(Value::as_object_mut)
        .and_then(|candidate| candidate.get_mut("build_run"))
        .and_then(Value::as_object_mut)
    {
        build_run.insert(
            "artifact_digest".to_string(),
            json!("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        );
    }
    expect(
        "artifact digest requires a 64-character sha256",
        &validate_inventory(&copy, &derived, revision, today),
        Some("artifact_digest"),
    );

    let mut copy = base.clone();
    if let Some(build_run) = copy
        .get_mut("candidate")
        .and_then(Value::as_object_mut)
        .and_then(|candidate| candidate.get_mut("build_run"))
        .and_then(Value::as_object_mut)
    {
        build_run.insert("conclusion".to_string(), json!("failure"));
    }
    expect(
        "failed build run cannot carry candidate evidence",
        &validate_inventory(&copy, &derived, revision, today),
        Some("not `success`"),
    );

    let mut copy = base.clone();
    if let Some(candidate) = copy
        .get_mut("candidate")
        .and_then(Value::as_object_mut)
    {
        candidate.insert("ref".to_string(), json!("refs/tags/v9.9.9"));
    }
    expect(
        "candidate tag ref must match release_tag",
        &validate_inventory(&copy, &derived, revision, today),
        Some("does not match release_tag"),
    );

    let mut copy = base.clone();
    if let Some(changes) = copy
        .get_mut("inventory_changes")
        .and_then(Value::as_object_mut)
    {
        changes.insert(
            "new".to_string(),
            json!([{"id": "new-component", "kind": "component", "reason": "Synthetic fixture."}]),
        );
        changes.insert(
            "renamed".to_string(),
            json!([{"from": "old-name", "to": "new-name", "kind": "component", "reason": "Synthetic fixture."}]),
        );
        changes.insert(
            "merged".to_string(),
            json!([{"from": ["old-a", "old-b"], "into": "new-merged", "kind": "component", "reason": "Synthetic fixture."}]),
        );
        changes.insert(
            "retired".to_string(),
            json!([{"id": "old-component", "kind": "component", "reason": "Synthetic fixture."}]),
        );
    }
    expect(
        "component inventory changes are accounted for",
        &validate_inventory(&copy, &derived, revision, today),
        None,
    );

    let mut copy = base.clone();
    if let Some(entries) = copy.get_mut("entries").and_then(Value::as_array_mut) {
        if let Some(mut duplicate) = entries.first().cloned() {
            if let Some(map) = duplicate.as_object_mut() {
                map.insert("result".to_string(), json!("fail"));
                map.insert("state".to_string(), json!("missing"));
                map.insert("reference".to_string(), Value::Null);
            }
            entries.push(duplicate);
        }
    }
    expect(
        "duplicate evidence entry rejected regardless of result or state",
        &validate_inventory(&copy, &derived, revision, today),
        Some("duplicate evidence entry"),
    );

    let mut copy = base.clone();
    let _ = mutate_entry(
        &mut copy,
        "alpha",
        "package",
        "selected_check",
        json!(".github/workflows/release.yml"),
    );
    expect(
        "workflow name cannot satisfy collected evidence",
        &validate_inventory(&copy, &derived, revision, today),
        Some("workflow or runbook"),
    );

    drop(expect);
    let _ = fs::remove_dir_all(&tmp);
    if failures.is_empty() {
        println!("check_release_evidence_inventory self-test: PASS ({checks}/{checks})");
        0
    } else {
        println!(
            "check_release_evidence_inventory self-test: FAIL ({} failure(s) across {checks} checks)",
            failures.len()
        );
        for failure in failures {
            println!("  - {failure}");
        }
        1
    }
}
