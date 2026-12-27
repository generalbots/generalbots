use super::*;

/// The tower layers the server applies to every route.
fn csrf_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub(super) struct ServerLayers {
    pub cors: tower_http::cors::CorsLayer,
    pub csrf_manager: Arc<CsrfManager>,
    pub panic_config: PanicHandlerConfig,
    /// IMP-09 header set. Applied outermost (see `apply_middleware`) so error
    /// responses produced by the inner layers carry the headers too.
    pub security_headers: SecurityHeadersConfig,
    pub rate_limit: axum::Extension<Arc<CombinedRateLimiter>>,
    pub rbac_manager: Arc<crate::security::rbac_middleware::RbacManager>,
    pub auth_middleware_state: crate::security::auth::AuthMiddlewareState,
    /// #4645 — live plan-quota enforcement (DB-backed counters).
    #[cfg(feature = "billing")]
    pub quota_state: Arc<botbilling::middleware::QuotaMiddlewareState>,
}

pub(super) fn apply_middleware(
    app: Router,
    app_state: Arc<AppState>,
    layers: ServerLayers,
) -> Router {
    let ServerLayers {
        cors,
        csrf_manager,
        panic_config,
        security_headers: security_headers_config,
        rate_limit: rate_limit_extension,
        rbac_manager,
        auth_middleware_state,
        #[cfg(feature = "billing")]
        quota_state,
    } = layers;
    async fn csrf_cookie_injector(
        manager: Arc<CsrfManager>,
        request: axum::http::Request<axum::body::Body>,
        next: axum::middleware::Next,
    ) -> axum::response::Response {
        // Keep one stable double-submit token per browser: rotate only when the
        // request has none. Replacing it on every response raced concurrent
        // POSTs (the page echoed the previous value) and made cookie-only
        // sessions fail CSRF intermittently.
        let cookie_name = manager.config().cookie_name.clone();
        // Reuse only a nonce this process can still verify: the signing secret
        // is per-process, so a cookie minted before a restart is stale and
        // would fail `validate_double_submit` with "token invalid" forever.
        let existing =
            botsecurity_auth::csrf::extract_csrf_from_headers(request.headers(), &cookie_name)
                .filter(|token| manager.verify_signed_token(token));
        let session_id = request
            .extensions()
            .get::<botsecurity_auth::AuthenticatedUser>()
            .and_then(|user| user.session_id.clone());
        let mut response = next.run(request).await;
        let has_csrf = response
            .headers()
            .get_all(axum::http::header::SET_COOKIE)
            .iter()
            .filter_map(|field| field.to_str().ok()?.split_once('='))
            .any(|(name, _)| name.trim() == cookie_name);
        if !has_csrf {
            let (token, is_new) = match existing {
                Some(token) => (token, false),
                None => (manager.generate_signed_token(), true),
            };
            if is_new {
                if let (Some(session_id), Some(store)) = (
                    session_id.as_deref(),
                    botsecurity_auth::csrf::shared_csrf_store(),
                ) {
                    let token_hash = botsecurity_auth::csrf::csrf_token_hash(&token);
                    let ttl_ms = manager
                        .config()
                        .token_expiry_minutes
                        .saturating_mul(60_000);
                    if let Err(error) = (store.issue)(
                        session_id,
                        &token_hash,
                        csrf_now_ms(),
                        ttl_ms,
                    ) {
                        log::warn!("shared CSRF token issue failed: {error}");
                    }
                }
            }
            let cookie = manager.build_cookie(&token);
            if let Ok(mut cv) = cookie.parse::<axum::http::HeaderValue>() {
                cv.set_sensitive(true);
                response
                    .headers_mut()
                    .append(axum::http::header::SET_COOKIE, cv);
            }
        }
        response
    }

    let app = app
        .layer(axum::middleware::from_fn({
            let name = app_state
                .config
                .as_ref()
                .map(|c| format!("botserver:{}", c.server.host))
                .unwrap_or_else(|| "botserver".to_string());
            move |req, next| {
                let name = name.clone();
                async move { botcore::tracing::tracing_middleware_fn(name, req, next).await }
            }
        }))
        .layer(axum::middleware::from_fn({
            let csrf_manager = csrf_manager.clone();
            move |req, next| {
                let mgr = csrf_manager.clone();
                async move { csrf_cookie_injector(mgr, req, next).await }
            }
        }))
        .layer(axum::middleware::from_fn(auth_rate_limit_middleware))
        .layer(rate_limit_extension)
        .layer(axum::middleware::from_fn(request_id_middleware))
        .layer(axum::middleware::from_fn({
            let csrf_manager = csrf_manager.clone();
            move |req, next| {
                let mgr = csrf_manager.clone();
                async move { csrf_middleware(mgr, req, next).await }
            }
        }))
        .layer(axum::middleware::from_fn(
            move |mut req: axum::http::Request<axum::body::Body>, next: axum::middleware::Next| {
                let rbac = rbac_manager.clone();
                req.extensions_mut().insert(rbac.clone());
                async move {
                    crate::security::rbac_middleware::rbac_middleware_fn(req, next, rbac).await
                }
            },
        ))
        .layer(axum::middleware::from_fn({
            let gate = Arc::new(super::pilot_admission::Gate::from_env(app_state.conn.clone()));
            move |request, next| {
                let gate = Arc::clone(&gate);
                async move { gate.apply(request, next).await }
            }
        }))
        // Resolves DB-backed roles (rbac_user_groups) for cloud-JWT/Zitadel
        // authenticated users, upgrading admins BEFORE the RBAC check runs.
        // Runs after auth (outer) and before rbac (inner) by layer order.
        .layer(axum::middleware::from_fn(
            crate::security::rbac_role_resolver_middleware,
        ));
    // #4645 — quota resolution/enforcement run after auth (outer) and before
    // the route handlers so every live API path is metered.
    #[cfg(feature = "billing")]
    let app = app
        .layer(axum::middleware::from_fn_with_state(
            quota_state.clone(),
            botbilling::middleware::enforce_quota_middleware,
        ))
        .layer(axum::middleware::from_fn_with_state(
            quota_state,
            botbilling::middleware::organization_context_middleware,
        ));
    let app = app
        .layer(axum::middleware::from_fn(
            move |req: axum::http::Request<axum::body::Body>, next: axum::middleware::Next| {
                let state = auth_middleware_state.clone();
                async move {
                    crate::security::auth::auth_middleware_with_providers(req, next, state).await
                }
            },
        ))
        .layer(axum::middleware::from_fn(move |req, next| {
            let config = panic_config.clone();
            async move {
                crate::security::panic_handler::panic_handler_middleware_with_config(
                    req, next, &config,
                )
                .await
            }
        }))
        .layer(axum::Extension(app_state))
        .layer(cors)
        .layer(axum::middleware::from_fn(
            crate::security::cors::strip_proxy_cors_middleware,
        ))
        .layer(TraceLayer::new_for_http());

    // IMP-09: the header layer is outermost so every response leaving the
    // process carries it — including the 401/403/429 rendered by the auth,
    // RBAC, CSRF and rate-limit layers inside it, and the 500 the panic
    // handler renders. Applied as an inner layer (the previous shape) those
    // error responses left the process bare.
    with_security_headers(with_ops_metrics(app), security_headers_config)
}

