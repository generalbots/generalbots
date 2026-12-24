//! A02 (#4666) — assertions over the recorded package baseline.

use serde_json::Value;

use super::baseline::{fixtures_dir, load_baseline};
use super::baseline_validate::validate_baseline;

#[test]
fn fixture_baseline_matches_pristine_bundled_packages() {
    let baseline = load_baseline();
    let errors = validate_baseline(&fixtures_dir(), &baseline);
    assert!(
        errors.is_empty(),
        "package baseline validation failed:\n{}",
        errors.join("\n")
    );
    let fixtures = baseline["fixtures"].as_array().expect("fixtures");
    assert_eq!(fixtures.len(), 4, "every bundled fixture must be inventoried");
    for format in ["docx", "xlsx", "pptx"] {
        assert!(
            fixtures
                .iter()
                .any(|entry| entry["format"].as_str() == Some(format)),
            "missing bundled {format} fixture in baseline"
        );
    }
}

#[test]
fn baseline_rejects_tampered_source_identity_and_missing_observations() {
    let baseline = load_baseline();
    let root = fixtures_dir();

    let mut tampered_sha = baseline.clone();
    tampered_sha["fixtures"][0]["sha256"] = Value::String("0".repeat(64));
    let errors = validate_baseline(&root, &tampered_sha);
    assert!(
        errors.iter().any(|error| error.contains("sha256 mismatch")),
        "tampered sha256 must fail: {errors:?}"
    );

    let mut tampered_length = baseline.clone();
    tampered_length["fixtures"][0]["bytes"] = Value::from(1_u64);
    let errors = validate_baseline(&root, &tampered_length);
    assert!(
        errors.iter().any(|error| error.contains("length mismatch")),
        "tampered length must fail: {errors:?}"
    );

    let mut missing_fixture = baseline.clone();
    missing_fixture["fixtures"][0]["name"] = Value::String("does-not-exist.docx".to_string());
    let errors = validate_baseline(&root, &missing_fixture);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("missing or unreadable fixture")),
        "missing fixture must fail: {errors:?}"
    );

    let mut tampered_probe = baseline.clone();
    tampered_probe["fixtures"][0]["xml_probes"][0]["count"] = Value::from(999_999_u64);
    let errors = validate_baseline(&root, &tampered_probe);
    assert!(
        errors.iter().any(|error| error.contains("xml_probe")),
        "tampered semantic probe must fail: {errors:?}"
    );

    let mut missing_observation = baseline.clone();
    missing_observation["fixtures"][0]
        .as_object_mut()
        .expect("fixture object")
        .remove("relationship_edges");
    let errors = validate_baseline(&root, &missing_observation);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("missing baseline observation relationship_edges")),
        "missing observation must fail: {errors:?}"
    );

    let mut missing_disposition = baseline.clone();
    missing_disposition["save_dispositions"] = Value::Array(Vec::new());
    let errors = validate_baseline(&root, &missing_disposition);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("missing save disposition")),
        "missing save disposition must fail: {errors:?}"
    );
}

#[test]
fn timing_protocol_is_declared_unmeasured_for_q04() {
    let baseline = load_baseline();
    let protocol = &baseline["timing_protocol"];
    assert_eq!(protocol["status"], "declared-unmeasured");
    assert_eq!(protocol["comparison_task"], "Q04");
    assert_eq!(protocol["baseline_task"], "A02");
    assert!(
        protocol.get("measurements").map(Value::is_null).unwrap_or(false),
        "Q04 measurements must stay null until an authorized runner records them"
    );
    let metrics: Vec<String> = protocol["metrics"]
        .as_array()
        .expect("metrics")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    for required in [
        "hardware",
        "peak_rss_bytes",
        "decoded_bytes",
        "open_latency_ms",
        "first_viewport_ms",
        "edit_latency_ms",
        "save_latency_ms",
        "cancellation_time_ms",
        "bytes_rewritten",
        "sample_counts",
    ] {
        assert!(
            metrics.iter().any(|metric| metric == required),
            "timing protocol is missing Q04 metric {required}: {metrics:?}"
        );
    }
    let classes: Vec<String> = protocol["workload_classes"]
        .as_array()
        .expect("workload classes")
        .iter()
        .filter_map(|row| row["class"].as_str())
        .map(str::to_string)
        .collect();
    for required in ["small", "typical", "large"] {
        assert!(
            classes.iter().any(|class| class == required),
            "timing protocol is missing workload class {required}: {classes:?}"
        );
    }
    assert_eq!(protocol["runs"]["cold"].as_u64(), Some(3));
    assert_eq!(protocol["runs"]["warm"].as_u64(), Some(3));
}
