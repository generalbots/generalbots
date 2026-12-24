//! Generic `api.exec` executor — the VBA-style "drive any app" surface.
//!
//! Any registered REST endpoint (`endpoint_inventory::all_routes()`) can be
//! invoked from chat on ANY channel (web, WhatsApp, Telegram, ...) by running
//! the derived command or the raw `api.exec` command. The executor mints a
//! user-scoped JWT (same user as the session), then performs a loopback HTTP
//! request to the running server — so it goes through the exact same auth,
//! RBAC and CSRF layers as the browser, without hard-coding per-app logic.
//!
//! Security model:
//! - The endpoint must be a registered route (never an arbitrary path).
//! - Bearer-token requests are CSRF-exempt by design (see csrf.rs).
//! - RBAC: admin-only endpoints are denied for non-admin users (checked both
//!   here and re-enforced by the auth middleware on the loopback hop).
//! - Path params (`:id`) are substituted from a bounded allowlist of keys, and
//!   each value must be a single URL segment (no `/`, `\`, `.`, `%`, control or
//!   non-ASCII characters) — see the `api_exec_path` module.
//! - The registered-route and admin-only checks run on the RFC 3986 normalized
//!   path, and that exact string is the one sent (#3180).
//! - Response bodies are size-truncated to avoid flooding the chat.

use std::sync::Arc;

use botcore::shared::state::AppState;
use serde_json::{json, Value};
use uuid::Uuid;

#[path = "api_exec_path.rs"]
mod api_exec_path;

use api_exec_path::{loopback_url, resolve_path};

/// Max response body size forwarded to the LLM (bytes).
const MAX_BODY: usize = 60_000;

/// Allowed path-param substitution keys (whitelist, not arbitrary injection).
const ALLOWED_PARAM_KEYS: &[&str] = &[
    "id",
    "item_id",
    "record_id",
    "user_id",
    "bot_id",
    "session_id",
    "team_id",
    "project_id",
    "task_id",
    "ticket_id",
    "invoice_id",
    "order_id",
    "campaign_id",
    "check_id",
    "issue_id",
    "verification_id",
    "rule_id",
    "account_id",
    "run_id",
    "enrollment_id",
    "channel_id",
    "conversation_id",
    "minute_id",
    "recording_id",
    "workspace_id",
    "page_id",
    "file_id",
    "deployment_id",
    "connector_id",
    "source_id",
    "note_id",
    "deck_id",
    "doc_id",
    "report_id",
    "event_id",
    "meeting_id",
    "room_id",
    "story_id",
    "incident_id",
    "product_id",
    "media_id",
    "queue_id",
    "agent_id",
    "group_id",
    "role_id",
    "case_id",
    "audit_id",
    "entry_id",
    "transaction_id",
    "deal_id",
    "employee_id",
    "post_id",
    "canvas_id",
    "board_id",
    "plan_id",
    "okr_id",
    "course_id",
    "message_id",
    "calendar_id",
    "camera_id",
    "clip_id",
    "export_id",
    "layer_id",
    "recording_id",
    "job_id",
    // #3104 — the migration importer and the translation workspace address
    // their records by these names; without them `api.exec` answered "path
    // param is not allowed" for a route the catalog had just proposed.
    "import_id",
    "segment_id",
    "glossary_id",
    "version",
    "folder_id",
    "category_id",
    "price_list_id",
    // #3330 — versioned reviewer prompts are addressed by slug.
    "slug",
];

/// Executes `method path` with a JSON body/query against the running server,
/// authenticated as the given user. Returns the parsed JSON response.
pub async fn exec_endpoint(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_uuid: Option<Uuid>,
    method: &str,
    path_template: &str,
    params: &serde_json::Map<String, Value>,
) -> Result<Value, String> {
    exec_endpoint_gated(
        state,
        user_id,
        bot_uuid,
        method,
        path_template,
        params,
        true,
    )
    .await
}

