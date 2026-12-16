#[cfg(any(
    feature = "saas",
    feature = "marketing",
    feature = "telegram",
    feature = "instagram",
    feature = "msteams",
    feature = "attendant"
))]
use super::*;

#[cfg(all(test, feature = "instagram"))]
#[path = "instagram_route_contract_tests.rs"]
mod instagram_route_contract_tests;

#[cfg(feature = "saas")]
fn stripe_secret_key() -> String {
    // #3242 — the Stripe credential is Vault-only (`secret/gbo/stripe` field
    // `secret_key`); the environment is not a source. An unconfigured key
    // leaves Stripe operations failing at runtime, as before.
    match botcoresecrets::resolve_blocking("STRIPE_SECRET_KEY") {
        Ok(key) => key,
        Err(error) => {
            tracing::info!("{error} — Stripe operations will fail at runtime");
            String::new()
        }
    }
}

#[cfg(feature = "saas")]
pub(crate) fn make_saas_router(app_state: &Arc<AppState>) -> Router<()> {
    use botcloud::{api, cloud_ui, stripe::StripeClient, SaasConfig, SaasService};
    let stripe_secret = stripe_secret_key();
    let stripe = StripeClient::new(stripe_secret, None);

    // Configure oc alias from AppState drive config (loaded from Vault)
    // Resolve the real OC client: a bare `oc` on PATH may be an unrelated
    // tool, whose invocation silently broke bucket provisioning at signup (#1371).
    let oc_path = {
        let configured = std::env::var("OC_PATH").unwrap_or(Default::default());
        let from_config = botcloud::integration::resolve_oc_binary(&configured);
        // resolve_oc_binary falls back to `configured` when nothing exists on
        // disk; keep /tmp/oc as the last-resort legacy default in that case.
        if from_config == "oc" {
            "/tmp/oc".to_string()
        } else {
            from_config
        }
    };
    let oc_alias = std::env::var("OC_ALIAS").unwrap_or_else(|_| "local".to_string());
    if let Some(ref cfg) = app_state.config {
        let endpoint = &cfg.drive.endpoint;
        let access_key = &cfg.drive.access_key;
        let secret_key = &cfg.drive.secret_key;
        if !access_key.is_empty() && !secret_key.is_empty() {
            match botsecurity::command_guard::SafeCommand::new(&oc_path)
                .and_then(|c| c.arg("alias"))
                .and_then(|c| c.arg("set"))
                .and_then(|c| c.arg(&oc_alias))
                .and_then(|c| c.arg(endpoint))
                .and_then(|c| c.arg(access_key))
                .and_then(|c| c.arg(secret_key))
                .and_then(|c| c.arg("--api"))
                .and_then(|c| c.arg("s3v4"))
            {
                Ok(cmd) => match cmd.execute() {
                    Ok(out) if out.status.success() => {
                        tracing::info!("oc alias '{oc_alias}' configured via {oc_path}");
                    }
                    Ok(out) => {
                        let stderr = String::from_utf8_lossy(&out.stderr);
                        tracing::error!("oc alias set failed ({}): {}", oc_path, stderr.trim());
                    }
                    Err(e) => tracing::error!("oc alias set exec failed: {e}"),
                },
                Err(e) => tracing::error!("oc alias set guard rejected: {e}"),
            }
        } else {
            tracing::info!("Drive credentials from Vault are empty, oc alias not configured");
        }
    }

    // #2140 — the SaaS JWT secret comes from the single resolver, which reads
    // this same config file, then env, then persists a generated value. The
    // local `j("saas_jwt_secret")` read that used to live below was a second
    // resolver with a public fallback; without a secret the SaaS routes are not
    // mounted at all (fail closed).
    let saas_jwt_secret = match botsecurity_core::verified_jwt::resolve_saas_jwt_secret() {
        Ok(secret) => secret,
        Err(error) => {
            tracing::error!("SaaS routes disabled: {error}");
            return Router::new();
        }
    };

    // Load all SaaS config from directory_config.json (written during init from Vault)
    let (
        base_url,
        jwt_secret,
        templates_dir,
        oc_path,
        oc_alias,
        directory_api_url,
        directory_service_token,
        directory_external_domain,
        directory_allow_insecure_http,
    ) = {
        let config_path = format!(
            "{}/conf/system/directory_config.json",
            botcore::shared::utils::get_stack_path()
        );
        match std::fs::read_to_string(&config_path) {
            Ok(content) => {
                match serde_json::from_str::<serde_json::Value>(&content) {
                    Ok(json) => {
                        let j = |key: &str| {
                            json.get(key)
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                        };
                        let configured_token = j("service_token");
                        let api_url = j("base_url");
                        let service_token = resolve_directory_service_token(
                            api_url.as_deref().unwrap_or(Default::default()),
                            configured_token.clone(),
                        );
                        if service_token != configured_token {
                            // Persist the working token so future boots reuse it.
                            if let Some(new_token) = &service_token {
                                if let Ok(mut json) = content.clone().parse::<serde_json::Value>() {
                                    json["service_token"] =
                                        serde_json::Value::String(new_token.clone());
                                    if let Err(e) = std::fs::write(
                                        &config_path,
                                        serde_json::to_string_pretty(&json)
                                            .unwrap_or(content.clone()),
                                    ) {
                                        log::debug!("service token file write failed: {e}");
                                    }
                                }
                            }
                        }
                        (
                            j("saas_base_url").unwrap_or(Default::default()),
                            saas_jwt_secret.clone(),
                            j("bot_templates_dir")
                                .unwrap_or_else(|| "work/templates/bots".to_string()),
                            j("oc_path")
                                .map(|p| botcloud::integration::resolve_oc_binary(&p))
                                .unwrap_or_else(|| "/tmp/oc".to_string()),
                            j("oc_alias").unwrap_or_else(|| "local".to_string()),
                            api_url,
                            service_token,
                            j("external_domain"),
                            json.get("allow_insecure_http")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false),
                        )
                    }
                    Err(_) => (
                        String::new(),
                        saas_jwt_secret.clone(),
                        "work/templates/bots".to_string(),
                        "/tmp/oc".to_string(),
                        "local".to_string(),
                        None,
                        None,
                        None,
                        false,
                    ),
                }
            }
            Err(_) => (
                String::new(),
                saas_jwt_secret.clone(),
                "work/templates/bots".to_string(),
                "/tmp/oc".to_string(),
                "local".to_string(),
                None,
                None,
                None,
                false,
            ),
        }
    };
    let saas_config = SaasConfig {
        base_url,
        jwt_secret,
        // SaasConfig keeps its legacy field names; the values now point at OC.
        mc_path: oc_path,
        mc_alias: oc_alias,
        templates_dir,
        directory_api_url,
        directory_service_token,
        directory_external_domain,
        directory_allow_insecure_http,
    };
    let saas_config_for_api = saas_config.clone();
    let saas_service = Arc::new(SaasService::new(
        Arc::new(botbilling::api::BillingApiState {
            pool: Arc::new(app_state.conn.clone()),
            get_default_bot: Some(
                botbilling::query_first_bot as fn(&mut diesel::PgConnection) -> uuid::Uuid,
            ),
        }),
        stripe,
        saas_config,
    ));
    Router::new()
        .merge(cloud_ui::configure_cloud_ui_routes().with_state(saas_service.clone()))
        .merge(
            api::configure_cloud_api_routes(saas_config_for_api).with_state(saas_service.clone()),
        )
        .merge(botcloud::webhook::configure_webhook_routes().with_state(saas_service))
}
#[cfg(feature = "marketing")]
pub(crate) fn make_marketing_router(app_state: &Arc<AppState>) -> Router<()> {
    let base = botmarketing::state::AppState {
        conn: Arc::new(app_state.conn.clone()),
        // #1441 B — a bot id, not a branch id: `botmarketing::state::get_scope`
        // resolves org/branch through `bots.id`, so the previous value made
        // every campaign land in the nil branch and the XRM Campaigns tab stayed
        // empty.
        get_default_bot: Arc::new(|conn: &mut diesel::PgConnection| {
            let bot = resolve_default_bot_id(conn);
            (bot, "default".to_string())
        }),
        send_email: Arc::new(
            |_: &str, _: &str, _: &str, _: uuid::Uuid, _: Option<&str>| -> Result<String, String> {
                Err("marketing email delivery transport is not configured".to_string())
            },
        ),
        send_whatsapp: Arc::new(
            |_: uuid::Uuid,
             _: &str,
             _: &str,
             _: Option<&str>,
             _: Option<&str>|
             -> Result<String, String> {
                Err("marketing WhatsApp delivery transport is not configured".to_string())
            },
        ),
        get_config: {
            let manager = botcore::config::ConfigManager::new(app_state.conn.clone());
            Arc::new(move |bot_id: &uuid::Uuid, key: &str, default: Option<&str>| {
                manager
                    .get_config(bot_id, key, default)
                    .map_err(|error| format!("config read failed: {error}"))
            })
        },
        llm_generate: Arc::new(
            |_: &str, _: &serde_json::Value, _: &str, _: &str| -> Result<String, String> {
                Err("marketing LLM provider is not configured".to_string())
            },
        ),
        worker: None,
    };
    let worker_state = Arc::new(base.clone());
    let marketing_state =
        Arc::new(base.with_worker(botmarketing::campaign::CampaignWorker::new(worker_state)));
    crate::marketing::routes::configure_marketing_routes().with_state(marketing_state)
}
#[cfg(feature = "telegram")]
pub(crate) fn make_telegram_router(app_state: &Arc<AppState>) -> Router<()> {
    crate::telegram::webhook::configure().with_state(Arc::new(bottelegram::ChannelState {
        conn: Arc::new(app_state.conn.clone()),
        get_default_bot: Arc::new(|conn: &mut diesel::PgConnection| {
            let branch = resolve_default_branch(conn);
            (branch, "default".to_string())
        }),
        get_config: crate::main_module::routes::channel_support::make_channel_config_reader(
            app_state,
        ),
        put_media: crate::main_module::routes::channel_support::make_put_media_fn(app_state),
        stream_response: {
            let app_state = app_state.clone();
            Arc::new(
                move |msg: botlib::models::UserMessage,
                      tx: tokio::sync::mpsc::Sender<botlib::models::BotResponse>| {
                    let state = app_state.clone();
                    tokio::spawn(async move {
                        let sink = crate::core::bot::pipeline::MpscChannelSink(tx);
                        crate::core::bot::pipeline::run_pipeline_for_channel(&state, &msg, &sink)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(())
                    })
                },
            )
        },
        attendant_broadcast: None,
    }))
}

