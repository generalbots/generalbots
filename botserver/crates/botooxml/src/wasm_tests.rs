use crate::{DeclaredFormat, DocumentFormat, EnvelopeKind, Limits};

#[test]
fn wasm_manifest_pins_pure_rust_miniz_oxide_and_lib_only_contract() {
    let crate_manifest = include_str!("../Cargo.toml");
    let workspace_manifest = include_str!("../../../../Cargo.toml");

    assert!(
        workspace_manifest.contains(
            "flate2 = { version = \"1.0\", default-features = false, features = [\"miniz_oxide\"] }"
        ),
        "workspace flate2 must pin the explicit pure-Rust miniz_oxide backend"
    );
    assert!(
        crate_manifest.contains(
            "flate2 = { workspace = true, features = [\"miniz_oxide\"] }"
        ),
        "botooxml must explicitly select the pure-Rust miniz_oxide backend"
    );
    assert!(
        crate_manifest.contains("crate-type = [\"rlib\", \"cdylib\"]"),
        "normal rlib plus target-gated wasm cdylib crate types must stay declared"
    );
    assert!(crate_manifest.contains("default = []"));
    assert!(!crate_manifest.contains("[target."));
    assert!(!crate_manifest.contains("libz-sys"));
    assert!(!crate_manifest.contains("libz-ng-sys"));
    assert!(!crate_manifest.lines().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("wasm-bindgen") || trimmed.starts_with("wasm_bindgen")
    }));
}

#[test]
fn wasm_module_is_target_gated_and_normal_lib_exports_stay_available() {
    let lib_source = include_str!("lib.rs");
    assert!(lib_source.contains(
        "#[cfg(target_arch = \"wasm32\")]\npub mod wasm;"
    ));
    assert!(!lib_source.contains("#[cfg(not(target_arch = \"wasm32\"))]"));

    let mut pending_cfg: Option<String> = None;
    for raw in lib_source.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with("#[") {
            if line.starts_with("#[cfg(") {
                pending_cfg = Some(line.to_string());
            }
            continue;
        }
        if line.starts_with("pub mod ") || line.starts_with("pub use ") {
            if let Some(attribute) = pending_cfg.take() {
                assert_eq!(
                    (attribute.as_str(), line),
                    ("#[cfg(target_arch = \"wasm32\")]", "pub mod wasm;"),
                    "only the wasm ABI module may gate a crate-root export"
                );
            }
        } else {
            pending_cfg = None;
        }
    }
    for required in [
        "pub mod bridge;",
        "pub mod compare;",
        "pub mod display_list;",
        "pub mod edit;",
        "pub mod error;",
        "pub mod fixture;",
        "pub mod format;",
        "pub mod gantt;",
        "pub mod input;",
        "pub mod limits;",
        "pub mod opc;",
        "pub mod pagination;",
        "pub mod report;",
        "pub mod scene;",
        "pub mod sha256;",
        "pub mod text;",
        "pub mod transaction;",
        "pub mod units;",
        "pub mod verify;",
        "pub mod viewport;",
        "pub mod xml;",
        "pub mod zip;",
    ] {
        assert!(lib_source.contains(required), "missing root export {required}");
    }

    let limits = Limits::default();
    assert_eq!(crate::detect_envelope(b"<r/>"), EnvelopeKind::Xml);
    assert_eq!(crate::sha256(b"abc").len(), 32);
    assert!(crate::validate_envelope(b"<r/>", DeclaredFormat::Xml, &limits).is_ok());
    assert_eq!(crate::SCHEMA_VERSION, 1);
    assert_eq!(crate::bridge::BRIDGE_PROTOCOL_VERSION, 1);
    assert!(!DocumentFormat::Xml.is_package());
    assert!(DocumentFormat::Docx.is_package());
}

#[test]
fn wasm_abi_exports_are_bounded_gated_and_free_of_host_apis() {
    let wasm_source = include_str!("wasm.rs");
    for export in [
        "pub extern \"C\" fn gb_bridge_protocol_version",
        "pub extern \"C\" fn gb_alloc",
        "pub extern \"C\" fn gb_free",
        "pub extern \"C\" fn gb_process",
        "pub extern \"C\" fn gb_display_list_digest",
        "pub extern \"C\" fn gb_reset",
        "pub extern \"C\" fn gb_replace_formatted_range",
        "pub extern \"C\" fn gb_gantt_preview_drag",
        "pub extern \"C\" fn gb_gantt_render",
    ] {
        assert!(wasm_source.contains(export), "missing WASM ABI export {export}");
    }
    assert!(wasm_source.contains("MAX_BRIDGE_MESSAGE_BYTES"));
    assert!(wasm_source.contains("MAX_DISPLAY_LIST_MESSAGE_BYTES"));
    assert!(wasm_source.contains("display_list_parity_payload"));
    assert!(!wasm_source.contains("wasm_bindgen"));
    assert!(!wasm_source.contains("wasm-bindgen"));
    assert!(!wasm_source.contains("std::fs::"));
    assert!(!wasm_source.contains("std::net::"));
    assert!(!wasm_source.contains("std::process::"));
    assert!(!wasm_source.contains("std::env::"));
    assert!(!wasm_source.contains("std::thread::"));
    assert!(!wasm_source.contains("std::time::"));
    assert!(!wasm_source.contains("#[cfg(not(target_arch = \"wasm32\"))]"));
}

#[test]
fn ci_workflow_runs_botooxml_wasm32_check_and_script_covers_exports() {
    let workflow = include_str!("../../../../.github/workflows/ci.yml");
    for required in [
        "botooxml-wasm:",
        "cache-scope: botooxml-wasm",
        "rustup target add wasm32-unknown-unknown",
        "cargo check --locked -p botooxml --target wasm32-unknown-unknown",
        "node botserver/crates/botooxml/scripts/check_wasm_readiness.js",
    ] {
        assert!(workflow.contains(required), "CI workflow missing {required}");
    }
    let wasm_source = include_str!("wasm.rs");
    let script = include_str!("../scripts/check_wasm_readiness.js");
    for export in [
        "gb_bridge_protocol_version",
        "gb_alloc",
        "gb_free",
        "gb_process",
    ] {
        assert!(
            wasm_source.contains(&format!("pub extern \"C\" fn {export}")),
            "missing WASM ABI export {export}"
        );
        assert!(script.contains(export), "script does not cover {export}");
    }
    for optional in ["gb_reset", "gb_display_list_digest", "gb_gantt_preview_drag", "gb_gantt_render"] {
        assert!(script.contains(optional), "script does not recognize {optional}");
    }
}
