//! Offline Rust botcheck regression for issue #4521:
//! Rust/Cargo Vibe apps resolve to a real Cargo package/bin target, monorepo
//! overrides select the crate and start command, and Cargo/unsupported projects
//! are refused instead of falling through to the generated static server.

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/web_entry.rs"]
mod web_entry;

use web_entry::{resolve_web_entry, resolve_web_entry_with_config, RunConfig};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn f(path: &str) -> Value {
    json!({ "path": path, "content": [1, 2, 3] })
}

fn text_file(path: &str, content: &str) -> Value {
    let bytes: Vec<Value> = content.bytes().map(|byte| json!(byte)).collect();
    json!({ "path": path, "content": bytes })
}

#[test]
fn rust_starter_package_resolves_to_its_release_binary() {
    let files = vec![
        text_file(
            "Cargo.toml",
            "[package]\nname = \"rust-starter\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        f("src/main.rs"),
    ];
    let resolved = resolve_web_entry(&files);
    assert!(resolved.is_rust, "Cargo package must resolve as Rust");
    assert!(!resolved.needs_static_fallback, "Cargo repo is not static");
    assert!(resolved.unsupported_reason.is_none());
    assert_eq!(resolved.entry, "target/release/rust-starter");
    assert_eq!(resolved.manifest.as_deref(), Some("Cargo.toml"));
    assert_eq!(resolved.package_dir.as_deref(), Some("."));
}

#[test]
fn cargo_workspace_is_not_misclassified_as_static() {
    let files = vec![
        text_file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"apps/rust-starter\", \"apps/other\", \"crates/lib-one\"]\n",
        ),
        text_file(
            "apps/rust-starter/Cargo.toml",
            "[package]\nname = \"rust-starter\"\nversion = \"0.1.0\"\n",
        ),
        f("apps/rust-starter/src/main.rs"),
        text_file(
            "apps/other/Cargo.toml",
            "[package]\nname = \"other\"\nversion = \"0.1.0\"\n",
        ),
        f("apps/other/src/main.rs"),
        text_file(
            "crates/lib-one/Cargo.toml",
            "[package]\nname = \"lib-one\"\nversion = \"0.1.0\"\n",
        ),
        f("crates/lib-one/src/lib.rs"),
    ];
    let resolved = resolve_web_entry(&files);
    assert!(
        !resolved.needs_static_fallback,
        "Cargo workspace must never deploy as static fallback"
    );
    assert!(
        resolved
            .unsupported_reason
            .as_deref()
            .unwrap_or("")
            .contains("multiple crates"),
        "ambiguous workspace must be refused explicitly: {:?}",
        resolved.unsupported_reason
    );
    assert!(resolved.entry.is_empty());
}

#[test]
fn workspace_overrides_select_crate_and_start_command() {
    let files = vec![
        text_file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"services/api\", \"services/worker\"]\n",
        ),
        text_file(
            "services/api/Cargo.toml",
            "[package]\nname = \"api\"\nversion = \"0.1.0\"\n",
        ),
        f("services/api/src/main.rs"),
        text_file(
            "services/worker/Cargo.toml",
            "[package]\nname = \"worker\"\nversion = \"0.1.0\"\n",
        ),
        f("services/worker/src/main.rs"),
    ];
    let config = RunConfig::from_parts(
        Some("rust".to_string()),
        &json!({
            "package_dir": "services/api",
            "start_command": "cargo run --release --bin api"
        }),
    );
    let resolved = resolve_web_entry_with_config(&files, &config);
    assert!(resolved.is_rust);
    assert!(resolved.unsupported_reason.is_none());
    assert_eq!(
        resolved.manifest.as_deref(),
        Some("services/api/Cargo.toml")
    );
    assert_eq!(resolved.package_dir.as_deref(), Some("services/api"));
    assert_eq!(resolved.entry, "target/release/api");
    assert_eq!(
        resolved.start_command.as_deref(),
        Some("cargo run --release --bin api")
    );
}

#[test]
fn single_runnable_member_of_a_workspace_is_selected() {
    let files = vec![
        text_file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n",
        ),
        text_file(
            "crates/domain/Cargo.toml",
            "[package]\nname = \"domain\"\nversion = \"0.1.0\"\n",
        ),
        f("crates/domain/src/lib.rs"),
        text_file(
            "crates/server/Cargo.toml",
            "[package]\nname = \"server\"\nversion = \"0.1.0\"\n",
        ),
        f("crates/server/src/main.rs"),
    ];
    let resolved = resolve_web_entry(&files);
    assert!(resolved.is_rust, "{:?}", resolved.unsupported_reason);
    assert!(resolved.unsupported_reason.is_none());
    assert_eq!(resolved.package_dir.as_deref(), Some("crates/server"));
    assert_eq!(resolved.entry, "target/release/server");
}

