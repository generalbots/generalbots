pub mod assets;
pub mod cloud;
pub mod constants;
pub mod html_login_url;
pub mod js_escape;
pub mod legacy_redirects;
pub mod local_static;
pub mod login;
pub mod proxy;
pub mod safe_path;
pub mod security_headers;
pub mod suite;
pub mod suite_ops;
pub mod tls_policy;
pub mod ws;
mod ws_proxy_loop;

/// Declares UTF-8 on a text response that did not state a charset.
///
/// The suite is served from disk with `ServeDir`, which derives `text/html`
/// from the extension and stops there. The browser then decoded the page and
/// every script it loaded as windows-1252, so a UTF-8 middle dot arrived as
/// `Â·` and one settings card read mojibake (#3087). The bytes are already
/// UTF-8: this only says so.
pub(crate) async fn with_utf8_charset(
    mut response: axum::response::Response,
) -> axum::response::Response {
    use axum::http::header::CONTENT_TYPE;

    let declared = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if let Some(mime) = declared {
        if mime.starts_with("text/") && !mime.contains("charset") {
            if let Ok(value) = axum::http::HeaderValue::from_str(&format!("{mime}; charset=utf-8"))
            {
                response.headers_mut().insert(CONTENT_TYPE, value);
            }
        }
    }
    response
}

/// Content type for a file served from the embedded asset map.
///
/// The embed path used to answer plain `text/html` / `text/javascript` with no
/// charset, so the browser decoded the page and every script it loaded as
/// windows-1252: a UTF-8 middle dot arrived as `Â·` and the whole settings page
/// was mojibake (#3087). `text/*` is UTF-8 everywhere in this tree, so the
/// charset is appended here instead of at each call site.
pub(crate) fn embedded_content_type(mime: &str) -> String {
    if mime.starts_with("text/") && !mime.contains("charset") {
        format!("{mime}; charset=utf-8")
    } else {
        mime.to_string()
    }
}

pub use self::assets::serve_favicon;
#[cfg(feature = "embed-ui")]
pub use self::assets::{
    handle_embedded_asset, handle_embedded_root_asset, handle_embedded_wizard_asset,
    handle_site_root_asset,
};
pub use self::cloud::*;
pub use self::constants::get_ui_root;
pub use self::legacy_redirects::*;
pub use self::login::{
    serve_login_cloud, serve_login_images, serve_login_index, serve_login_js, serve_login_signup,
    serve_login_suite,
};
pub use self::proxy::*;
pub use self::suite::*;
pub use self::suite_ops::*;
pub use self::ws::*;

