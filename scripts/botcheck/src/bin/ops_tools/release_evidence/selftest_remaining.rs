//! Remaining fixture checks for the #4166 release evidence self-test.

use super::constants::FIXTURE_OUTPUT_PATH;
use super::packaging::Packaging;
use super::record::Outcome;
use super::selftest::{
    check_report, expect_asset_line, expect_error, expect_outcome, fixture_path, load,
    set_asset_field, set_check, set_expected_required,
};
use super::validate::validate_record;
use serde_json::Value;
use std::fs;
use std::path::Path;

pub(crate) fn check_remaining(root: &Path, packaging: &Packaging, failures: &mut Vec<String>) {
    let unsigned = match load(root, &fixture_path("release-evidence.unsigned-native.json")) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("unsigned-native: {error}"));
            Value::Null
        }
    };
    if unsigned.is_object() {
        let report = validate_record(&unsigned, packaging);
        if let Err(error) = check_report("unsigned-native", &report)
            .and_then(|_| expect_outcome("unsigned-native", &report, Outcome::Complete))
            .and_then(|_| {
                expect_asset_line(
                    "unsigned-native",
                    &report,
                    "generalbots-7.1.2-linux-x86_64.deb",
                    "artifact_signature=verified",
                )
            })
            .and_then(|_| {
                expect_asset_line(
                    "unsigned-native",
                    &report,
                    "generalbots-7.1.2-linux-x86_64.deb",
                    "native_platform_signing=unavailable",
                )
            })
        {
            failures.push(error);
        }
        let mut mutated = unsigned.clone();
        let _ = set_check(
            &mut mutated,
            "generalbots-7.1.2-linux-x86_64.deb",
            "native_platform_signing",
            "state",
            Value::String("verified".to_string()),
        );
        let _ = set_check(
            &mut mutated,
            "generalbots-7.1.2-linux-x86_64.deb",
            "native_platform_signing",
            "reference",
            Value::Null,
        );
        let report = validate_record(&mutated, packaging);
        if let Err(error) = expect_error(
            "native signing verified needs evidence",
            &report.errors,
            "native_platform_signing",
        ) {
            failures.push(error);
        }
        let mut mutated = unsigned.clone();
        let _ = set_check(
            &mut mutated,
            "generalbots-7.1.2-linux-x86_64.deb",
            "native_platform_signing",
            "state",
            Value::String("verified".to_string()),
        );
        let _ = set_check(
            &mut mutated,
            "generalbots-7.1.2-linux-x86_64.deb",
            "native_platform_signing",
            "reference",
            Value::String("local://fixture/signature".to_string()),
        );
        let report = validate_record(&mut mutated, packaging);
        if let Err(error) = expect_error(
            "native signing cannot contradict its reason",
            &report.errors,
            "native_platform_signing",
        ) {
            failures.push(error);
        }
    }

    let absent = match load(
        root,
        &fixture_path("release-evidence.mobile-absent-by-policy.json"),
    ) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("mobile-absent-by-policy: {error}"));
            Value::Null
        }
    };
    if absent.is_object() {
        let report = validate_record(&absent, packaging);
        if let Err(error) = check_report("mobile-absent-by-policy", &report)
            .and_then(|_| expect_outcome("mobile-absent-by-policy", &report, Outcome::Complete))
            .and_then(|_| {
                expect_asset_line(
                    "mobile-absent-by-policy",
                    &report,
                    "generalbots-7.1.2-android.apk",
                    "checksum=out_of_scope",
                )
            })
        {
            failures.push(error);
        }
        let mut mutated = absent.clone();
        let _ = set_expected_required(
            &mut mutated,
            "generalbots-7.1.2-android.apk",
            Value::Bool(true),
        );
        let report = validate_record(&mut mutated, packaging);
        if let Err(error) = expect_error(
            "optional absent cannot become required out_of_scope",
            &report.errors,
            "required expected output",
        ) {
            failures.push(error);
        }
    }

    let missing = match load(
        root,
        &fixture_path("release-evidence.mobile-expected-missing.json"),
    ) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("mobile-expected-missing: {error}"));
            Value::Null
        }
    };
    if missing.is_object() {
        let report = validate_record(&missing, packaging);
        if let Err(error) = check_report("mobile-expected-missing", &report)
            .and_then(|_| expect_outcome("mobile-expected-missing", &report, Outcome::Partial))
            .and_then(|_| {
                expect_asset_line(
                    "mobile-expected-missing",
                    &report,
                    "generalbots-7.1.2-ios.ipa",
                    "checksum=unavailable",
                )
            })
        {
            failures.push(error);
        }
        let mut mutated = missing.clone();
        let _ = set_check(
            &mut mutated,
            "generalbots-7.1.2-ios.ipa",
            "checksum",
            "state",
            Value::String("out_of_scope".to_string()),
        );
        let report = validate_record(&mut mutated, packaging);
        if let Err(error) = expect_error(
            "expected missing cannot be out_of_scope",
            &report.errors,
            "required expected output",
        ) {
            failures.push(error);
        }
        let mut mutated = missing.clone();
        let _ = set_asset_field(
            &mut mutated,
            "generalbots-7.1.2-ios.ipa",
            "produced",
            Value::Bool(true),
        );
        let report = validate_record(&mut mutated, packaging);
        if let Err(error) = expect_error(
            "produced asset needs digest",
            &report.errors,
            "requires a 64-character digest",
        ) {
            failures.push(error);
        }
    }

    let failed = match load(root, &fixture_path("release-evidence.failed-signature.json")) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("failed-signature: {error}"));
            Value::Null
        }
    };
    if failed.is_object() {
        let report = validate_record(&failed, packaging);
        if let Err(error) = check_report("failed-signature", &report)
            .and_then(|_| expect_outcome("failed-signature", &report, Outcome::Failed))
        {
            failures.push(error);
        }
    }

    let output_path = root.join(FIXTURE_OUTPUT_PATH);
    match fs::read_to_string(&output_path) {
        Ok(output) => {
            for fragment in [
                "record security/assurance/fixtures/release-evidence.checksums-only.json: outcome=partial errors=0",
                "verified_claims=checksum",
                "record security/assurance/fixtures/release-evidence.mobile-absent-by-policy.json: outcome=complete errors=0",
                "record security/assurance/fixtures/release-evidence.mobile-expected-missing.json: outcome=partial errors=0",
                "record security/assurance/fixtures/release-evidence.failed-signature.json: outcome=failed errors=0",
            ] {
                if !output.contains(fragment) {
                    failures.push(format!(
                        "{FIXTURE_OUTPUT_PATH}: missing sanitized output `{fragment}`"
                    ));
                }
            }
        }
        Err(error) => failures.push(format!("{FIXTURE_OUTPUT_PATH}: {error}")),
    }
    let _ = failures;
}