#[test]
fn unsupported_projects_are_refused_not_served_as_static() {
    let go = vec![text_file("go.mod", "module example.com/demo\n"), f("main.go")];
    let resolved = resolve_web_entry(&go);
    assert!(!resolved.needs_static_fallback);
    assert!(resolved
        .unsupported_reason
        .as_deref()
        .unwrap_or("")
        .contains("Go project"));

    let library_only = vec![
        text_file(
            "Cargo.toml",
            "[package]\nname = \"lib-only\"\nversion = \"0.1.0\"\n",
        ),
        f("src/lib.rs"),
    ];
    let resolved = resolve_web_entry(&library_only);
    assert!(!resolved.needs_static_fallback);
    assert!(resolved
        .unsupported_reason
        .as_deref()
        .unwrap_or("")
        .contains("no binary target"));

    let static_only = resolve_web_entry(&[f("index.html"), f("style.css")]);
    assert!(static_only.needs_static_fallback);
    assert!(static_only.unsupported_reason.is_none());
}

#[test]
fn runtime_sources_and_templates_support_rust_end_to_end() {
    let web_entry = read_repo("botserver/crates/botvibe/src/vm_incus/web_entry.rs");
    let resolve = read_repo("botserver/crates/botvibe/src/vm_incus/web_entry_resolve.rs");
    let rust_entry = read_repo("botserver/crates/botvibe/src/vm_incus/rust_entry.rs");
    let deploy = read_repo("botserver/crates/botvibe/src/vm_incus/run_deploy.rs");
    let health = read_repo("botserver/crates/botvibe/src/vm_incus/run_health.rs");
    let gateway = read_repo("botserver/crates/botdeployment/src/gateway_runtime.rs");
    let templates = read_repo("botserver/crates/botvibe/src/templates.rs");
    let template_rust = read_repo("botserver/crates/botvibe/src/templates_rust.rs");
    let starter_main = read_repo("bottemplates/apps/rust-starter/src/main.rs");
    let ui = read_repo("botui/ui/suite/vibe/vibe-new-project.js");

    assert!(web_entry.contains("is_rust"));
    assert!(web_entry.contains("unsupported_reason"));
    assert!(resolve.contains("Rust/Cargo project is not runnable"));
    assert!(rust_entry.contains("resolve_rust_plan"));
    assert!(rust_entry.contains("Cargo workspace contains multiple crates"));
    assert!(deploy.contains("if let Some(reason) = &resolved.unsupported_reason"));
    assert!(deploy.contains("exec_start_program_line"));
    assert!(health.contains("cargo"));
    assert!(health.contains("--manifest-path"));
    assert!(health.contains("--target-dir"));

    assert!(gateway.contains("RUNTIME=\"rust\""));
    assert!(gateway.contains("cargo build --release"));
    assert!(gateway.contains("not runnable by any supported runtime"));
    assert!(gateway.contains("set the crate/package directory and start command"));

    assert!(templates.contains("fw == \"rust\""));
    assert!(templates.contains("Cargo.toml"));
    assert!(template_rust.contains("RUST_CARGO_TOML"));
    assert!(template_rust.contains("TcpListener"));
    assert!(template_rust.contains("PORT"));
    assert!(starter_main.contains("TcpListener"));
    assert!(starter_main.contains("/health"));
    assert!(starter_main.contains("PORT"));

    assert!(ui.contains("apps: [\"node\", \"python\", \"rust\"]"));
    assert!(ui.contains("vnpPackageDir"));
    assert!(ui.contains("vnpStartCommand"));
}

#[test]
fn locale_catalogs_cover_rust_runtime_and_monorepo_overrides() {
    let keys = [
        "vibe-new-app-runtime",
        "vibe-np-dir-label",
        "vibe-np-dir-placeholder",
        "vibe-np-start-label",
        "vibe-np-start-placeholder",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read_repo(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in keys {
            let needle = format!("\n{key} = ");
            assert!(
                catalog.contains(&needle),
                "{locale} is missing key {key}"
            );
        }
        let runtime_line = catalog
            .lines()
            .find(|line| line.starts_with("vibe-new-app-runtime = "))
            .unwrap_or("");
        assert!(
            runtime_line.contains("Rust"),
            "{locale} runtime summary must mention Rust: {runtime_line}"
        );
    }
}

#[test]
fn recursive_workspace_members_respect_excluded_packages() {
    let files = vec![
        text_file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/**/server\"]\nexclude = [\"crates/old/beta/server\"]\n",
        ),
        text_file("crates/api/v2/server/Cargo.toml", "[package]\nname = \"server\"\n"),
        f("crates/api/v2/server/src/main.rs"),
        text_file("crates/old/beta/server/Cargo.toml", "[package]\nname = \"legacy\"\n"),
        f("crates/old/beta/server/src/main.rs"),
        text_file("crates/api/client/Cargo.toml", "[package]\nname = \"client\"\n"),
        f("crates/api/client/src/main.rs"),
    ];
    let resolved = resolve_web_entry(&files);
    assert!(resolved.is_rust, "{:?}", resolved.unsupported_reason);
    assert_eq!(resolved.package_dir.as_deref(), Some("crates/api/v2/server"));
    assert_eq!(resolved.entry, "target/release/server");
}