/// Same loopback hop, but for a caller that has ALREADY passed the consent
/// gate for the command it is executing. A composite verb (one approval, many
/// endpoints) used to prompt once per sub-request: `sheet.cells.set` passed the
/// outer gate, then the first `/api/sheet/range` hop raised a brand-new request
/// and the whole call failed with `consent_required:<id>` (#2260). The
/// endpoints remain RBAC-checked and registered-route checked — only the
/// per-hop consent prompt is skipped, because the user approved the command.
pub async fn exec_endpoint_trusted(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_uuid: Option<Uuid>,
    method: &str,
    path_template: &str,
    params: &serde_json::Map<String, Value>,
) -> Result<Value, String> {
    exec_endpoint_gated(
        state,
        user_id,
        bot_uuid,
        method,
        path_template,
        params,
        false,
    )
    .await
}

async fn exec_endpoint_gated(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_uuid: Option<Uuid>,
    method: &str,
    path_template: &str,
    params: &serde_json::Map<String, Value>,
    check_consent: bool,
) -> Result<Value, String> {
    let method_upper = method.to_uppercase();
    if !matches!(
        method_upper.as_str(),
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
    ) {
        return Err(format!("unsupported method '{method}'"));
    }

    // #3180 — resolve, normalize and register-check ONE string, then send that
    // same string: the registered-route gate, the admin gate and the URL must
    // never see different paths.
    let path = resolve_path(&method_upper, path_template, params, ALLOWED_PARAM_KEYS)?;
    // GHSA-x7gf-79ph-f85m: judge the caller inside the target bot's tenant.
    // The loopback executor carries the bot id, so a tenant-A admin is a plain
    // user when the call runs against a tenant-B bot.
    let role = match bot_uuid {
        Some(bot) => crate::security::user_role::resolve_user_role_for_bot(
            &state.conn,
            user_id,
            bot,
            None,
        ),
        None => crate::security::user_role::resolve_user_role(&state.conn, user_id),
    };
    let routes = crate::security::user_role::admin_only_routes(&state.conn);
    if crate::security::user_role::admin_only_for_role(&routes, &role, &method_upper, &path) {
        return Err(format!(
            "endpoint {method_upper} {path} requires the admin role"
        ));
    }

    // #2372 — count command/API executions (usage stats).
    crate::apps::record_command_usage(&format!("{method_upper} {path_template}"), None, None);

    #[cfg(feature = "consent")]
    if check_consent {
        let class = match method_upper.as_str() {
            "GET" => "read",
            "POST" => "create",
            "PUT" | "PATCH" => "update",
            _ => "delete",
        };
        let gate = crate::core::bot::consent_gate::check(
            user_id,
            "api",
            class,
            serde_json::json!({ "method": method_upper, "path": path }),
        )
        .await;
        if !gate.allowed {
            return Err(match gate.request_id {
                Some(id) => format!("consent_required:{id}"),
                None => "action denied by consent policy".to_string(),
            });
        }
    }

    let base = base_url(state);
    let url = loopback_url(&base, &path);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .map_err(|e| format!("http client: {e}"))?;

    // Authenticate the loopback hop as the session user with a short-lived
    // signed assertion (#2122). The auth middleware verifies the signature and
    // expiry before any handler runs, so this hop can no longer be spoofed by
    // setting a header. Bearer requests are CSRF-exempt by design.
    let assertion = super::api_exec_assertion::mint(state, user_id, bot_uuid)?;
    let mut req = client
        .request(
            reqwest::Method::from_bytes(method_upper.as_bytes()).map_err(|e| e.to_string())?,
            &url,
        )
        .header("Authorization", format!("Bearer {assertion}"))
        .header("Accept", "application/json");
    if let Some(bot) = bot_uuid {
        req = req.header("X-Bot-ID", bot.to_string());
    }

    // Split params: path params already consumed; the rest become query (GET)
    // or JSON body (mutating). Nested/array values go to the body.
    let mut query: Vec<(String, String)> = Vec::new();
    let mut body_obj = serde_json::Map::new();
    for (k, v) in params {
        if path_template.contains(&format!(":{k}")) || path_template.contains(&format!("{{{k}}}")) {
            continue;
        }
        match v {
            Value::String(s) if method_upper == "GET" => query.push((k.clone(), s.clone())),
            Value::Number(n) if method_upper == "GET" => query.push((k.clone(), n.to_string())),
            Value::Bool(b) if method_upper == "GET" => query.push((k.clone(), b.to_string())),
            _ => {
                body_obj.insert(k.clone(), v.clone());
            }
        }
    }

    if method_upper == "GET" {
        if !query.is_empty() {
            req = req.query(&query);
        }
    } else if !body_obj.is_empty() {
        req = req.json(&Value::Object(body_obj));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("loopback request failed: {e}"))?;
    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| format!("read body failed: {e}"))?;
    let truncated = body.len() > MAX_BODY;

    let parsed: Value = if body.is_empty() {
        Value::Null
    } else {
        match serde_json::from_slice(&body[..body.len().min(MAX_BODY)]) {
            Ok(v) => v,
            Err(_) => {
                json!({ "raw": String::from_utf8_lossy(&body[..body.len().min(4000)]).to_string() })
            }
        }
    };

    if status.is_success() {
        let mut out = parsed;
        if truncated {
            out["_truncated"] = Value::Bool(true);
        }
        Ok(out)
    } else {
        Err(loopback_error_message(
            &method_upper,
            &path,
            status.as_u16(),
            &parsed,
        ))
    }
}

