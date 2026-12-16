//! #3383 — offline end-to-end proof for `PLUGIN_CALL`.
//!
//! This drives the same `call_and_record` entry point the registered Rhai
//! keyword uses, from discovery (`discover_from_loader`) through the signed
//! registry's `authorize`, request building, the stub transport and the usage
//! telemetry. Nothing here touches the network: [`StubTransport`] replaces
//! [`crate::keywords::plugin_call::ReqwestTransport`].
//!
//! Covered chain: manifest JSON → discovery gates → registered manifest →
//! bot-scoped lookup → authorized function → HTTP request → response string →
//! `PluginCallStats` (calls/bots/functions/last success). A missing function
//! and an unknown plugin are then used to prove denials are recorded too.

use super::*;
use std::path::PathBuf;
use std::sync::Mutex;
use uuid::Uuid;

const KEY: &[u8] = b"test-signing-key";
const PLUGIN_JSON_KEY: &str = "plugins/sample.json";

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn policy(key_hex: &str) -> plugin::PluginSecurityPolicy {
    plugin::PluginSecurityPolicy {
        allowed_hosts: vec!["api.example.com".to_string()],
        signing_key_hex: Some(key_hex.to_string()),
        work_root: PathBuf::from("/opt/gbo/work"),
    }
}

fn signed_manifest_json(bot_id: Uuid, key_hex: &str) -> String {
    let mut manifest = plugin::PluginManifest {
        id: Uuid::new_v4(),
        name: "sample".to_string(),
        version: "1.0.0".to_string(),
        base_url: "https://api.example.com".to_string(),
        description: Some("offline fixture".to_string()),
        permissions: vec![plugin::PLUGIN_CALL_PERMISSION.to_string()],
        authentication: plugin::AuthType::None,
        functions: vec![plugin::ExposedFunction {
            name: "lookup".to_string(),
            description: Some("Look up one record".to_string()),
            method: "GET".to_string(),
            path: "/lookup".to_string(),
            request_body: None,
            parameters: Vec::new(),
        }],
        bot_id: Some(bot_id.to_string()),
        auth_vault_path: None,
        source_path: Some(PLUGIN_JSON_KEY.to_string()),
        signature: None,
    };
    let canonical = manifest.canonical_json().expect("canonical manifest");
    manifest.signature = Some(
        plugin::sign_manifest_json_with_hex_key(&canonical, key_hex).expect("manifest signature"),
    );
    serde_json::to_string(&manifest).expect("serialize manifest")
}

fn user(bot_id: Uuid) -> UserSession {
    let now = chrono::Utc::now();
    UserSession {
        id: Uuid::new_v4(),
        user_id: "user-1".to_string(),
        bot_id,
        title: "plugin_call offline".to_string(),
        answer_mode: 0,
        context_data: serde_json::json!({}),
        current_tool: None,
        message_count: 0,
        total_tokens: 0,
        created_at: now,
        updated_at: now,
        last_activity: now,
        tenant_id: None,
        active_email_account_id: None,
        branch_id: Uuid::new_v4(),
        session_id: None,
        data: None,
        expires_at: None,
        locked: false,
        lock_pin_hash: None,
    }
}

/// Stub transport: records the outgoing request and returns a fixed body.
struct StubTransport {
    response: String,
    seen: Mutex<Option<plugin::PluginRequest>>,
}

impl StubTransport {
    fn new(response: &str) -> Self {
        Self {
            response: response.to_string(),
            seen: Mutex::new(None),
        }
    }

    fn last_request(&self) -> plugin::PluginRequest {
        self.seen
            .lock()
            .expect("stub transport lock")
            .clone()
            .expect("transport was not called")
    }
}

impl PluginTransport for StubTransport {
    fn send<'a>(&'a self, request: plugin::PluginRequest) -> TransportFuture<'a> {
        *self.seen.lock().expect("stub transport lock") = Some(request);
        let response = self.response.clone();
        Box::pin(async move { Ok(response) })
    }
}

