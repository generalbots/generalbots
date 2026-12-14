//! #3383 — designer manifest → runtime registry adapter.
//!
//! The Plugin Manager stores the designer schema (`auth_type`,
//! `functions[].params`), while `botcorepkg::plugin` can only execute the
//! runtime schema (`authentication`, `functions[].method/path`, `bot_id`,
//! `source_path`). Without this adapter an uploaded designer manifest is
//! installable but can never enter the runtime registry, so `PLUGIN_CALL`
//! always answers `plugin is not authorized`.
//!
//! The adapter derives the two fields the designer schema cannot know from
//! server-owned context: the bot scope (the default bot row, falling back to
//! `get_default_bot`) and the Drive source path (`plugins/<slug>.json`).
//! Everything else is either copied or synthesized deterministically:
//!
//! * `auth_type` → `authentication` (`None`, `BearerToken`, `BasicAuth`;
//!   `ApiKey` uses the conventional `X-API-Key` header);
//! * `functions[].method` → explicit value when the designer manifest added
//!   one, otherwise `POST`;
//! * `functions[].path` → explicit value, otherwise `/functions/<name>`, with
//!   the same path-shape validation the runtime applies.
//!
//! The adapted manifest is re-signed with the server key, because the stored
//! signature covers the designer JSON, not the derived runtime JSON.

use botcorepkg::plugin as runtime;
use diesel::prelude::*;

use super::{AuthType, PluginManifest};

/// Default HTTP method for designer functions that do not name one. Designer
/// manifests describe parameters, not verbs; POST is the only method that can
/// carry a body and is the safe default for an integration call.
pub const DEFAULT_FUNCTION_METHOD: &str = "POST";

/// Header used when the designer manifest declares `ApiKey`. The designer
/// schema has no header field, and a raw key in `Authorization` is not a valid
/// auth scheme, so the convention is stated explicitly here.
pub const DEFAULT_API_KEY_HEADER: &str = "X-API-Key";

/// True when the document uses the designer schema. Mirrors
/// `botcorepkg::plugin_discovery::is_designer_manifest`, which is private.
fn is_designer_json(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .map(|value| value.get("auth_type").is_some() && value.get("authentication").is_none())
        .unwrap_or(false)
}

#[derive(diesel::QueryableByName)]
struct DefaultBotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: uuid::Uuid,
}

/// Returns the server-owned bot id for this installation.
///
/// `DesignerState::get_default_bot` historically returns the default *branch*
/// id (its callers use it for Designer Drive paths), while `PLUGIN_CALL`
/// compares against the calling session's `bot_id`. Resolve the real default
/// bot row first and fall back to the supplied closure only when the table is
/// unavailable, so the derived scope matches what a session carries.
pub(super) fn default_bot_id(state: &crate::DesignerState) -> Option<String> {
    let mut conn = state.conn.get().ok()?;
    let resolved =
        diesel::sql_query("SELECT id FROM bots WHERE is_default_for_branch = TRUE LIMIT 1")
            .get_result::<DefaultBotRow>(&mut conn)
            .optional()
            .ok()
            .flatten()
            .map(|row| row.id);
    match resolved {
        Some(bot_id) => Some(bot_id.to_string()),
        None => {
            let (bot_id, _) = (state.get_default_bot)(&mut conn);
            Some(bot_id.to_string())
        }
    }
}

fn map_auth(designer: &PluginManifest) -> Result<runtime::AuthType, String> {
    let auth = match &designer.auth_type {
        AuthType::None => runtime::AuthType::None,
        AuthType::Bearer => runtime::AuthType::BearerToken,
        AuthType::Basic => runtime::AuthType::BasicAuth,
        AuthType::ApiKey => runtime::AuthType::ApiKey {
            header_name: DEFAULT_API_KEY_HEADER.to_string(),
        },
    };
    if !matches!(auth, runtime::AuthType::None)
        && designer
            .auth_vault_path
            .as_deref()
            .map_or(true, |path| path.trim().is_empty())
    {
        return Err(
            "authenticated designer manifests require a non-empty auth_vault_path".to_string(),
        );
    }
    Ok(auth)
}

fn map_method(function: &super::ExposedFunction) -> Result<String, String> {
    let method = function
        .method
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_FUNCTION_METHOD)
        .to_uppercase();
    match method.as_str() {
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" => Ok(method),
        other => Err(format!(
            "plugin function '{}' uses unsupported HTTP method '{other}'",
            function.name
        )),
    }
}

fn map_path(function: &super::ExposedFunction) -> Result<String, String> {
    let explicit = function
        .path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let path = match explicit {
        Some(path) => path.to_string(),
        None => {
            // The synthesized segment must survive URL parsing and the SSRF
            // whitespace check. Reject rather than silently percent-encoding a
            // name the runtime would then resolve differently.
            if function.name.is_empty()
                || !function
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            {
                return Err(format!(
                    "plugin function '{}' needs an explicit path because its name is not URL-safe",
                    function.name
                ));
            }
            format!("/functions/{}", function.name)
        }
    };
    if !path.starts_with('/')
        || path.contains("..")
        || path.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!(
            "plugin function '{}' has an invalid path '{path}'",
            function.name
        ));
    }
    Ok(path)
}