/// Stable agent-facing wording for a non-2xx loopback response. A typed
/// machine code in the JSON body (e.g. `docx_story_target_ambiguous`) travels
/// with the message so chat callers keep refusal-code parity with HTTP clients.
fn loopback_error_message(method: &str, path: &str, status: u16, parsed: &Value) -> String {
    let message = parsed
        .get("message")
        .or_else(|| parsed.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("request failed");
    match parsed
        .get("code")
        .and_then(Value::as_str)
        .filter(|code| !code.trim().is_empty())
    {
        Some(code) => format!("{method} {path} -> HTTP {status}: {message} [{code}]"),
        None => format!("{method} {path} -> HTTP {status}: {message}"),
    }
}

/// Resolves the loopback base URL from the app config (default localhost:8080).
fn base_url(state: &Arc<AppState>) -> String {
    if let Some(cfg) = &state.config {
        if !cfg.server.base_url.is_empty() {
            return cfg.server.base_url.trim_end_matches('/').to_string();
        }
        return format!("http://{}:{}", cfg.server.host, cfg.server.port);
    }
    "http://127.0.0.1:8080".to_string()
}

#[cfg(test)]
mod loopback_error_message_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn typed_refusal_code_travels_with_the_http_error() {
        let typed = json!({
            "error": "The requested story paragraph id is ambiguous",
            "code": "docx_story_target_ambiguous",
        });
        let message = loopback_error_message("POST", "/api/docs/docx/story-patch", 409, &typed);
        assert_eq!(
            message,
            "POST /api/docs/docx/story-patch -> HTTP 409: The requested story paragraph id is ambiguous [docx_story_target_ambiguous]"
        );

        let plain = json!({ "error": "Document not found" });
        let message = loopback_error_message("POST", "/api/docs/delete", 404, &plain);
        assert_eq!(message, "POST /api/docs/delete -> HTTP 404: Document not found");
        assert!(!message.contains("[]"));

        let conflict = json!({
            "error": "The Drive file changed since you opened it",
            "code": "doc_save_conflict",
            "expected_version": "\"v1\"",
            "current_version": "\"v2\"",
        });
        let message = loopback_error_message("POST", "/api/docs/save", 409, &conflict);
        assert!(
            message.ends_with("[doc_save_conflict]"),
            "docs save source conflict keeps its typed code: {message}"
        );
        let too_large = json!({
            "error": "Document too large",
            "code": "office_payload_too_large",
        });
        let message = loopback_error_message("POST", "/api/docs/autosave", 413, &too_large);
        assert!(
            message.ends_with("[office_payload_too_large]"),
            "docs autosave size refusal keeps its typed code: {message}"
        );
    }
}
