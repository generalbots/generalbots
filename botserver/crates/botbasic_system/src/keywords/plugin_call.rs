//! `PLUGIN_CALL` / `PLUGIN_LIST` (#2833).
//!
//! A call is only attempted for a manifest that is installed in the global
//! registry, signed, host-allowlisted, scoped to the calling bot, contained in
//! the work directory and granted `plugin:call`. Credentials are resolved from
//! Vault by `botcorepkg`, never read from the manifest.
//!
//! #3383 — the actual HTTP send sits behind [`PluginTransport`]. Production
//! uses [`ReqwestTransport`]; the test suite substitutes a stub so the whole
//! discovery → authorize → build → invoke → usage-telemetry chain runs
//! offline, without a network, TLS certificate or public host.

use botbasic_types::{BasicRuntime, UserSession};
use botcorepkg::plugin;
use botsecurity::validation::validate_url_ssrf_strict;
use rhai::Engine;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

const REQUEST_TIMEOUT_SECONDS: u64 = 15;

fn error_text(message: &str) -> String {
    format!("PluginError: {message}")
}

/// A boxed response future for one plugin request. Kept in a type alias so the
/// production transport and the offline stub share one object-safe signature.
pub(crate) type TransportFuture<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + 'a>>;

/// The only seam between the keyword and the network. Returning the raw error
/// keeps the exact messages the handler already reports ("request failed",
/// "invalid plugin header", …); the caller adds the `PluginError:` prefix.
pub(crate) trait PluginTransport {
    fn send<'a>(&'a self, request: plugin::PluginRequest) -> TransportFuture<'a>;
}

/// Production transport: a fresh client per call, redirects disabled so an
/// allowlisted endpoint cannot bounce into an internal one (#2131/#2833).
struct ReqwestTransport;

impl PluginTransport for ReqwestTransport {
    fn send<'a>(&'a self, request: plugin::PluginRequest) -> TransportFuture<'a> {
        Box::pin(async move {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
                .build()
                .map_err(|_| "failed to build HTTP client".to_string())?;

            let mut builder = match request.method.to_uppercase().as_str() {
                "GET" => client.get(&request.url),
                "POST" => client.post(&request.url),
                "PUT" => client.put(&request.url),
                "PATCH" => client.patch(&request.url),
                "DELETE" => client.delete(&request.url),
                other => return Err(format!("unsupported method {other}")),
            };

            for (key, value) in &request.headers {
                match (
                    reqwest::header::HeaderName::from_bytes(key.as_bytes()),
                    reqwest::header::HeaderValue::from_str(value),
                ) {
                    (Ok(name), Ok(value)) => builder = builder.header(name, value),
                    _ => return Err("invalid plugin header".to_string()),
                }
            }
            if let Some(body) = &request.body {
                builder = builder.json(body);
            }

            let response = builder.send().await.map_err(|error| {
                log::error!(
                    "[plugin_call] request failed for '{}': {error}",
                    request.function_name
                );
                "request failed".to_string()
            })?;
            response.text().await.map_err(|error| {
                log::error!(
                    "[plugin_call] response read failed for '{}': {error}",
                    request.function_name
                );
                "failed to read response".to_string()
            })
        })
    }
}

pub fn register_plugin_keywords(
    _state: Arc<dyn BasicRuntime>,
    user: UserSession,
    engine: &mut Engine,
) {
    let call_user = user.clone();
    engine.register_fn("plugin_call", move |name: &str, fn_name: &str| -> String {
        let registry = match plugin::global_registry() {
            Some(registry) => registry,
            None => return error_text("plugin registry not initialized"),
        };
        call_and_record(registry, &call_user, name, fn_name, &ReqwestTransport)
    });

    engine.register_fn("plugin_list", || -> Vec<String> {
        let registry = match plugin::global_registry() {
            Some(registry) => registry,
            None => return Vec::new(),
        };
        let runtime = match tokio::runtime::Runtime::new() {
            Ok(runtime) => runtime,
            Err(_) => return Vec::new(),
        };
        runtime.block_on(async {
            registry
                .list()
                .await
                .into_iter()
                .map(|manifest| manifest.name)
                .collect()
        })
    });
}

/// Runs one keyword call and records exactly one usage sample, successful or
/// denied. The Rhai closure and the offline test both enter here, so the test
/// exercises the same recording path as production.
pub(crate) fn call_and_record<T: PluginTransport>(
    registry: &plugin::SharedPluginRegistry,
    user: &UserSession,
    name: &str,
    fn_name: &str,
    transport: &T,
) -> String {
    let result = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime.block_on(invoke_plugin(registry, user, name, fn_name, transport)),
        Err(_) => error_text("failed to create runtime"),
    };
    // #3383 — one sample per call, including denials: the plugin manager
    // must be able to say which bot/function reached the plugin and what
    // the last failure was, instead of showing installation as usage.
    let error = result.strip_prefix("PluginError: ").map(str::to_string);
    registry.record_call(name, &user.bot_id.to_string(), fn_name, error.as_deref());
    result
}

async fn invoke_plugin<T: PluginTransport>(
    registry: &plugin::SharedPluginRegistry,
    user: &UserSession,
    name: &str,
    fn_name: &str,
    transport: &T,
) -> String {
    let bot_id = user.bot_id.to_string();

    // Every gate lives in `authorize`: signature, bot scope, work-dir
    // containment, permission and host allowlist.
    let manifest = match registry.authorize(name, &bot_id).await {
        Ok(manifest) => manifest,
        Err(e) => {
            log::warn!("[plugin_call] denied plugin '{name}': {e}");
            return error_text("plugin is not authorized");
        }
    };
    let request = match manifest.build_request(fn_name).await {
        Ok(request) => request,
        Err(e) => {
            log::warn!("[plugin_call] cannot build request for '{name}': {e}");
            return error_text("plugin request could not be built");
        }
    };

    // #2131 / #2833: the URL comes from a signed, allowlisted manifest, but
    // re-check it before the fetch. Redirects are disabled in the transport so
    // a redirect cannot turn an allowed endpoint into an internal one.
    if let Err(e) = validate_url_ssrf_strict(&request.url) {
        log::warn!("[plugin_call] blocked endpoint for plugin '{name}': {e}");
        return error_text("plugin endpoint rejected by the outbound request policy");
    }

    match transport.send(request).await {
        Ok(text) => text,
        Err(message) => error_text(&message),
    }
}

#[cfg(test)]
#[path = "plugin_call_tests.rs"]
mod tests;
