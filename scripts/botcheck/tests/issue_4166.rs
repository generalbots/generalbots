//! Offline Rust botcheck regressions for issue #4166.
//!
//! Release evidence documentation must stay reconciled with per-asset
//! verification states, the committed fixtures and the packaging declarations
//! in the release workflows. These tests invoke the existing `ops-tools`
//! binary's `release_evidence` gate without downloading a release or invoking
//! cosign.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn run_release_evidence(args: &[&str]) -> (bool, String, String) {
    let output = match Command::new(env!("CARGO_BIN_EXE_ops-tools"))
        .arg("release_evidence")
        .args(args)
        .current_dir(repo_root())
        .output()
    {
        Ok(output) => output,
        Err(error) => panic!("ops-tools release_evidence failed to start: {error}"),
    };
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.success(), stdout, stderr)
}

#[test]
fn release_evidence_self_test_covers_every_signing_evidence_case() {
    let (success, stdout, stderr) = run_release_evidence(&["--self-test"]);
    assert!(
        success,
        "release_evidence self-test failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    for expected in [
        "release_evidence self-test: PASS",
        "checksums-only",
        "pending sibling",
        "non-transfer",
        "unsigned native",
        "mobile absence/missing",
        "failed",
        "rollback",
    ] {
        assert!(
            stdout.contains(expected),
            "self-test output missing `{expected}`: {stdout}"
        );
    }
}

#[test]
fn release_evidence_fixture_output_is_sanitized_and_reproducible() {
    let (success, stdout, stderr) = run_release_evidence(&[
        "--fixtures-dir",
        "security/assurance/fixtures",
    ]);
    assert!(
        success,
        "release_evidence fixture validation failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let committed_path = repo_root().join("security/assurance/release-evidence.fixture-output.txt");
    let committed = match fs::read_to_string(&committed_path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", committed_path.display()),
    };
    assert_eq!(
        stdout, committed,
        "committed sanitized fixture output must match the validator output"
    );
    for needle in [
        "record security/assurance/release-evidence.example.json: outcome=partial errors=0",
        "record security/assurance/fixtures/release-evidence.checksums-only.json: outcome=partial errors=0",
        "verified_claims=checksum",
        "record security/assurance/fixtures/release-evidence.unsigned-native.json: outcome=complete errors=0",
        "record security/assurance/fixtures/release-evidence.mobile-absent-by-policy.json: outcome=complete errors=0",
        "record security/assurance/fixtures/release-evidence.mobile-expected-missing.json: outcome=partial errors=0",
        "record security/assurance/fixtures/release-evidence.failed-signature.json: outcome=failed errors=0",
        "record security/assurance/fixtures/release-evidence.rollback-earlier.json: outcome=complete errors=0",
        "packaging-declarations: PASS",
    ] {
        assert!(
            stdout.contains(needle),
            "fixture output missing `{needle}`: {stdout}"
        );
    }
    for forbidden in ["token=", "password=", "BEGIN PRIVATE KEY", "ghp_"] {
        assert!(
            !stdout.contains(forbidden),
            "fixture output must stay sanitized; found `{forbidden}`"
        );
    }
}

#[test]
fn release_evidence_fixtures_and_docs_are_committed() {
    let root = repo_root();
    for relative in [
        "security/assurance/release-evidence.schema.json",
        "security/assurance/release-evidence.example.json",
        "security/assurance/release-evidence.fixture-output.txt",
        "security/assurance/fixtures/release-evidence.checksums-only.json",
        "security/assurance/fixtures/release-evidence.partial-pending-sibling.json",
        "security/assurance/fixtures/release-evidence.unsigned-native.json",
        "security/assurance/fixtures/release-evidence.mobile-absent-by-policy.json",
        "security/assurance/fixtures/release-evidence.mobile-expected-missing.json",
        "security/assurance/fixtures/release-evidence.failed-signature.json",
        "security/assurance/fixtures/release-evidence.rollback-earlier.json",
    ] {
        assert!(
            root.join(relative).is_file(),
            "missing committed release evidence file: {relative}"
        );
    }
    let guide = match fs::read_to_string(
        root.join("botbook/src/09-security/signed-releases-provenance.md"),
    ) {
        Ok(text) => text,
        Err(error) => panic!("read operator guide: {error}"),
    };
    assert!(guide.contains("release_evidence --fixtures-dir"));
    assert!(guide.contains("security/assurance/release-evidence.fixture-output.txt"));
    assert!(guide.contains("Link availability checks and cosign signature verification stay"));
}