/// Converts one signed designer manifest into the runtime manifest shape. The
/// returned value is unsigned; callers must sign the canonical JSON before
/// handing it to the registry.
pub fn designer_to_runtime(
    designer: &PluginManifest,
    bot_id: &str,
    source_path: &str,
) -> Result<runtime::PluginManifest, String> {
    let authentication = map_auth(designer)?;

    let mut functions = Vec::with_capacity(designer.functions.len());
    for function in &designer.functions {
        if function.name.trim().is_empty() {
            return Err("plugin function name is required".to_string());
        }
        functions.push(runtime::ExposedFunction {
            name: function.name.clone(),
            description: (!function.description.trim().is_empty())
                .then(|| function.description.clone()),
            method: map_method(function)?,
            path: map_path(function)?,
            request_body: None,
            parameters: function
                .params
                .iter()
                .map(|param| runtime::FunctionParameter {
                    name: param.name.clone(),
                    param_type: param.param_type.clone(),
                    required: param.required,
                    description: (!param.description.trim().is_empty())
                        .then(|| param.description.clone()),
                })
                .collect(),
        });
    }

    Ok(runtime::PluginManifest {
        id: designer.id,
        name: designer.name.clone(),
        version: designer.version.clone(),
        base_url: designer.base_url.clone(),
        description: (!designer.description.trim().is_empty())
            .then(|| designer.description.clone()),
        permissions: designer.permissions.clone(),
        authentication,
        functions,
        bot_id: Some(bot_id.to_string()),
        auth_vault_path: designer.auth_vault_path.clone(),
        source_path: Some(source_path.to_string()),
        signature: None,
    })
}

/// Returns runtime-schema JSON for a stored designer manifest, re-signed with
/// the server key. Runtime-schema JSON is returned unchanged, so a single
/// loader wrapper can feed mixed Drive contents to `discover_from_loader`.
pub fn runtime_json(
    text: &str,
    bot_id: &str,
    source_path: &str,
    signing_key_hex: &str,
) -> Result<String, String> {
    if !is_designer_json(text) {
        return Ok(text.to_string());
    }
    let designer: PluginManifest = serde_json::from_str(text)
        .map_err(|error| format!("designer manifest parse failed: {error}"))?;
    let mut manifest = designer_to_runtime(&designer, bot_id, source_path)?;
    let canonical = manifest
        .canonical_json()
        .map_err(|error| format!("runtime manifest canonicalization failed: {error}"))?;
    manifest.signature = Some(
        runtime::sign_manifest_json_with_hex_key(&canonical, signing_key_hex)
            .map_err(|error| format!("runtime manifest signing failed: {error}"))?,
    );
    serde_json::to_string(&manifest)
        .map_err(|error| format!("runtime manifest serialization failed: {error}"))
}

/// Registers one uploaded designer manifest immediately, so a fresh install is
/// callable without waiting for a reload or a restart.
pub async fn register_uploaded(
    registry: &runtime::SharedPluginRegistry,
    designer: &PluginManifest,
    bot_id: &str,
    source_path: &str,
    signing_key_hex: &str,
) -> Result<(), String> {
    let mut manifest = designer_to_runtime(designer, bot_id, source_path)?;
    let canonical = manifest
        .canonical_json()
        .map_err(|error| format!("runtime manifest canonicalization failed: {error}"))?;
    manifest.signature = Some(
        runtime::sign_manifest_json_with_hex_key(&canonical, signing_key_hex)
            .map_err(|error| format!("runtime manifest signing failed: {error}"))?,
    );
    registry
        .register(manifest)
        .await
        .map_err(|error| error.to_string())
}

/// Re-discovers Drive through the loader and adapts designer manifests on the
/// way in, so reload and boot share `discover_from_loader`'s gates instead of
/// bypassing them. Runtime-schema manifests keep their own signature.
pub async fn discover_with_adapter<F>(
    registry: &runtime::SharedPluginRegistry,
    bucket: &str,
    bot_id: &str,
    signing_key_hex: &str,
    load: F,
) -> Result<usize, String>
where
    F: Fn(&str, &str) -> Result<String, String>,
{
    let adapted = |bucket: &str, key: &str| -> Result<String, String> {
        let text = load(bucket, key)?;
        // Directory listings are newline-separated keys, not manifests.
        if key.ends_with('/') {
            return Ok(text);
        }
        runtime_json(&text, bot_id, key, signing_key_hex)
    };
    runtime::discover_from_loader(registry, bucket, adapted).await
}

#[cfg(test)]
#[path = "adapter_tests.rs"]
mod tests;