use axum::{
    extract::{DefaultBodyLimit, OriginalUri, Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{any, get},
    Router,
};
#[cfg(not(feature = "embed-ui"))]
use log::info;
use std::path::Path;
#[cfg(not(feature = "embed-ui"))]
use tower::Layer;
use tower_http::compression::CompressionLayer;
#[cfg(not(feature = "embed-ui"))]
use tower_http::services::{ServeDir, ServeFile};
#[cfg(not(feature = "embed-ui"))]
use tower_http::set_header::SetResponseHeaderLayer;

use crate::shared::AppState;
#[cfg(not(feature = "embed-ui"))]
use crate::ui_server::constants::SUITE_DIRS;
use crate::ui_server::constants::{ROOT_FILES, SITE_ROOT_FILES};
use botsecurity_core::headers::with_security_headers;

#[cfg(not(feature = "embed-ui"))]
use crate::ui_server::html_login_url::with_login_url;

/// Applies the shared IMP-09 header layer (botserver uses the same one), then
/// the BotUI-only rollout rules from `security_headers`.
///
/// Must be the last thing done to a router: axum only layers routes that
/// already exist, and wrapping the finished router is what puts the headers on
/// fallbacks, static files and error responses as well as on 200s. The
/// BotUI middleware is outermost so it can post-process the shared layer's
/// output (report-only CSP, TLS-gated HSTS).
fn harden(router: Router) -> Router {
    with_security_headers(router, security_headers::ui_security_headers_config())
        // #2777 — cap bodies before any extractor runs (the default axum cap
        // is only 2 MiB). `proxy_api` reads the body itself with a path-aware
        // cap: the Drive and video upload routes it serves keep their larger
        // backend budgets, so no route needs a `DefaultBodyLimit::disable()`.
        .layer(DefaultBodyLimit::max(proxy_body_limit_bytes()))
        .layer(CompressionLayer::new())
        .layer(axum::middleware::from_fn(
            security_headers::ui_header_policy,
        ))
}

fn create_api_router() -> Router<AppState> {
    Router::new()
        .route("/health", get(api_health))
        .route("/client-error", axum::routing::post(handle_client_error))
        // Backend API WebSocket endpoints (/api/terminal/ws, /api/browser/.../ws)
        // need a real WS proxy — the reqwest-based fallback cannot tunnel
        // upgrades. These routes must come BEFORE the fallback.
        .route("/terminal/ws", get(api_ws_proxy))
        .route("/speech/duplex", get(api_ws_proxy))
        .route("/browser/session/:id/agent/ws", get(api_ws_proxy))
        // #1843 — the shared VM tab surface streams frames over this socket.
        .route("/browser/session/:id/stream", get(api_ws_proxy))
        // A nested router cannot carry its own fallback: Axum rejects merging
        // two fallback MethodRouters when the parent installs the UI fallback.
        // An explicit catch-all preserves the proxy behavior without creating
        // a second fallback.
        .route("/*path", any(proxy_api))
}

fn create_ws_router() -> Router<AppState> {
    Router::new()
        .route("/task-progress", get(ws_task_progress_proxy))
        .route("/task-progress/:task_id", get(ws_task_progress_proxy))
        .route("/autotask", get(ws_task_progress_proxy))
        .route("/*path", any(ws_proxy))
}

fn create_apps_router() -> Router<AppState> {
    Router::new().route("/*path", any(proxy_api))
}

fn create_ui_router() -> Router<AppState> {
    Router::new().route("/*path", any(proxy_api))
}

/// Narrow proxy for the Cloud/Login HTMX fragments (#4241). Only GET/HEAD to
/// an allowlisted fragment path reaches the owning botserver router; static
/// sidebar assets keep working, unknown paths are 404 and writes are 405.
/// Personalized fragments always carry `Cache-Control: no-store`.
async fn segment_fragment_proxy(
    state: AppState,
    uri: OriginalUri,
    req: Request<axum::body::Body>,
    sidebar: bool,
) -> Response {
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let path = uri.path().to_string();
    if path == "/cloud/partials/sidebar.html" {
        let sidebar_path = "partials/sidebar.html".to_string();
        return if sidebar {
            login::serve_login_cloud(axum::extract::Path(sidebar_path)).await
        } else {
            cloud::serve_cloud(axum::extract::Path(sidebar_path), OriginalUri(uri)).await
        };
    }
    let Some(policy) = cloud::cloud_fragment_policy(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut response = proxy_api(State(state), OriginalUri(uri), req).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    // The policy is enforced here; the backend still resolves auth/CSRF itself.
    if matches!(policy, cloud::CloudFragmentPolicy::Protected) {
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("Cookie"));
    }
    response
}

async fn cloud_fragment_proxy(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    req: Request<axum::body::Body>,
) -> Response {
    segment_fragment_proxy(state, OriginalUri(uri), req, false).await
}

async fn login_fragment_proxy(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    req: Request<axum::body::Body>,
) -> Response {
    segment_fragment_proxy(state, OriginalUri(uri), req, true).await
}

async fn legacy_crm_redirect() -> Redirect {
    Redirect::permanent("/suite/xrm/xrm.html")
}

/// #3517 — the standalone Compliance app was retired. Old `/compliance` and
/// `/suite/compliance` links land on administrator Settings, where the audit
/// log that survived the removal is readable, instead of booting a removed app
/// id (which resolved the path as a bot name and bounced to login).
pub fn compliance_redirect_target() -> &'static str {
    "/suite/settings/index.html?view=admin"
}

