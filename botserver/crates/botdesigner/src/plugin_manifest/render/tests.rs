use super::*;
use crate::plugin_manifest::{AuthType, ExposedFunction, FunctionParam};
use std::collections::HashMap;
use uuid::Uuid;

fn entry(enabled: bool) -> PluginStateEntry {
    PluginStateEntry {
        manifest: PluginManifest {
            id: Uuid::nil(),
            name: "sample".to_string(),
            version: "1.0.0".to_string(),
            description: "sample".to_string(),
            base_url: "https://api.example.com".to_string(),
            permissions: vec!["plugin:call".to_string()],
            auth_type: AuthType::None,
            auth_vault_path: None,
            functions: vec![ExposedFunction {
                name: "ping".to_string(),
                description: "ping the service".to_string(),
                params: vec![FunctionParam {
                    name: "text".to_string(),
                    param_type: "string".to_string(),
                    description: "payload".to_string(),
                    required: false,
                }],
                return_type: "string".to_string(),
                method: None,
                path: None,
            }],
            enabled,
            signature: None,
        },
        source_bucket: "bot".to_string(),
        last_loaded: "2026-01-01T00:00:00Z".to_string(),
    }
}

#[test]
fn list_marks_signing_and_upload_outcome() {
    let usage = HashMap::new();
    let registered = HashSet::new();
    let plugins = vec![entry(false)];
    let missing = render_list(
        &plugins,
        &ListContext {
            signing_configured: false,
            usage: &usage,
            registered: &registered,
        },
        None,
    );
    assert!(missing.contains(r#"data-signing="missing""#));
    assert!(missing.contains(r#"data-support="supported""#));
    assert!(!missing.contains("data-plugin-upload"));

    let installed = render_list(
        &plugins,
        &ListContext {
            signing_configured: true,
            usage: &usage,
            registered: &registered,
        },
        Some("installed"),
    );
    assert!(installed.contains(r#"data-plugin-upload="installed""#));
    assert!(installed.contains(r#"data-signing="configured""#));
}

#[test]
fn card_exposes_verifiable_capabilities() {
    let usage = HashMap::new();
    let mut registered = HashSet::new();
    registered.insert("sample".to_string());
    let html = render_list(
        &[entry(false)],
        &ListContext {
            signing_configured: true,
            usage: &usage,
            registered: &registered,
        },
        None,
    );
    assert!(html.contains(r#"data-plugin-installed="signed""#));
    assert!(html.contains(r#"data-plugin-runtime="registered""#));
    assert!(html.contains(r#"data-plugin-status="disabled""#));
    assert!(html.contains(r#"data-plugin-functions="ping""#));
    assert!(html.contains(r#"data-plugin-permissions="plugin:call""#));
}

#[test]
fn signing_missing_panel_is_marked_denied() {
    let panel = signing_missing_panel("blocked");
    assert!(panel.contains(r#"data-plugin-upload="denied""#));
    assert!(panel.contains(r#"data-support="supported""#));
    assert!(panel.contains(r#"data-signing="missing""#));
    assert!(panel.contains("Plugin signing is not configured"));
}
