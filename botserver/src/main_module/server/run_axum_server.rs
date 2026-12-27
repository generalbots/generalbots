use super::*;
#[cfg(feature = "deployment")]
use std::net::SocketAddr;

// #3087 — UTF-8 declaration for disk-served suite assets.
#[path = "run_axum_server_charset.rs"]
mod charset;
use charset::with_utf8_charset;

// #3312 — every suite HTML page carries `window.GB_LOGIN_URL`, so an expired
// session leaves for the platform login instead of the bot host's 404.
#[path = "run_axum_server_login_url.rs"]
mod login_url_injection;

// #2683 — the exemption list lives in a pure, unit-tested sibling module.
#[path = "run_axum_server_csrf_config.rs"]
mod csrf_config;
use csrf_config::build_csrf_config;

// #2597 — the boot-time malware scanner decision is a pure, unit-tested
// sibling module; the one-shot ClamAV registration runs before any route can
// accept an upload.
#[path = "run_axum_server_malware_scanner.rs"]
mod malware_scanner_boot;

// #2613 — deploy-gateway bind policy: loopback unless explicitly opted in
// with a configured per-deployment secret. Pure helpers + inline tests.
#[cfg(feature = "deployment")]
#[path = "run_axum_server_gateway_bind.rs"]
mod gateway_bind;
#[cfg(feature = "deployment")]
use gateway_bind::{external_bind_enabled, gateway_bind_addr, EXTERNAL_BIND_ENV};