async fn legacy_compliance_redirect() -> Redirect {
    Redirect::permanent(compliance_redirect_target())
}

fn add_static_routes(router: Router<AppState>, _suite_path: &Path) -> Router<AppState> {
    #[cfg(feature = "embed-ui")]
    {
        let mut r = router.route("/suite/:dir/*path", get(handle_embedded_asset));

        for file in ROOT_FILES {
            r = r.route(&format!("/suite/{}", file), get(handle_embedded_root_asset));
        }
        for file in SITE_ROOT_FILES {
            r = r.route(&format!("/{}", file), get(handle_site_root_asset));
        }
        // First-run wizard: static, outside the suite shell.
        r = r.route("/wizard/*path", get(handle_embedded_wizard_asset));
        r
    }
    #[cfg(not(feature = "embed-ui"))]
    {
        // Static assets must be revalidated (304 when unchanged) instead of
        // served from the browser's heuristic cache: after a deploy the old
        // module JS otherwise keeps executing until the cache TTL expires
        // (observed with a stale docs/99_init.js after the office fixes).
        let no_cache = || {
            SetResponseHeaderLayer::overriding(
                axum::http::HeaderName::from_static("cache-control"),
                axum::http::HeaderValue::from_static("no-cache"),
            )
        };
        let mut r = router;
        for dir in SUITE_DIRS {
            let path = _suite_path.join(dir);
            info!("Adding route for /suite/{} -> {:?}", dir, path);
            // #3312 — every app page served from disk carries
            // `window.GB_LOGIN_URL`; only its HTML responses are rewritten.
            r = r.nest_service(
                &format!("/suite/{dir}"),
                with_login_url(no_cache().layer(ServeDir::new(path.clone()))),
            );
        }

        let wizard_path = get_ui_root().join("wizard");
        info!("Adding route for /wizard -> {:?}", wizard_path);
        r = r.nest_service("/wizard", no_cache().layer(ServeDir::new(wizard_path)));

        for file in ROOT_FILES {
            let path = _suite_path.join(file);
            // #3312 — the desktop shell (`/suite/desktop.html`) is one of the
            // pages that must hand an expired session to the platform login.
            r = r.nest_service(
                &format!("/suite/{}", file),
                with_login_url(no_cache().layer(ServeFile::new(path))),
            );
        }

        let ui_root = get_ui_root();
        for file in SITE_ROOT_FILES {
            let path = ui_root.join(file);
            r = r.nest_service(
                &format!("/{}", file),
                no_cache().layer(ServeFile::new(path)),
            );
        }
        r
    }
}