/// Adds the operational counter middleware (#2116) when the Analytics app is
/// compiled in. Outermost in the stack, so the measured latency is what the
/// caller waited for — including auth, rate limiting and compression. Kept as
/// a function so both configurations share one return point.
#[cfg(feature = "analytics")]
fn with_ops_metrics(router: Router) -> Router {
    router.layer(axum::middleware::from_fn(ops_metrics_middleware))
}

#[cfg(not(feature = "analytics"))]
fn with_ops_metrics(router: Router) -> Router {
    router
}
#[cfg(feature = "calendar")]
pub(super) fn add_calendar_routes(r: Router, s: &Arc<AppState>) -> Router {
    r.merge(crate::calendar::configure_calendar_routes().with_state(Arc::new(s.conn.clone())))
        .merge(crate::calendar::configure_calendar_ui_routes().with_state(Arc::new(s.conn.clone())))
        .merge(crate::calendar::create_caldav_router().with_state(Arc::new(s.conn.clone())))
}
#[cfg(feature = "mail")]
pub(super) fn add_mail_routes(r: Router, s: &Arc<AppState>) -> Router {
    let email_state = crate::email::models::AppState {
        pool: Arc::new(s.conn.clone()),
        get_default_bot: Arc::new(|conn: &mut diesel::PgConnection| {
            // Resolve the real workspace branch instead of the previous
            // hardcoded nil (issue #734); falls back to nil global scope only
            // when no bot is flagged default yet.
            use diesel::prelude::*;
            #[derive(diesel::QueryableByName)]
            #[diesel(check_for_backend(diesel::pg::Pg))]
            struct BranchRow {
                #[diesel(sql_type = diesel::sql_types::Uuid)]
                branch_id: uuid::Uuid,
            }
            diesel::sql_query(
                "SELECT branch_id FROM bots WHERE is_default_for_branch = TRUE LIMIT 1",
            )
            .get_result::<BranchRow>(conn)
            .map(|r| (r.branch_id, "default".to_string()))
            .unwrap_or_else(|_| (uuid::Uuid::nil(), "default".to_string()))
        }),
        // Read receipts need the pixel producer to know whether it is enabled
        // and which first-party host serves the 1x1 image. A stub provider
        // silently disabled every receipt; `EMAIL_READ_PIXEL=false` opts out.
        secrets_provider: Arc::new(|key: &str| match key {
            "email-read-pixel" => {
                Ok(std::env::var("EMAIL_READ_PIXEL").unwrap_or_else(|_| "true".to_string()))
            }
            "server-url" => Ok(std::env::var("GB_PUBLIC_URL")
                .unwrap_or_else(|_| "https://chat.generalbots.org".to_string())),
            _ => Err(format!("secret {key} is not configured for mail")),
        }),
    };
    crate::email::poller::spawn_imap_sync_worker(s.conn.clone());
    r.merge(crate::email::routes::configure(Arc::new(email_state)))
}
#[cfg(feature = "slides")]
pub(super) fn add_slides_routes(r: Router, s: &Arc<AppState>) -> Router {
    let drive = s
        .drive
        .as_ref()
        .map(|repository| crate::slides::drive_adapter::DriveOpsAdapter(repository.clone()));
    let state = Arc::new(crate::slides::SlidesState {
        drive,
        conn: Arc::new(s.conn.clone()),
        bucket_name: s.bucket_name.clone(),
        // Save-back resolves the bot drive bucket from this name; the old
        // hardcoded "default" made every non-default bot skip its
        // `.gbslides.pptx` sibling (#1710).
        get_default_bot: Arc::new(|conn: &mut diesel::PgConnection| {
            use diesel::prelude::*;
            use diesel::OptionalExtension;
            #[derive(diesel::QueryableByName)]
            struct Row {
                #[diesel(sql_type = diesel::sql_types::Text)]
                name: String,
            }
            let name = diesel::sql_query(
                "SELECT name FROM bots WHERE is_default_for_branch = TRUE LIMIT 1",
            )
            .get_result::<Row>(conn)
            .optional()
            .ok()
            .flatten()
            .map(|row| row.name)
            .unwrap_or_else(|| "default".to_string());
            (uuid::Uuid::nil(), name)
        }),
        revoke_links: None,
    });
    r.merge(
        crate::slides::routes::configure_slides_routes()
            .layer(axum::middleware::from_fn(
                crate::slides::user_middleware::slides_user_middleware,
            ))
            .with_state(state),
    )
}
#[cfg(feature = "plan")]
pub(super) fn add_plan_routes(r: Router, s: &Arc<AppState>) -> Router {
    crate::plan::set_pool(s.conn.clone());
    crate::plan::load_from_db();
    r.merge(crate::plan::configure_plan_routes())
}
#[cfg(feature = "video")]
pub(super) fn add_video_routes(r: Router, s: &Arc<AppState>) -> Router {
    r.merge(crate::video::configure_video_routes().with_state(Arc::new(
        botvideo::routes::AppState {
            conn: s.conn.clone(),
            cache: None,
        },
    )))
    .merge(
        crate::video::configure_video_ui_routes().with_state(Arc::new(
            botvideo::routes::AppState {
                conn: s.conn.clone(),
                cache: None,
            },
        )),
    )
}
#[cfg(feature = "workspaces")]
pub(super) fn add_workspaces_routes(r: Router, s: &Arc<AppState>) -> Router {
    let make_state = || {
        Arc::new(botworkspaces::WorkspacesState {
            pool: Arc::new(s.conn.clone()),
            get_default_bot: (|_conn: &mut diesel::PgConnection| uuid::Uuid::nil())
                as fn(&mut diesel::PgConnection) -> uuid::Uuid,
        })
    };
    r.merge(crate::workspaces::configure_workspaces_routes().with_state(make_state()))
        .merge(crate::workspaces::configure_workspaces_ui_routes().with_state(make_state()))
}
/// #3321 — Vault credentials API. The app is part of every security-enabled
/// tier, even where the product profile hides it from the launcher.
#[cfg(feature = "security")]
pub(super) fn add_vault_routes(r: Router, s: &Arc<AppState>) -> Router {
    r.merge(crate::vault::configure_vault_routes().with_state(s.clone()))
}
#[cfg(feature = "products")]
pub(super) fn add_products_routes(r: Router, s: &Arc<AppState>) -> Router {
    let make_state = || {
        Arc::new(botproducts::ProductsState {
            pool: Arc::new(s.conn.clone()),
            get_default_bot: Some(
                (|_conn: &mut diesel::PgConnection| uuid::Uuid::nil())
                    as fn(&mut diesel::PgConnection) -> uuid::Uuid,
            ),
        })
    };
    r.merge(crate::products::configure_products_routes().with_state(make_state()))
        .merge(crate::products::configure_products_api_routes().with_state(make_state()))
}
#[cfg(feature = "tickets")]
pub(super) fn add_tickets_routes(r: Router, s: &Arc<AppState>) -> Router {
    let make_state = || {
        Arc::new(bottickets::TicketsState {
            pool: Arc::new(s.conn.clone()),
            get_default_bot: (|_conn: &mut diesel::PgConnection| uuid::Uuid::nil())
                as fn(&mut diesel::PgConnection) -> uuid::Uuid,
        })
    };
    r.merge(crate::tickets::configure_tickets_routes().with_state(make_state()))
        .merge(crate::tickets::ui::configure_tickets_ui_routes().with_state(make_state()))
        .merge(crate::tickets::itsm::configure_itsm_routes().with_state(make_state()))
        .merge(crate::tickets::itsm::configure_itsm_ui_routes().with_state(make_state()))
}
#[cfg(feature = "people")]
pub(super) fn add_people_routes(r: Router, s: &Arc<AppState>) -> Router {
    let people_state = Arc::new(crate::people::PeopleState {
        pool: Arc::new(s.conn.clone()),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| uuid::Uuid::nil()),
    });
    r.merge(crate::people::configure_people_routes().with_state(people_state.clone()))
        .merge(crate::people::ui::configure_people_ui_routes().with_state(people_state))
}
#[cfg(feature = "attendant")]
pub(super) fn add_attendant_routes(r: Router, s: &Arc<AppState>) -> Router {
    r.merge(
        crate::attendant::configure_attendant_routes().with_state(Arc::new(
            botattendant::AttendantConfig {
                pool: Arc::new(s.conn.clone()),
                get_default_bot: (|_conn: &mut diesel::PgConnection| uuid::Uuid::nil())
                    as fn(&mut diesel::PgConnection) -> uuid::Uuid,
            },
        )),
    )
    .merge(
        crate::attendant::configure_attendant_ui_routes().with_state(Arc::new(
            botattendant::AttendantConfig {
                pool: Arc::new(s.conn.clone()),
                get_default_bot: (|_conn: &mut diesel::PgConnection| uuid::Uuid::nil())
                    as fn(&mut diesel::PgConnection) -> uuid::Uuid,
            },
        )),
    )
}
pub(crate) async fn listen(app: Router, port: u16, no_security: bool) -> std::io::Result<()> {
    crate::main_module::listen_impl::listen(app, port, no_security).await
}
