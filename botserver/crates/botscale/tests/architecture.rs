//! Static architectural guard for the #4546 crate hierarchy.
//!
//! Contract crates stay dependency-light and never depend on the botserver
//! monolith or database/document engines. Role executables depend only on
//! contracts/runtime and have no reverse edge into botserver.

use std::fs;
use std::path::PathBuf;

fn crate_manifest(crate_dir: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("../").join(crate_dir).join("Cargo.toml");
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn contract_crates_do_not_depend_on_botserver_or_heavy_engines() {
    for crate_dir in [
        "botcontracts",
        "botcontracts-auth",
        "botcontracts-events",
        "botcontracts-storage",
        "botcontracts-ai",
    ] {
        let manifest = crate_manifest(crate_dir);
        for forbidden in [
            "botserver =",
            "botcore =",
            "diesel",
            "axum",
            "tokio",
            "ooxmlsdk",
            "docx-rs",
            "botdocs",
        ] {
            assert!(
                !manifest.contains(forbidden),
                "{crate_dir} must stay contract-only; found {forbidden}"
            );
        }
    }
}

#[test]
fn role_executables_depend_only_on_contracts_and_runtime() {
    for (crate_dir, bin) in [
        ("botgateway", "botgateway"),
        ("botrealtime-role", "botrealtime"),
        ("botoffice", "botoffice"),
        ("botagents", "botagents"),
        ("botinference", "botinference"),
        ("botvibe-control", "botvibe-control"),
        ("botvibe-host", "botvibe-host"),
        ("botmail", "botmail"),
        ("botscheduler", "botscheduler"),
        ("botintegrationworker", "botintegrationworker"),
    ] {
        let manifest = crate_manifest(crate_dir);
        assert!(
            manifest.contains(&format!("name = \"{bin}\"")),
            "{crate_dir} must declare binary {bin}"
        );
        assert!(
            manifest.contains("botcontracts = { workspace = true }"),
            "{crate_dir} must use botcontracts"
        );
        assert!(
            manifest.contains("botscale = { workspace = true }"),
            "{crate_dir} must use botscale"
        );
        for forbidden in ["botserver =", "botcore =", "botdocs =", "diesel", "axum"] {
            assert!(
                !manifest.contains(forbidden),
                "{crate_dir} must not pull in {forbidden}"
            );
        }
    }
}