pub fn configure_router() -> Router {
    let suite_path = get_ui_root().join("suite");
    let state = AppState::new();

    let mut router = Router::new()
        .route("/health", get(health))
        .route("/favicon.ico", get(serve_favicon))
        .nest("/api", create_api_router())
        .nest("/ui", create_ui_router())
        .nest("/ws", create_ws_router())
        .nest("/apps", create_apps_router())
        .route("/", get(index))
        .route("/minimal", get(serve_minimal))
        .route(
            "/migration",
            get(|| async { Redirect::temporary("/suite/desktop.html?app=migration") }),
        )
        // #3376 — Message Templates live in Campaigns' Templates tab; old
        // `/templates` bookmarks redirect there with the template id intact.
        .route("/templates", get(legacy_templates_redirect))
        .route("/templates/", get(legacy_templates_redirect))
        .route("/templates-app", get(legacy_templates_redirect))
        .route("/templates-app/", get(legacy_templates_redirect))
        // #3555 — `/suite/widgets/clock.html` was the retired duplicate Clock
        // widget (#3424). Saved widget links land on the one Clock surface.
        .route(
            "/suite/widgets/clock.html",
            get(|| async { Redirect::temporary("/suite/clock/clock.html?widget=1") }),
        )
        .route("/suite", get(serve_suite));

    // Server-generated HTMX fragments live in botserver, not as static
    // files. Register them with an explicit static dir segment so they win
    // over the /suite/{dir} ServeDir nests — matchit ranks static segments
    // above the `:dir` param, so the generic param form never matched and
    // the ServeDir returned 404.
    #[cfg(not(feature = "embed-ui"))]
    for dir in SUITE_DIRS {
        router = router
            .route(&format!("/suite/{dir}/fragments/*path"), any(proxy_api))
            .route(&format!("/suite/{dir}/modals/*path"), any(proxy_api))
            .route(&format!("/suite/{dir}/forms/*path"), any(proxy_api))
            .route(&format!("/suite/{dir}/partials/*path"), any(proxy_api));
    }
    // The explicit routes above cover every disk-served suite directory. Do
    // not add an overlapping `:dir` catch-all here: `any(...)` is an Axum
    // fallback MethodRouter, and merging it with the explicit route panics.
    #[cfg(feature = "embed-ui")]
    {
        router = router
            .route("/suite/:dir/fragments/*path", any(proxy_api))
            .route("/suite/:dir/modals/*path", any(proxy_api))
            .route("/suite/:dir/forms/*path", any(proxy_api))
            .route("/suite/:dir/partials/*path", any(proxy_api));
    }

    // CalDAV clients probe the well-known path first and then speak DAV against
    // /caldav. The reverse proxy in front of this server forwards every
    // non-/api path here, so without an explicit route the desktop shell
    // answered with HTML and no calendar client could ever sync. Both paths are
    // proxied to the backend, which owns the DAV router.
    //
    // `/caldav/` is listed separately because the catch-all does not match a
    // bare trailing slash here, and the DAV root is exactly where the discovery
    // redirect lands — without it the client received the static layer's
    // `405 GET,HEAD` for the root collection (#1336).
    router = router
        .route("/.well-known/caldav", any(proxy_api))
        .route("/caldav", any(proxy_api))
        .route("/caldav/", any(proxy_api))
        .route("/caldav/*path", any(proxy_api));

    // Inbound channel deliveries live outside /api: Telegram posts to
    // /webhook/telegram and Meta to /webhook/whatsapp. The platform proxy
    // routes every non-/api path to this server, so without an explicit route
    // the static layer answered (GET 200, POST 405) and no channel could ever
    // receive a message on a bot host (#1327).
    router = router.route("/webhook/*path", any(proxy_api));

    // #3078 — a published hotsite (`/render/:slug`) and its public form
    // endpoint (`/forms/:slug/submit-form`) live in botserver. The platform
    // proxy sends every non-/api path here, so without an explicit route the
    // static fallback answered the desktop shell and a campaign link could
    // never resolve on the suite origin.
    router = router
        .route("/render/*path", any(proxy_api))
        .route("/forms/*path", any(proxy_api));

    // #3329 — old CRM deep links land on XRM.
    router = router
        .route("/suite/crm", get(legacy_crm_redirect))
        .route("/suite/crm/*path", get(legacy_crm_redirect));
    // #3327 — the same link at the host root (`/crm`), used by saved URLs and
    // by the desktop shell's path-based app resolution.
    router = router
        .route("/crm", get(legacy_crm_redirect))
        .route("/crm/*path", get(legacy_crm_redirect));

    // #3517 — the retired Compliance app used both the host root and the
    // `/suite/` spelling. Redirect before the desktop shell treats the segment
    // as a bot name.
    router = router
        .route("/compliance", get(legacy_compliance_redirect))
        .route("/compliance/", get(legacy_compliance_redirect))
        .route("/compliance/*path", get(legacy_compliance_redirect))
        .route("/suite/compliance", get(legacy_compliance_redirect))
        .route("/suite/compliance/", get(legacy_compliance_redirect))
        .route("/suite/compliance/*path", get(legacy_compliance_redirect));

    // #3542 — the retired Concierge shortcut lands in Chat with the goal
    // planning control instead of a removed app or a direct `/suite/` 404.
    router = router
        .route("/concierge", get(legacy_concierge_redirect))
        .route("/concierge/", get(legacy_concierge_redirect))
        .route("/concierge/*path", get(legacy_concierge_redirect))
        .route("/suite/concierge", get(legacy_concierge_redirect))
        .route("/suite/concierge/", get(legacy_concierge_redirect))
        .route("/suite/concierge/*path", get(legacy_concierge_redirect));

    router = add_static_routes(router, &suite_path);

    harden(
        router
            .fallback(get(index))
            .with_state(state)
            .layer(DefaultBodyLimit::max(proxy_body_limit_bytes()))
            .layer(axum::middleware::map_response(with_utf8_charset))
            // #3312 — fallback-served suite pages must receive the login
            // origin just like pages returned by the static-file wrappers.
            .layer(axum::middleware::from_fn(
                html_login_url::inject_login_url_middleware,
            )),
    )
}

