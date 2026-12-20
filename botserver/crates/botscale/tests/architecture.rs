//! Static architectural guard for the #4546 crate hierarchy.
//!
//! Contract crates stay dependency-light and never depend on the botserver
//! monolith or database/document engines. Role executables depend only on
//! contracts and runtime libraries. Only the HTTP gateway links bothttp_runtime.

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
        assert_eq!(
            manifest.contains("package = \"botserver\""),
            bin == "botgateway",
            "only the gateway should link the botserver HTTP library"
        );
        assert_eq!(manifest.contains("botui ="), bin == "botrealtime");
        for forbidden in ["botserver =", "botcore =", "botdocs =", "diesel", "axum"] {
            assert!(
                !manifest.contains(forbidden),
                "{crate_dir} must not pull in {forbidden}"
            );
        }
    }
}

#[test]
fn new_scale_crates_are_workspace_members() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let manifest = fs::read_to_string(root.join("Cargo.toml"))
        .unwrap_or_else(|error| panic!("workspace Cargo.toml: {error}"));
    for member in [
        "botserver/crates/botcontracts",
        "botserver/crates/botcontracts-auth",
        "botserver/crates/botcontracts-storage",
        "botserver/crates/botcontracts-events",
        "botserver/crates/botcontracts-ai",
        "botserver/crates/botscale",
        "botserver/crates/botscale-pg",
        "botserver/crates/botroleengines",
        "botserver/crates/botgateway",
        "botserver/crates/botrealtime-role",
        "botserver/crates/botoffice",
        "botserver/crates/botagents",
        "botserver/crates/botinference",
        "botserver/crates/botvibe-control",
        "botserver/crates/botvibe-host",
        "botserver/crates/botmail",
        "botserver/crates/botscheduler",
        "botserver/crates/botintegrationworker",
    ] {
        assert!(
            manifest.contains(&format!("\"{member}\"")),
            "{member} must be listed in workspace members"
        );
    }
}

#[test]
fn role_engine_adapters_isolate_heavy_application_dependencies() {
    let manifest = crate_manifest("botroleengines");
    for (dependency, feature) in [
        ("botdocs", "office"),
        ("botllm", "inference"),
        ("botemail", "mail"),
        ("botautomation", "agents"),
        ("botintegrations", "integrations"),
    ] {
        assert!(
            manifest.contains(&format!("{dependency} = {{ workspace = true, features = [\"mail\"], optional = true }}"))
                || manifest.contains(&format!("{dependency} = {{ workspace = true, optional = true }}")),
            "botroleengines must keep {dependency} optional for the {feature} feature"
        );
        assert!(
            manifest.contains(&format!("{feature} = [")),
            "botroleengines must define the {feature} feature"
        );
    }
    for (crate_dir, feature) in [
        ("botoffice", "office"),
        ("botinference", "inference"),
        ("botmail", "mail"),
        ("botagents", "agents"),
        ("botintegrationworker", "integrations"),
    ] {
        let role = crate_manifest(crate_dir);
        assert!(
            role.contains(&format!(
                "botroleengines = {{ workspace = true, features = [\"{feature}\"] }}"
            )),
            "{crate_dir} must enable only its own role engine feature"
        );
        for forbidden in ["botdocs =", "botcore =", "diesel", "axum"] {
            assert!(!role.contains(forbidden), "{crate_dir} must keep {forbidden} out");
        }
    }
}