/// Single assembly seam for the Instagram router. Both production wiring and
/// the #2949 route-contract test drive this function, so the campaign routes
/// cannot be mounted in production but absent from the guard.
#[cfg(feature = "instagram")]
fn instagram_router_with_state(state: Arc<botinstagram::ChannelState>) -> Router<()> {
    crate::instagram::configure_instagram_router().with_state(state)
}

#[cfg(feature = "instagram")]
pub(crate) fn make_instagram_router(app_state: &Arc<AppState>) -> Router<()> {
    instagram_router_with_state(Arc::new(botinstagram::state::ChannelState {
        get_config:
            crate::main_module::routes::channel_support::make_channel_config_reader_by_handle(
                app_state,
            ),
        stream_response: {
            let app_state = app_state.clone();
            Arc::new(
                move |msg: botlib::models::UserMessage,
                      tx: tokio::sync::mpsc::Sender<botlib::models::BotResponse>| {
                    let state = app_state.clone();
                    tokio::spawn(async move {
                        let sink = crate::core::bot::pipeline::MpscChannelSink(tx);
                        crate::core::bot::pipeline::run_pipeline_for_channel(&state, &msg, &sink)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(())
                    })
                },
            )
        },
        attendant_broadcast: None,
    }))
}
#[cfg(feature = "msteams")]
pub(crate) fn make_msteams_router(app_state: &Arc<AppState>) -> Router<()> {
    crate::msteams::webhook::configure().with_state(Arc::new(botmsteams::state::ChannelState {
        conn: Arc::new(app_state.conn.clone()),
        get_default_bot: Arc::new(|conn: &mut diesel::PgConnection| {
            let branch = resolve_default_branch(conn);
            (branch, "default".to_string())
        }),
        get_config: crate::main_module::routes::channel_support::make_channel_config_reader(
            app_state,
        ),
        stream_response: {
            let app_state = app_state.clone();
            Arc::new(
                move |msg: botlib::models::UserMessage,
                      tx: tokio::sync::mpsc::Sender<botlib::models::BotResponse>| {
                    let state = app_state.clone();
                    tokio::spawn(async move {
                        let sink = crate::core::bot::pipeline::MpscChannelSink(tx);
                        crate::core::bot::pipeline::run_pipeline_for_channel(&state, &msg, &sink)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(())
                    })
                },
            )
        },
        attendant_broadcast: None,
    }))
}
/// Attendant routes plus their LLM-assist wiring live in their own module: the
/// `#[path]` keeps this file to one router per feature and lets the assembly
/// seam be unit tested (#3287).
#[cfg(feature = "attendant")]
#[path = "make_attendant_router.rs"]
mod attendant_router;

#[cfg(feature = "attendant")]
pub(crate) fn make_attendant_router(app_state: &Arc<AppState>) -> Router<()> {
    attendant_router::build(app_state)
}

#[cfg(all(test, feature = "saas"))]
mod stripe_secret_tests {
    use super::stripe_secret_key;

    /// The SaaS router authenticates with the Vault key, not `STRIPE_SECRET_KEY`.
    #[test]
    fn the_stripe_key_ignores_the_environment() {
        std::env::set_var("STRIPE_SECRET_KEY", "sk_test_environment_owned");
        assert_ne!(stripe_secret_key(), "sk_test_environment_owned");
    }
}