pub fn configure_cloud_router() -> Router {
    let state = AppState::new();

    harden(
        Router::new()
            .route("/health", get(health))
            // Root → store (no landing page)
            .route("/", get(redirect_to_store))
            // Legacy /cloud/* paths for static assets
            .route("/cloud", get(redirect_to_store))
            .route("/cloud/", get(redirect_to_store))
            .route("/cloud/login", get(redirect_to_login))
            .route("/cloud/login/", get(redirect_to_login))
            .route("/cloud/signup", get(redirect_to_signup))
            .route("/cloud/signup/", get(redirect_to_signup))
            // #4241 — narrow fragment routes win over the asset fallback.
            .route("/cloud/partials/*path", any(cloud_fragment_proxy))
            .route("/cloud/*path", get(serve_cloud))
            // #2942: shared suite CSS and the site-root PWA manifest are
            // requested from the cloud origin too. Literal routes keep the
            // allowlist narrow and win over the cloud-page fallback, so these
            // assets are served from botui/ui with pinned MIME types instead
            // of falling through to a 404 with an empty Content-Type.
            .route(
                "/suite/css/palette-tokens.css",
                get(serve_cloud_shared_asset),
            )
            .route(
                "/suite/css/identity-tokens.css",
                get(serve_cloud_shared_asset),
            )
            .route("/manifest.webmanifest", get(serve_cloud_shared_asset))
            // API, UI, WS nests
            .nest("/api", create_api_router())
            .nest("/ui", create_ui_router())
            .nest("/ws", create_ws_router())
            // All root-level paths resolve to cloud pages
            // e.g. /store → store.html, /plans → plans.html, /js/cloud.js → cloud/js/cloud.js
            .fallback(get(serve_cloud_fallback))
            .with_state(state)
            .layer(DefaultBodyLimit::max(proxy_body_limit_bytes())),
    )
}

pub fn configure_login_router() -> Router {
    let state = AppState::new();

    harden(
        Router::new()
            .route("/health", get(health))
            .route("/", get(serve_login_index))
            .route("/login", get(serve_login_index))
            .route("/login/", get(serve_login_index))
            .route("/signup", get(serve_login_signup))
            .route("/signup/", get(serve_login_signup))
            .route("/js/*path", get(serve_login_js))
            .route("/images/*path", get(serve_login_images))
            // #4241 — allowlisted public/signup/protected fragments are proxied
            // before the cloud static asset fallback.
            .route("/cloud/partials/*path", any(login_fragment_proxy))
            .route("/cloud/*path", get(serve_login_cloud))
            .route("/suite/:dir/*path", get(serve_login_suite))
            .nest("/api", create_api_router())
            .nest("/ws", create_ws_router())
            .fallback(get(serve_login_index))
            .with_state(state)
            .layer(DefaultBodyLimit::max(proxy_body_limit_bytes())),
    )
}

#[cfg(test)]
#[path = "security_headers_tests.rs"]
mod security_headers_tests;