pub async fn run_axum_server(
    app_state: Arc<AppState>,
    port: u16,
    _worker_count: usize,
) -> std::io::Result<()> {
    let sec = match security_setup::setup_security(&app_state).await {
        Ok(sec) => sec,
        Err(error) => {
            // #2140 — fail closed: a server that cannot obtain its JWT signing
            // secret must not serve tokens it (or anyone) can forge.
            error!("Refusing to start: {error}");
            return Err(std::io::Error::other(error));
        }
    };

    use crate::core::product::PRODUCT_CONFIG;
    {
        let config = PRODUCT_CONFIG.read().unwrap_or_else(|e| {
            error!("Product config RwLock poisoned: {}", e);
            e.into_inner()
        });
        info!(
            "Product: {} | Theme: {} | Apps: {:?}",
            config.name,
            config.theme,
            config.get_enabled_apps()
        );
    }

    let mut api_router = api_setup::setup_api_routes();

    // External drives (OneDrive / Google Drive): create the two tables once at
    // boot, then let the scheduler keep the mirrored listings fresh. Both are
    // best-effort — the tab degrades to "not connected" if they fail, which is
    // better than refusing to serve the rest of the API.
    match app_state.conn.get() {
        Ok(mut conn) => {
            if let Err(e) = botdrive::external::ensure_schema(&mut conn) {
                error!("External drive schema could not be created: {e}");
            }
        }
        Err(e) => error!("External drive schema check skipped, pool unavailable: {e}"),
    }
    botdrive::external::engine::spawn_scheduler(app_state.conn.clone());
    // #3145 — one-way bridge jobs: fire schedules and bounded retries.
    botdrive::external::transfer_control::spawn_scheduler(app_state.clone());

    // Operational view (#2116): fold request counters into
    // `ops_request_metrics` every 30 s and record this boot as a deploy
    // marker when the running build differs from the last one.
    #[cfg(feature = "analytics")]
    {
        botanalytics::ops_metrics::spawn_flusher(std::sync::Arc::new(app_state.conn.clone()));
        botanalytics::ops_metrics::record_deploy_marker(std::sync::Arc::new(
            app_state.conn.clone(),
        ));
    }

    // #3165 — per-replica signals for the Prometheus scrape endpoint: request
    // rate and error ratio, local model queue depth, the engine's readiness
    // verdict and the background jobs this replica owns. A cluster cannot tell
    // a sick replica from a healthy one without them.
    crate::main_module::spawn_replica_signals(app_state.clone());

    let sub_router = sub_router::build_sub_router(&app_state, port, &mut api_router).await;

    #[cfg(feature = "deployment")]
    {
        tokio::spawn(async {
            let gateway_state = std::sync::Arc::new(crate::deployment::GatewayState::default());
            // #2613 — loopback by default. External binding needs an explicit
            // opt-in AND a real per-deployment secret (never the ephemeral
            // fail-closed key). See gateway_bind_addr for the threat model.
            let external_opt_in =
                external_bind_enabled(std::env::var(EXTERNAL_BIND_ENV).ok().as_deref());
            let gateway_addr =
                gateway_bind_addr(external_opt_in, gateway_state.deploy_key_is_configured());
            if gateway_addr.ip().is_unspecified() {
                log::warn!(
                    "Deploy Gateway EXTERNALLY exposed on {gateway_addr} — explicit \
                     opt-in and a configured per-deployment secret are both required (#2613)"
                );
            }
            let gateway_router = crate::deployment::configure_gateway_routes(gateway_state);
            // IMP-09: this listener is a separate `axum::serve`, so it needs
            // the layer explicitly — the main router's layer never reaches it.
            let gateway_router =
                with_security_headers(gateway_router, SecurityHeadersConfig::from_env());
            match tokio::net::TcpListener::bind(gateway_addr).await {
                Ok(listener) => {
                    log::info!("Deploy Gateway Server listening on http://{gateway_addr}");
                    // IMP-07 — the gateway's rate limiter keys its per-client
                    // budget on `ConnectInfo<SocketAddr>`, which axum only
                    // inserts for this make-service flavour.
                    let service =
                        gateway_router.into_make_service_with_connect_info::<SocketAddr>();
                    if let Err(e) = axum::serve(listener, service).await {
                        log::error!("Deploy Gateway Server execution failed: {}", e);
                    }
                }
                Err(e) => {
                    log::error!("Failed to bind Deploy Gateway Server to {gateway_addr}: {e}");
                }
            }
        });
    }

    api_router = api_setup::add_base_api_routes(api_router);

    let site_path = app_state
        .config
        .as_ref()
        .map(|c| c.site_path.clone())
        .unwrap_or_else(|| format!("{}/sites", botcore::shared::utils::get_stack_path()));

    #[cfg(not(feature = "vibe"))]
    info!("Serving apps from: {}", site_path);

    // Local browser UAT can load several suite windows and their static/API
    // fragments in one burst. Keep the production quota unchanged; an
    // explicit opt-in is accepted only outside production so a test session
    // cannot silently weaken a deployed instance.
    let is_production = botsecurity_core::jwt_secret::is_production_env();
    let http_rate_config =
        if !is_production && std::env::var("GB_UAT_RELAXED_RATE_LIMIT").as_deref() == Ok("1") {
            HttpRateLimitConfig::relaxed()
        } else {
            HttpRateLimitConfig::api()
        };
    let system_limits = SystemLimits::default();
    let (rate_limit_extension, _rate_limiter) =
        create_rate_limit_layer(http_rate_config, system_limits);

    // IMP-09 header set, shared with botui: HSTS is on unless
    // `GB_SECURITY_HSTS=off` (plain-HTTP local dev only — see
    // `botsecurity_core::headers::HSTS_ENV`).
    let security_headers_config = SecurityHeadersConfig::from_env();

    // #2615 — production is the default posture; only an explicit development
    // mode may lower the guard. Never infer "production" from a positive marker.
    info!(
        "Security posture: {} (BOTSERVER_ENV={})",
        if is_production {
            "production"
        } else {
            "development"
        },
        std::env::var(botsecurity_core::jwt_secret::ENVIRONMENT_ENV)
            .unwrap_or_else(|_| "<unset>".to_string())
    );
    let panic_config = if is_production {
        PanicHandlerConfig::production()
    } else {
        PanicHandlerConfig::development()
    };

    // #2683 — built by a pure helper so the exemption list is unit-testable
    // and every entry carries an inline auth-model justification.
    let csrf_config = build_csrf_config(sec.no_security);
    // #2141 — the CSRF signing secret must never be a public constant: anyone
    // who can read the repository could then mint a valid token/header pair.
    // Resolution order is env → Vault → ephemeral (development only); in
    // production a missing secret refuses to start rather than degrading.
    let csrf_manager = {
        let env_secret = match std::env::var(ENV_CSRF_SECRET) {
            Ok(v) => Some(v),
            Err(e) => {
                log::debug!("CSRF secret env not set: {e}");
                None
            }
        };
        let vault_secret = botcoresecrets::csrf_secret_sync();
        let resolved = match resolve_secret(
            env_secret.as_deref(),
            vault_secret.as_deref(),
            is_production,
            cfg!(feature = "gblite"),
        ) {
            Ok(secret) => secret,
            Err(error) => {
                log::error!("CSRF signing secret unavailable: {error}");
                return Err(std::io::Error::other(format!("CSRF init failed: {error}")));
            }
        };
        info!("CSRF secret source: {}", resolved.source().as_str());
        if resolved.source() == CsrfSecretSource::DesktopGenerated {
            // Persist to Vault so later boots sign with the same key.
            if let Some(hex) = resolved.as_vault_string() {
                match botcoresecrets::put_csrf_secret_sync(&hex) {
                    Ok(()) => info!("CSRF signing secret generated and persisted to Vault"),
                    Err(reason) => {
                        log::warn!(
                            "Generated a CSRF signing secret but could not persist it \
                             to Vault yet ({reason}); retrying in the background"
                        );
                        botcoresecrets::persist_csrf_secret_in_background(hex);
                    }
                }
            }
        } else if resolved.source() == CsrfSecretSource::Ephemeral {
            log::warn!(
                "CSRF_SECRET is not configured; signing tokens with an ephemeral \
                 per-process secret. Tokens minted before a restart stop validating. \
                 Set CSRF_SECRET or Vault secret/gbo/system/security csrf_secret for \
                 any multi-instance or long-lived deployment."
            );
        } else {
            info!(
                "CSRF signing secret loaded from {}",
                resolved.source().as_str()
            );
        }
        match CsrfManager::new(csrf_config, resolved.bytes()) {
            Ok(manager) => Arc::new(manager),
            Err(e) => {
                log::error!("Failed to create CSRF manager: {e}");
                return Err(std::io::Error::other(format!("CSRF init failed: {e}")));
            }
        }
    };

    info!("Security middleware enabled: rate limiting, CSRF, security headers, panic handler, request ID tracking, authentication");

    let ui_path = std::env::var("BOTUI_PATH").unwrap_or_else(|_| {
        if std::path::Path::new("./botui/ui/suite").exists() {
            "./botui/ui/suite".to_string()
        } else if std::path::Path::new("../botui/ui/suite").exists() {
            "../botui/ui/suite".to_string()
        } else {
            "./botui/ui/suite".to_string()
        }
    });
    let ui_path_exists = std::path::Path::new(&ui_path).exists();
    let use_embedded_ui = !ui_path_exists && crate::embedded_ui::has_embedded_ui();

    if ui_path_exists {
        info!("Serving UI from external folder: {}", ui_path);
    } else if use_embedded_ui {
        info!(
            "External UI folder not found at '{}', using embedded UI",
            ui_path
        );
        let file_count = crate::embedded_ui::list_embedded_files().len();
        info!("Embedded UI contains {} files", file_count);
    } else {
        warn!(
            "No UI available: folder '{}' not found and no embedded UI",
            ui_path
        );
    }

    let mut app_state_with_auth = (*app_state).clone();
    if let Some(jwt_mgr) = sec.jwt_manager {
        app_state_with_auth.jwt_manager = Some(jwt_mgr as Arc<dyn botlib::traits::JwtService>);
    }
    app_state_with_auth.auth_provider_registry =
        Some(sec.auth_provider_registry as Arc<dyn std::any::Any + Send + Sync>);
    {
        let rbac: Arc<dyn botlib::traits::RbacService> = sec.rbac_manager.clone();
        app_state_with_auth.rbac_manager = Some(rbac);
    }
    let app_state = Arc::new(app_state_with_auth);

    let oauth_state = Arc::new(botcoreoauth::routes::OAuthState_ {
        conn: app_state.conn.clone(),
        base_url: format!("http://localhost:{}", port),
    });

    let base_router = build_base_router(
        app_state.clone(),
        api_router,
        sub_router,
        oauth_state,
        &site_path,
    );

    let no_security = sec.no_security;

    // #2597 — install the real ClamAV byte scanner once, before any route can
    // accept an upload. Registration fails closed: a hook that cannot be
    // installed aborts startup instead of serving uploads unscanned. #2606
    // removed the rollback switch, so there is no opt-out path.
    if let Err(error) = malware_scanner_boot::install_scanner_at_boot() {
        error!("Refusing to start: {error}");
        return Err(std::io::Error::other(error));
    }

    #[cfg(feature = "billing")]
    let quota_state = {
        let quota_manager = Arc::new(botbilling::quotas::QuotaManager::new_persistent(
            app_state.conn.clone(),
        ));
        botbilling::middleware::create_quota_middleware_state(quota_manager)
    };

    let app = apply_middleware(
        base_router,
        app_state.clone(),
        ServerLayers {
            cors: sec.cors,
            csrf_manager,
            panic_config,
            security_headers: security_headers_config,
            rate_limit: rate_limit_extension,
            rbac_manager: sec.rbac_manager,
            auth_middleware_state: sec.auth_middleware_state,
            #[cfg(feature = "billing")]
            quota_state,
        },
    );

    listen(app, port, no_security).await
}
pub(super) fn build_base_router(
    app_state: Arc<AppState>,
    api_router: Router<Arc<AppState>>,
    sub_router: Router<()>,
    oauth_state: Arc<botcoreoauth::routes::OAuthState_>,
    site_path: &str,
) -> Router {
    #[cfg(feature = "vibe")]
    std::hint::black_box(site_path);
    #[cfg(feature = "deployment")]
    let base_router = {
        Router::new()
            .merge(api_router.with_state(app_state.clone()))
            .merge(sub_router)
            .nest("/", botcoreoauth::routes::configure(oauth_state))
    };
    #[cfg(not(feature = "deployment"))]
    let base_router = Router::new()
        .merge(api_router.with_state(app_state.clone()))
        .merge(sub_router)
        .nest("/", botcoreoauth::routes::configure(oauth_state));

    #[cfg(feature = "calendar")]
    let base_router = add_calendar_routes(base_router, &app_state);
    #[cfg(feature = "mail")]
    let base_router = add_mail_routes(base_router, &app_state);
    #[cfg(feature = "slides")]
    let base_router = add_slides_routes(base_router, &app_state);
    #[cfg(feature = "plan")]
    let base_router = add_plan_routes(base_router, &app_state);
    #[cfg(feature = "video")]
    let base_router = add_video_routes(base_router, &app_state);
    #[cfg(feature = "workspaces")]
    let base_router = add_workspaces_routes(base_router, &app_state);
    // #3321 — Vault credentials (metadata + audited reveal/rotate).
    #[cfg(feature = "security")]
    let base_router = add_vault_routes(base_router, &app_state);
    #[cfg(feature = "products")]
    let base_router = add_products_routes(base_router, &app_state);
    #[cfg(feature = "tickets")]
    let base_router = add_tickets_routes(base_router, &app_state);
    #[cfg(feature = "people")]
    let base_router = add_people_routes(base_router, &app_state);
    #[cfg(feature = "attendant")]
    let base_router = add_attendant_routes(base_router, &app_state);
    #[cfg(not(feature = "vibe"))]
    let base_router = base_router.nest_service("/static", ServeDir::new(site_path));

    let ui_path = std::env::var("BOTUI_PATH").unwrap_or_else(|_| {
        if std::path::Path::new("./botui/ui/suite").exists() {
            "./botui/ui/suite".to_string()
        } else if std::path::Path::new("../botui/ui/suite").exists() {
            "../botui/ui/suite".to_string()
        } else {
            "./botui/ui/suite".to_string()
        }
    });
    let ui_path_exists = std::path::Path::new(&ui_path).exists();
    let use_embedded_ui = !ui_path_exists && crate::embedded_ui::has_embedded_ui();

    if ui_path_exists {
        // #3087 — ServeDir answers `text/html` with no charset; declare UTF-8.
        let utf8_router = |dir: ServeDir| {
            axum::Router::new()
                .fallback_service(dir)
                .layer(axum::middleware::map_response(with_utf8_charset))
        };
        // Unmatched paths serve the desktop shell, because the suite routes its
        // applications on the client. A path belonging to a machine-facing
        // surface is not an application route though: answering the shell meant
        // `200 text/html` was returned to callers that expected JSON, DAV XML or
        // an acknowledgement, which is how a whole family of unreachable
        // endpoints stayed invisible (see the axum 0.7 `:param` spelling).
        // Joined as a path: on Windows the interface folder is a `\\?\` path,
        // which does not accept `/` as a separator.
        let shell_path = std::path::Path::new(&ui_path)
            .join("desktop.html")
            .to_string_lossy()
            .into_owned();
        // #3312 — the UI tree carries `window.GB_LOGIN_URL` on every HTML page
        // (suite apps, the desktop shell answered for unmatched app routes).
        // The layer is innermost here, so it only rewrites what a handler or
        // the static service actually produced; JSON, XML, CSS, JS and image
        // responses pass through untouched.
        base_router
            .nest(
                "/auth",
                utf8_router(ServeDir::new(format!("{}/auth", ui_path))),
            )
            .nest("/suite", utf8_router(ServeDir::new(&ui_path)))
            .nest(
                "/themes",
                utf8_router(ServeDir::new(format!("{}/../themes", ui_path))),
            )
            .fallback(
                move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
                    let shell_path = shell_path.clone();
                    async move { fallback_response(&uri, &headers, &shell_path).await }
                },
            )
            .layer(axum::middleware::from_fn(
                login_url_injection::inject_login_url_middleware,
            ))
    } else if use_embedded_ui {
        // #3312 — the embedded suite tree answers the same pages, so it carries
        // the same global.
        base_router.merge(crate::embedded_ui::embedded_ui_router().layer(
            axum::middleware::from_fn(login_url_injection::inject_login_url_middleware),
        ))
    } else {
        base_router
    }
}
/// A path that belongs to a machine-facing surface — the API, the DAV router,
/// an inbound webhook or well-known discovery — rather than an application
/// route. Such a caller expects JSON, DAV XML or an acknowledgement, never the
/// desktop shell.
fn is_machine_facing(path: &str) -> bool {
    ["/api/", "/caldav", "/webhook", "/.well-known/"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

/// Answers a request no route matched.
///
/// An application route receives the desktop shell. A path that belongs to the
/// API, the DAV router or an inbound webhook receives a `404` naming the path,
/// so a route that is missing — or declared with the wrong parameter syntax — is
/// reported instead of being masked by a successful HTML response.
pub(super) async fn fallback_response(
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
    shell_path: &str,
) -> axum::response::Response {
    use axum::response::IntoResponse;

    let path = uri.path();
    if is_machine_facing(path) {
        let locale = botcore::i18n::locale_from_headers(headers);
        return (
            axum::http::StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({
                "error": "not_found",
                "message": botcore::i18n::t(&locale, "error-http-no-route"),
                "path": path,
            })),
        )
            .into_response();
    }

    match tokio::fs::read(shell_path).await {
        Ok(bytes) => (
            [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
            bytes,
        )
            .into_response(),
        Err(error) => {
            log::error!("Failed to read the desktop shell at {shell_path}: {error}");
            axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
#[path = "run_axum_server_tests.rs"]
mod tests;