#[test]
fn plugin_call_runs_offline_from_discovery_to_usage_telemetry() {
    let key_hex = hex_encode(KEY);
    let bot_id = Uuid::new_v4();
    let manifest_json = signed_manifest_json(bot_id, &key_hex);
    let registry = Arc::new(plugin::PluginRegistry::with_policy(policy(&key_hex)));

    // 1. Discovery: the same loader the Plugin Manager reload uses parses the
    //    manifest and registers it only after signature/host/work-dir gates.
    let registered = {
        let runtime = tokio::runtime::Runtime::new().expect("discovery runtime");
        runtime
            .block_on(plugin::discover_from_loader(
                &registry,
                "bucket",
                move |_bucket: &str, key: &str| match key {
                    "plugins/" => Ok(format!("{PLUGIN_JSON_KEY}\n")),
                    PLUGIN_JSON_KEY => Ok(manifest_json.clone()),
                    other => Err(format!("unexpected key {other}")),
                },
            ))
            .expect("discovery scan")
    };
    assert_eq!(registered, 1, "the signed manifest must be discovered");
    let runtime = tokio::runtime::Runtime::new().expect("lookup runtime");
    assert!(
        runtime.block_on(registry.get("sample")).is_some(),
        "discovery must leave the manifest in the runtime registry"
    );
    assert!(
        registry.usage_snapshot().is_empty(),
        "installation alone must not count as usage"
    );

    // 2. Invocation through the same entry point the Rhai keyword calls.
    let caller = user(bot_id);
    let stub = StubTransport::new(r#"{"ok":true,"item":"x"}"#);
    let result = call_and_record(&registry, &caller, "sample", "lookup", &stub);
    assert_eq!(result, r#"{"ok":true,"item":"x"}"#, "stub body is returned");

    let request = stub.last_request();
    assert_eq!(request.url, "https://api.example.com/lookup");
    assert_eq!(request.method, "GET");
    assert_eq!(request.function_name, "lookup");
    assert_eq!(
        request.headers.get("Content-Type").map(String::as_str),
        Some("application/json")
    );

    // 3. Usage telemetry: the manager can now say who called what.
    let stats = registry
        .usage_snapshot()
        .remove("sample")
        .expect("usage recorded for sample");
    assert_eq!(stats.calls, 1);
    assert_eq!(stats.failures, 0);
    let bot = bot_id.to_string();
    assert_eq!(stats.bots.get(bot.as_str()), Some(&1));
    assert_eq!(stats.functions.get("lookup"), Some(&1));
    assert_eq!(stats.last_bot_id.as_deref(), Some(bot.as_str()));
    assert_eq!(stats.last_function.as_deref(), Some("lookup"));
    assert!(stats.last_call_at.is_some());
    assert!(stats.last_success_at.is_some());
    assert!(stats.last_error.is_none());
    assert!(stats.last_error_at.is_none());
}

#[test]
fn plugin_call_records_denied_calls_as_failures() {
    let key_hex = hex_encode(KEY);
    let bot_id = Uuid::new_v4();
    let manifest_json = signed_manifest_json(bot_id, &key_hex);
    let registry = Arc::new(plugin::PluginRegistry::with_policy(policy(&key_hex)));
    {
        let runtime = tokio::runtime::Runtime::new().expect("discovery runtime");
        runtime
            .block_on(plugin::discover_from_loader(
                &registry,
                "bucket",
                move |_bucket: &str, key: &str| match key {
                    "plugins/" => Ok(format!("{PLUGIN_JSON_KEY}\n")),
                    PLUGIN_JSON_KEY => Ok(manifest_json.clone()),
                    other => Err(format!("unexpected key {other}")),
                },
            ))
            .expect("discovery scan");
    }

    let caller = user(bot_id);
    let stub = StubTransport::new("unused");

    // A function the signed manifest does not expose: authorize passes, the
    // request cannot be built, and the failure is attributed to the plugin.
    let missing_fn = call_and_record(&registry, &caller, "sample", "missing", &stub);
    assert_eq!(missing_fn, "PluginError: plugin request could not be built");

    // A plugin that is not registered at all: recorded under its own name so
    // the manager can distinguish it from an installed-but-unused manifest.
    let unknown = call_and_record(&registry, &caller, "absent", "lookup", &stub);
    assert_eq!(unknown, "PluginError: plugin is not authorized");

    let usage = registry.usage_snapshot();
    let sample = usage.get("sample").expect("sample denial recorded");
    assert_eq!(sample.calls, 1);
    assert_eq!(sample.failures, 1);
    assert_eq!(
        sample.last_error.as_deref(),
        Some("plugin request could not be built")
    );
    assert!(sample.last_error_at.is_some());

    let absent = usage.get("absent").expect("unknown plugin denial recorded");
    assert_eq!(absent.calls, 1);
    assert_eq!(absent.failures, 1);
    assert_eq!(
        absent.last_error.as_deref(),
        Some("plugin is not authorized")
    );
}
