//! #3383 — offline adapter acceptance: a designer upload becomes executable.
//!
//! The fixture models the exact install sequence: the manifest is stored in
//! the designer schema and signed by the server key, then the reload adapter
//! reads it back from a stub Drive loader. No network, database or HTTP server
//! is involved: `discover_with_adapter` is the same entry point the reload
//! handler calls, and the resulting registry is queried the way `PLUGIN_CALL`
//! does.

use super::*;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

const KEY: &[u8] = b"test-signing-key";

fn key_hex() -> String {
    KEY.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn designer_manifest() -> PluginManifest {
    PluginManifest {
        id: Uuid::parse_str("11111111-1111-1111-1111-111111111111").expect("uuid"),
        name: "sample".to_string(),
        version: "1.0.0".to_string(),
        description: "sample designer plugin".to_string(),
        base_url: "https://api.example.com".to_string(),
        permissions: vec!["plugin:call".to_string()],
        auth_type: AuthType::None,
        auth_vault_path: None,
        functions: vec![super::super::ExposedFunction {
            name: "lookup".to_string(),
            description: "look up one record".to_string(),
            params: vec![super::super::FunctionParam {
                name: "id".to_string(),
                param_type: "string".to_string(),
                description: "record id".to_string(),
                required: true,
            }],
            return_type: "string".to_string(),
            method: None,
            path: None,
        }],
        enabled: true,
        signature: None,
    }
}

fn stored_designer_json(manifest: &mut PluginManifest, key_hex: &str) -> String {
    super::super::sign_manifest(manifest, key_hex).expect("designer manifest signs");
    serde_json::to_string(manifest).expect("designer manifest serializes")
}

fn policy(key_hex: &str) -> runtime::PluginSecurityPolicy {
    runtime::PluginSecurityPolicy {
        allowed_hosts: vec!["api.example.com".to_string()],
        signing_key_hex: Some(key_hex.to_string()),
        work_root: PathBuf::from("/opt/gbo/work"),
    }
}

#[tokio::test]
async fn designer_manifest_registers_through_reload_and_usage_is_recorded() {
    let key_hex = key_hex();
    let bot_id = Uuid::new_v4().to_string();
    let mut designer = designer_manifest();
    let stored = stored_designer_json(&mut designer, &key_hex);
    let registry = Arc::new(runtime::PluginRegistry::with_policy(policy(&key_hex)));

    // Install registers immediately, before any reload.
    register_uploaded(
        &registry,
        &designer,
        &bot_id,
        "plugins/sample.json",
        &key_hex,
    )
    .await
    .expect("install registers");
    assert!(
        registry.get("sample").await.is_some(),
        "install must reach the runtime registry"
    );
    // Simulate a fresh process: only the Drive object survives, so the reload
    // below has to re-derive the runtime manifest from the stored designer JSON.
    registry.unregister("sample").await;
    assert!(registry.get("sample").await.is_none());

    // Stub Drive: the listing names the designer manifest and the loader
    // returns the stored designer JSON, exactly like `state.load_from_drive`.
    let loader = move |_bucket: &str, key: &str| -> Result<String, String> {
        match key {
            "plugins/" => Ok("sample.json\n".to_string()),
            "plugins/sample.json" => Ok(stored.clone()),
            other => Err(format!("unexpected key {other}")),
        }
    };

    let registered = discover_with_adapter(&registry, "bot", &bot_id, &key_hex, loader)
        .await
        .expect("reload scan");
    assert_eq!(registered, 1, "the designer manifest must register");

    let manifest = registry.get("sample").await.expect("registered manifest");
    assert_eq!(manifest.bot_id.as_deref(), Some(bot_id.as_str()));
    assert_eq!(manifest.source_path.as_deref(), Some("plugins/sample.json"));
    assert!(matches!(manifest.authentication, runtime::AuthType::None));
    assert_eq!(manifest.functions.len(), 1);
    assert_eq!(manifest.functions[0].method, DEFAULT_FUNCTION_METHOD);
    assert_eq!(manifest.functions[0].path, "/functions/lookup");
    assert_eq!(manifest.functions[0].parameters[0].name, "id");

    // The runtime gates and request builder now resolve the designer upload.
    let authorized = registry
        .authorize("sample", &bot_id)
        .await
        .expect("registered plugin is authorized");
    let request = authorized
        .build_request("lookup")
        .await
        .expect("runtime request is built");
    assert_eq!(request.url, "https://api.example.com/functions/lookup");
    assert_eq!(request.method, "POST");
    assert!(
        registry.authorize("sample", "another-bot").await.is_err(),
        "the derived bot scope stays enforced"
    );

    // `PLUGIN_CALL` uses this same usage API after every invocation.
    registry.record_call("sample", &bot_id, "lookup", None);
    let stats = registry
        .usage_snapshot()
        .remove("sample")
        .expect("usage recorded");
    assert_eq!(stats.calls, 1);
    assert_eq!(stats.failures, 0);
    assert_eq!(stats.functions.get("lookup"), Some(&1));
    assert_eq!(stats.bots.get(bot_id.as_str()), Some(&1));
    assert!(stats.last_success_at.is_some());
}

#[tokio::test]
async fn install_registers_same_runtime_shape_without_waiting_for_reload() {
    let key_hex = key_hex();
    let bot_id = Uuid::new_v4().to_string();
    let designer = designer_manifest();
    let registry = Arc::new(runtime::PluginRegistry::with_policy(policy(&key_hex)));

    register_uploaded(
        &registry,
        &designer,
        &bot_id,
        "plugins/sample.json",
        &key_hex,
    )
    .await
    .expect("upload registers");

    let manifest = registry.get("sample").await.expect("registered manifest");
    assert_eq!(manifest.name, "sample");
    assert_eq!(manifest.bot_id.as_deref(), Some(bot_id.as_str()));
    assert_eq!(manifest.source_path.as_deref(), Some("plugins/sample.json"));
    assert_eq!(manifest.functions[0].path, "/functions/lookup");
}

#[test]
fn auth_type_and_explicit_http_shape_are_mapped() {
    let mut bearer = designer_manifest();
    bearer.auth_type = AuthType::Bearer;
    bearer.auth_vault_path = Some("secret/plugins/sample".to_string());
    bearer.functions[0].method = Some("get".to_string());
    bearer.functions[0].path = Some("/v1/lookup".to_string());

    let mapped =
        designer_to_runtime(&bearer, "bot-1", "plugins/sample.json").expect("bearer manifest maps");
    assert!(matches!(
        mapped.authentication,
        runtime::AuthType::BearerToken
    ));
    assert_eq!(mapped.functions[0].method, "GET");
    assert_eq!(mapped.functions[0].path, "/v1/lookup");
    assert_eq!(mapped.bot_id.as_deref(), Some("bot-1"));
    assert_eq!(mapped.source_path.as_deref(), Some("plugins/sample.json"));

    let mut api_key = designer_manifest();
    api_key.auth_type = AuthType::ApiKey;
    api_key.auth_vault_path = Some("secret/plugins/sample".to_string());
    let mapped = designer_to_runtime(&api_key, "bot-1", "plugins/sample.json")
        .expect("api-key manifest maps");
    match mapped.authentication {
        runtime::AuthType::ApiKey { header_name } => {
            assert_eq!(header_name, DEFAULT_API_KEY_HEADER);
        }
        other => panic!("expected an API key header, got {other:?}"),
    }

    let mut basic = designer_manifest();
    basic.auth_type = AuthType::Basic;
    basic.auth_vault_path = Some("secret/plugins/sample".to_string());
    let mapped =
        designer_to_runtime(&basic, "bot-1", "plugins/sample.json").expect("basic manifest maps");
    assert!(matches!(
        mapped.authentication,
        runtime::AuthType::BasicAuth
    ));
}

#[test]
fn unsafe_or_incomplete_http_shape_is_rejected() {
    let mut no_vault = designer_manifest();
    no_vault.auth_type = AuthType::Bearer;
    assert!(
        designer_to_runtime(&no_vault, "bot-1", "plugins/sample.json").is_err(),
        "authenticated plugins without a Vault path must be rejected"
    );

    let mut unsafe_name = designer_manifest();
    unsafe_name.functions[0].name = "look up".to_string();
    assert!(
        designer_to_runtime(&unsafe_name, "bot-1", "plugins/sample.json").is_err(),
        "a synthesized path must not contain whitespace"
    );

    let mut bad_path = designer_manifest();
    bad_path.functions[0].path = Some("../secrets".to_string());
    assert!(
        designer_to_runtime(&bad_path, "bot-1", "plugins/sample.json").is_err(),
        "an explicit path must stay relative to the plugin base URL"
    );

    let mut bad_method = designer_manifest();
    bad_method.functions[0].method = Some("TRACE".to_string());
    assert!(
        designer_to_runtime(&bad_method, "bot-1", "plugins/sample.json").is_err(),
        "an unsupported method must not be synthesized"
    );
}
