//! The platform's anonymous/public route declarations (#2133).
//!
//! Every entry is an exact `(method, path)` pair, a parameterized path
//! (`:id`) or a declared trailing `/*` wildcard. There is no bare-prefix
//! entry: `/api/auth` does not admit `/api/auth/directory-config`, and
//! `/api/products/items` does not admit `POST /api/products/items`.
//!
//! Adding a route here is a security decision, so each block states why the
//! route may run without a session. If a route cannot be justified with one of
//! the [`PublicAccess`] kinds, it stays authenticated.

use axum::http::Method;

use super::config::{AuthConfigError, PublicAccess, PublicRoute};

/// Every route reachable without a session in a botserver deployment.
///
/// Invalid declarations are refused (fail closed) and logged instead of being
/// silently widened into a namespace.
#[must_use]
pub fn platform_public_routes() -> Vec<PublicRoute> {
    let mut routes = RouteList::new();

    // ── Health and static, caller-independent metadata ──────────────────────
    routes.read("/health");
    routes.read("/api/health");
    routes.read("/api/product");
    routes.read("/api/whats-new");
    routes.read("/api/manifest");
    // #2767 — `/api/setup/status` is NOT anonymous: it fingerprints a fresh
    // install. The setup wizard calls it only after authentication.
    // Public bot profile: the chat shell asks whether a bot exists before the
    // visitor has an account.
    routes.read("/api/bot/public");
    routes.read("/api/weather");

    // ── Translations (no tenant data) ───────────────────────────────────────
    routes.read("/api/i18n/locales");
    // `/api/i18n/preference` is NOT here: it is caller-scoped and already
    // rejects a caller without a verified token.
    routes.read("/api/i18n/:locale");

    // ── Launcher catalog ────────────────────────────────────────────────────
    // The desktop launcher renders before login; the handler serves the app
    // registry only (#1342). The integrations catalog stays authenticated: it
    // exposes provider auth profiles, OAuth flow metadata, credential field
    // schemas, setup guidance and roadmap status (#2351).
    routes.read("/api/apps/catalog");

    // ── Public bot access check ─────────────────────────────────────────────
    // Answers "is this bot public?" before any token exists. Only the exact
    // access route: bot config and mutations stay authenticated.
    routes.read("/api/bots/:bot_name/access");

    // ── Host and TLS lookups used by the UI server and the proxy ────────────
    routes.read("/api/domains/resolve");
    // Caddy's on-demand TLS decision runs during the TLS handshake, before any
    // HTTP request (and therefore any Authorization header) exists.
    routes.read("/api/domains/tls-ask");

    // ── CalDAV discovery ────────────────────────────────────────────────────
    // Native clients probe the well-known URL and authenticate with HTTP
    // Basic; the credential is resolved into a user by the auth middleware.
    routes.read_method(Method::GET, "/.well-known/caldav");
    // PROPFIND is a WebDAV verb, not one of the standard `Method` constants.
    routes.read_token("PROPFIND", "/.well-known/caldav");

    // ── Public store catalog (read only) ────────────────────────────────────
    // Browsing plans/offers/store needs no account. Writes (checkout,
    // purchase, payment cards) are deliberately absent.
    routes.read("/api/cloud/store");
    routes.read("/api/cloud/plans");
    routes.read("/api/cloud/plans/:plan_id");
    routes.read("/api/cloud/offers");
    routes.read("/api/cloud/llm-providers");
    // #4227 — public storefront seller directory, published offers, trusted
    // origin resolution and browser-bound signup selection. Selection writes
    // only create an opaque row bound to the browser flow cookie; no account,
    // customer, invoice or auth credential is created without the auth flow.
    routes.read("/api/cloud/storefront/providers");
    routes.read("/api/cloud/storefront/offers");
    routes.read("/api/cloud/storefront/resolve");
    routes.read("/api/cloud/storefront/context");
    routes.read("/api/cloud/storefront/handoff");
    routes.form(Method::POST, "/api/cloud/storefront/context");
    routes.form(Method::POST, "/api/cloud/storefront/context/clear");
    // #4241 — public Cloud/Login HTMX fragments. Offers and templates contain
    // only caller-independent catalogue data; signup status is authorized by
    // the HttpOnly gb-signup-resume cookie inside the handler.
    routes.read("/cloud/partials/public/offers");
    routes.read("/cloud/partials/public/templates");
    routes.read("/cloud/partials/offers");
    routes.read("/cloud/partials/templates");
    routes.read("/cloud/partials/signup/status");
    // #4235 — read-only catalog comparison, no account or checkout data.
    routes.read("/cloud/partials/plans/standard/compare");
    // #2538 — published site pages and their public form endpoint. Only the
    // immutable published snapshot is rendered; drafts stay authenticated.
    routes.read("/render/:slug/*");
    routes.read("/render/:slug");
    routes.form(Method::POST, "/forms/:slug/submit");
    routes.form(Method::POST, "/forms/:slug/submit-form");
    // #4442 — explicitly published public vacancy pages, application intake
    // and their sitemap. Internal vacancies are never listed here.
    routes.read("/careers/sitemap.xml");
    routes.read("/careers/:organization");
    routes.read("/careers/:organization/sitemap.xml");
    routes.read("/careers/:organization/:vacancy");
    routes.form(
        Method::POST,
        "/careers/:organization/:vacancy/apply",
    );
    routes.read("/api/catalog/products");
    routes.read("/api/catalog/products/:sku");
    routes.read("/api/catalog/plans");
    routes.read("/api/catalog/prices.json");
    // #2128 — `/api/products/*` is authenticated in full. The public storefront
    // reads `/api/catalog/products` (above); the products API is the tenant
    // catalogue and returns cost/stock, so no route under it is anonymous. A
    // write can therefore never be reached through a former prefix.

    // ── Authentication entry points ─────────────────────────────────────────
    // The request carries the credential being verified; there is no session
    // yet. These are the only write routes allowed without a signature.
    routes.read("/api/auth");
    routes.read("/api/auth/me");
    routes.credential(Method::POST, "/api/auth/login");
    routes.credential(Method::POST, "/api/auth/logout");
    routes.credential(Method::POST, "/api/auth/refresh");
    // #4638 — login device pairing: a new device presents the short-lived code
    // generated by an already signed-in page; the handler consumes it itself.
    routes.credential(Method::POST, "/api/auth/pair/claim");
    routes.credential(Method::POST, "/api/auth/pair/deny");
    routes.credential(Method::POST, "/api/auth/2fa/verify");
    routes.credential(Method::POST, "/api/auth/2fa/resend");
    routes.credential(Method::POST, "/api/auth/bootstrap");
    // #4244 — isolated training colleague sign-in and the sample run read/write
    // surface. Every handler authenticates either a normal owner session or a
    // run-bound `gbs_` colleague token itself; these declarations only let the
    // request reach the handler. Writes are credential-entry/gated by the
    // handler and same-origin CSRF checks.
    routes.credential(Method::POST, "/api/settings/sample/sign-in");
    routes.capability("/api/settings/sample/runs/:run/status");
    routes.capability("/api/settings/sample/runs/:run/records");
    routes.credential(Method::POST, "/api/settings/sample/runs/:run/records/:key/transition");
    routes.credential(Method::POST, "/api/settings/sample/runs/:run/participants/:id/credentials");
    routes.credential(Method::POST, "/api/settings/sample/runs/:run/participants/:id/revoke");
    routes.credential(Method::POST, "/api/settings/sample/runs/:run/reset");
    routes.capability("/api/settings/sample/runs/:run/drive");
    routes.capability("/api/settings/sample/runs/:run/drive/content");
    routes.credential(Method::POST, "/api/settings/sample/runs/:run/drive/update");
    routes.capability("/api/settings/sample/runs/:run/events");
    // The browser extension pairs with a short-lived code generated by the
    // signed-in web UI; the handler verifies and consumes the code itself.
    routes.credential(Method::POST, "/api/ai-accounts/free/pair");
    // #4638 — rotate the Free AI relay refresh token (credential in body).
    routes.credential(Method::POST, "/api/ai-accounts/free/pair/refresh");
    routes.credential(Method::POST, "/api/cloud/auth/login");
    routes.credential(Method::POST, "/api/cloud/auth/signup");
    // #4591 — login discovery: enabled provider id/name/start URL only. The
    // exact read route is public; every sibling under `/api/cloud/auth/*`
    // stays authenticated (see the regression test below).
    routes.read("/api/cloud/auth/providers");
    // #4593 — Cloud OIDC login start/callback. Start mints a signed state and
    // browser-binding cookie; callback verifies that state, nonce, PKCE, JWKS
    // signature and provider claims before linking/session issuance. Every
    // sibling path stays authenticated.
    routes.webhook(Method::GET, "/api/cloud/auth/oauth/:provider/start");
    routes.webhook(Method::GET, "/api/cloud/auth/oauth/:provider/callback");
    // Browser hop from the login domain; the handler verifies the SSO token.
    routes.webhook(Method::GET, "/api/auth/suite-sso");
    // `/api/auth/directory-config` is intentionally absent: it exposes the
    // identity-provider URL and must not be reachable anonymously (#2133).

    // ── Capability-token routes (read only) ─────────────────────────────────
    // The token is an unguessable value carried in the path/query and verified
    // by the handler before any tenant data is read.
    routes.capability("/api/files/public/:token");
    routes.capability("/api/terminal/ws");
    routes.capability("/api/marketing/track/open/:token");
    // Email click tracking (#2139): the destination is a signed query
    // parameter (`u`/`e`/`s`), so the only place this route redirects to is a
    // URL the server signed into the sent email. The legacy path shape
    // (`…/click/:id/<destination>`) is declared so an old link answers an
    // explicit 400 instead of being widened into a namespace.
    routes.capability("/api/marketing/track/click/:id");
    routes.capability("/api/marketing/track/click/:id/*");
    // Caddy forward-auth: the proxy calls it without a token; the handler
    // validates the domain cookie/JWT itself.
    routes.capability("/api/vibe/domain-auth");
    // Attachment preview and agent workspace reads cannot send an
    // Authorization header from an <iframe>/<img>; the handler verifies the
    // `access_token` query parameter (#1582).
    routes.capability("/api/agent/vm/file");
    routes.capability("/api/agent/vm/files");
    routes.capability("/api/chat/attachments/preview");
    // Docs share links (#2253): the URL carries the unguessable token minted by
    // `POST /api/collab/links`; the handler resolves it to exactly one document
    // and answers a read-only body. The link grants a view, never a write, so
    // no mutating Docs route is declared here.
    routes.capability("/api/docs/shared/:token");
    // #3059 — the same read-only capability for a shared deck: the token names
    // exactly one presentation and the handler never writes.
    routes.capability("/api/slides/shared/:token");
    // #4853 — anonymous share-link viewers report bounded open/slide-enter
    // analytics for exactly the deck named by the unguessable token. The
    // handler verifies the live link, measurement consent, opaque IDs and
    // per-session/deck rate limits, and writes only analytics rows.
    routes.capability_write(Method::POST, "/api/slides/shared/:token/events");
    routes.capability_write(Method::POST, "/api/slides/shared/:token/slide-enter");

    // ── Inbound provider webhooks (handler verifies the call) ───────────────
    // SCIM 2.0 (#3154): the request carries a dedicated SCIM bearer token, not
    // a GB session. ScimTokenVerifier checks it in constant time before any
    // handler runs; the global session gate and RBAC matrix must not reject the
    // IdP's call first. `/api/scim/v2` is the proxy-reachable mount; `/scim/v2`
    // is kept for in-network callers.
    for path in ["/api/scim/v2/*", "/scim/v2/*"] {
        for method in [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ] {
            routes.webhook(method.clone(), path);
        }
    }
    // Meta verification challenge (GET) and message delivery (POST, signed
    // with X-Hub-Signature-256).
    routes.webhook(Method::GET, "/api/whatsapp/webhook");
    routes.webhook(Method::POST, "/api/whatsapp/webhook");
    // Instagram: verify-token challenge (GET) and signed delivery (POST).
    routes.webhook(Method::GET, "/api/instagram/webhook");
    routes.webhook(Method::POST, "/api/instagram/webhook");
    // Teams Bot Framework HMAC.
    routes.webhook(Method::POST, "/api/msteams/messages");
    // Telegram secret token, global and per-bot.
    routes.webhook(Method::POST, "/webhook/telegram");
    routes.webhook(Method::POST, "/webhook/telegram/:bot_name");
    // Messaging gateway (#3094): a chat platform's outgoing webhook posts from
    // its own infrastructure and holds no session. The handler verifies the
    // bot's outgoing-webhook token from Vault in constant time and refuses an
    // unconfigured one, the same fail-closed rule as the Telegram gate.
    routes.webhook(Method::POST, "/api/channels/:platform/webhook");

    // ── Browser redirects authenticated by a signed state ───────────────────
    // A read receipt is a 1x1 image fetched by the recipient's mail client,
    // which has no session. The only identifier is an unguessable UUID and the
    // response is a fixed GIF; no tenant data is returned. The handler records
    // the read timestamp and address server-side.
    routes.webhook(Method::GET, "/api/email/tracking/pixel/:tracking_id");
    routes.webhook(Method::GET, "/api/email/oauth/callback");
    routes.webhook(Method::GET, "/api/integrations/oauth/:provider/callback");
    routes.webhook(Method::GET, "/api/bots/:bot_id/integrations/oauth/:provider/callback");
    routes.webhook(Method::GET, "/api/external-drives/callback");
    routes.webhook(Method::GET, "/auth/callback");

    // ── Distributed machine enrollment (#4572) ──────────────────────────────
    // A role executable has no user session yet; it presents a short-lived,
    // single-use enrollment token in `x-enrollment-token`, verified by the
    // handler before any machine row is written. Everything else under
    // `/api/scale` remains authenticated.
    routes.webhook(Method::POST, "/api/scale/enroll");
    // Authenticated host-agent channel (#4563): each request carries
    // `x-host-id` + `x-host-token`, verified by hash against `scale_hosts`.
    routes.webhook(Method::POST, "/api/scale/hosts/register");
    routes.webhook(Method::POST, "/api/scale/hosts/heartbeat");
    routes.webhook(Method::POST, "/api/scale/hosts/commands/claim");
    routes.webhook(Method::POST, "/api/scale/hosts/commands/:job_id/complete");
    routes.webhook(Method::POST, "/api/scale/hosts/commands/:job_id/fail");
    // Drain-aware probe used by the generated edge Caddyfile: returns 503
    // while draining and exposes no dependency secrets or tenant data.
    routes.read("/api/scale/edge/ready");

    // ── Peer network (machine callers, shared GB_PEER_TOKEN) ────────────────
    // Peers hold no user session. #2141 — only the machine-to-machine routes
    // are listed here, and every one of them requires the shared token: when
    // GB_PEER_TOKEN is unset they fail closed (503) instead of accepting
    // anonymous payloads. `enable`/`disable` are admin controls and stay
    // authenticated (admin session), so they are deliberately absent.
    routes.read("/api/peer/status");
    routes.read("/api/peer/home-site");
    routes.read("/api/peer/payloads");
    routes.webhook(Method::POST, "/api/peer/register");
    routes.webhook(Method::POST, "/api/peer/heartbeat");
    routes.webhook(Method::POST, "/api/peer/payloads");

    // ── Chat, progress and event-stream WebSockets ──────────────────────────
    // A browser socket cannot set an Authorization header; the handlers resolve
    // `?token=` (chat) or `?access_token=`/cookie (#2503 events) themselves.
    // Only these exact sockets are admitted; `/ws/logs` and `/ws/:id/*` stay private.
    routes.read("/ws");
    routes.read("/ws/:bot_name");
    routes.read("/ws/task-progress");
    routes.read("/ws/task-progress/:task_id");
    routes.read("/ws/free-router");
    routes.capability("/ws/events");
    routes.capability("/ws/events/stream");

    // ── Static asset trees (the one legitimate prefix) ──────────────────────
    // Only file-like paths (a dotted final segment) match, so a server route
    // registered under the same prefix — e.g. `/suite/sheet/fragments/...` —
    // stays authenticated.
    routes.asset("/suite/*");
    routes.read("/suite/about/licenses/NOTICE"); // static notice without an extension
    routes.asset("/static/*");
    routes.asset("/themes/*");
    routes.asset("/auth/*");
    routes.read("/favicon.ico");
    routes.read("/robots.txt");

    routes.finish()
}

/// Routes that must require a session even though a broader public pattern
/// (a `:param` or an asset tree) would match them.
///
/// Deny wins, so this list can only remove access — a new route added under a
/// public pattern stays authenticated until someone adds it here or the
/// pattern is narrowed.
#[must_use]
pub fn platform_private_routes() -> Vec<PublicRoute> {
    let mut routes = RouteList::new();
    // `/ws/:bot_name` admits public-bot chat; the monitoring log stream shares
    // that shape and has no handler-level gate.
    routes.deny(Method::GET, "/ws/logs");
    // `/api/i18n/:locale` serves translation catalogues; the caller-scoped
    // preference endpoint shares that shape and already answers 401, but the
    // transport gate must not treat it as anonymous.
    routes.deny(Method::GET, "/api/i18n/preference");
    routes.finish()
}

/// Collects declarations, refusing an invalid one instead of widening access.
struct RouteList {
    routes: Vec<PublicRoute>,
}

impl RouteList {
    fn new() -> Self {
        Self { routes: Vec::new() }
    }

    fn read(&mut self, pattern: &str) {
        self.push(PublicRoute::read(Method::GET, pattern));
    }

    fn read_method(&mut self, method: Method, pattern: &str) {
        self.push(PublicRoute::new(method, pattern, PublicAccess::AnonymousRead));
    }

    /// Declares a read route for a verb that is not a `Method` constant
    /// (WebDAV's PROPFIND).
    fn read_token(&mut self, token: &str, pattern: &str) {
        match Method::from_bytes(token.as_bytes()) {
            Ok(method) => {
                self.push(PublicRoute::new(method, pattern, PublicAccess::AnonymousRead));
            }
            Err(error) => {
                log::error!("invalid method {token:?} for public route {pattern:?}: {error}");
            }
        }
    }

    fn capability(&mut self, pattern: &str) {
        self.push(PublicRoute::capability(pattern));
    }

    fn capability_write(&mut self, method: Method, pattern: &str) {
        self.push(PublicRoute::capability_write(method, pattern));
    }

    fn credential(&mut self, method: Method, pattern: &str) {
        self.push(PublicRoute::credential_entry(method, pattern));
    }

    fn form(&mut self, method: Method, pattern: &str) {
        self.push(PublicRoute::public_form(method, pattern));
    }

    fn webhook(&mut self, method: Method, pattern: &str) {
        self.push(PublicRoute::webhook(method, pattern));
    }

    fn asset(&mut self, pattern: &str) {
        self.push(PublicRoute::asset(pattern));
    }

    /// Declares a route that always requires a session.
    fn deny(&mut self, method: Method, pattern: &str) {
        self.push(PublicRoute::deny(method, pattern));
    }

    fn push(&mut self, route: Result<PublicRoute, AuthConfigError>) {
        match route {
            Ok(route) => self.routes.push(route),
            // Fail closed: a malformed declaration must never become a
            // namespace grant. The route stays authenticated and the operator
            // sees the mistake at boot.
            Err(error) => log::error!("public route declaration refused: {error}"),
        }
    }

    fn finish(self) -> Vec<PublicRoute> {
        self.routes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth_api::config::AuthConfig;

    /// The same policy the middleware receives: allow list + deny list.
    fn is_public(method: Method, path: &str) -> bool {
        AuthConfig::default()
            .with_public_routes(platform_public_routes())
            .with_private_routes(platform_private_routes())
            .is_public_route(&method, path)
    }

    #[test]
    fn a_new_route_under_an_allowlisted_prefix_is_not_anonymous() {
        assert!(!is_public(Method::GET, "/api/auth/directory-config"));
        assert!(!is_public(Method::GET, "/api/auth/me/extra"));
        assert!(!is_public(Method::GET, "/api/products/items/x/stock"));
        assert!(!is_public(Method::GET, "/api/products/items"));
        assert!(!is_public(
            Method::GET,
            "/api/products/items/00000000-0000-0000-0000-000000000000"
        ));
        assert!(!is_public(Method::GET, "/api/sheet/list"));
        assert!(!is_public(Method::GET, "/api/ui/sheet/fragments/sheet-list"));
        assert!(!is_public(Method::GET, "/api/cloud/auth/anything"));
        assert!(!is_public(Method::GET, "/api/bots/foo/config"));
        assert!(!is_public(
            Method::GET,
            "/suite/sheet/fragments/sheet-list"
        ));
        assert!(!is_public(Method::GET, "/suite/dashboards"));
    }

    #[test]
    fn a_write_method_is_never_anonymous_by_prefix() {
        assert!(!is_public(Method::POST, "/api/products/items"));
        assert!(!is_public(Method::PUT, "/api/products/items/:id"));
        assert!(!is_public(Method::DELETE, "/api/products/items/:id"));
        assert!(!is_public(Method::POST, "/api/products/items/x/stock"));
        assert!(!is_public(Method::PUT, "/api/products/items/x/stock"));
        // #2128 — every products write stays authenticated.
        assert!(!is_public(Method::POST, "/api/products/services"));
        assert!(!is_public(Method::PUT, "/api/products/services/x"));
        assert!(!is_public(Method::DELETE, "/api/products/services/x"));
        assert!(!is_public(Method::POST, "/api/products/categories"));
        assert!(!is_public(Method::POST, "/api/products/price-lists"));
        assert!(!is_public(Method::POST, "/api/products/inventory/adjust"));
        assert!(!is_public(Method::POST, "/api/products/inventory/build"));
        assert!(!is_public(Method::POST, "/api/products/services/x/tax"));
        assert!(!is_public(Method::POST, "/api/sheet/save"));
        assert!(!is_public(Method::POST, "/api/cloud/store/purchase"));
        assert!(!is_public(Method::POST, "/api/auth/directory-config"));
        assert!(!is_public(Method::POST, "/health"));
    }

    #[test]
    fn the_real_public_endpoints_still_match() {
        assert!(is_public(Method::GET, "/health"));
        assert!(is_public(Method::GET, "/api/health"));
        assert!(is_public(Method::GET, "/api/product"));
        assert!(is_public(Method::POST, "/api/auth/login"));
        assert!(is_public(Method::POST, "/api/auth/refresh"));
        assert!(is_public(Method::POST, "/api/auth/bootstrap"));
        // #4638 — the login device pairing claim consumes a short-lived code.
        assert!(is_public(Method::POST, "/api/auth/pair/claim"));
        assert!(is_public(Method::POST, "/api/auth/pair/deny"));
        assert!(is_public(Method::POST, "/api/ai-accounts/free/pair/refresh"));
        assert!(!is_public(Method::POST, "/api/auth/pair/start"));
        assert!(!is_public(Method::POST, "/api/auth/pair/approve"));
        assert!(!is_public(Method::GET, "/api/auth/devices"));
        assert!(!is_public(Method::POST, "/api/auth/devices/00000000-0000-0000-0000-000000000001/revoke"));
        assert!(!is_public(Method::POST, "/api/auth/pair/cancel"));
        assert!(!is_public(Method::GET, "/api/auth/pair/devices"));
        assert!(!is_public(Method::GET, "/api/auth/pair/status"));
        assert!(is_public(Method::POST, "/api/cloud/auth/login"));
        assert!(is_public(Method::POST, "/api/cloud/auth/signup"));
        assert!(is_public(Method::GET, "/api/cloud/auth/providers"));
        assert!(!is_public(Method::POST, "/api/cloud/auth/providers"));
        assert!(!is_public(Method::GET, "/api/cloud/auth/providers/google"));
        // #4593 — OIDC start/callback are public GET navigations; writes and
        // extra path segments stay private.
        assert!(is_public(Method::GET, "/api/cloud/auth/oauth/google/start"));
        assert!(is_public(Method::GET, "/api/cloud/auth/oauth/microsoft/callback"));
        assert!(!is_public(Method::POST, "/api/cloud/auth/oauth/google/start"));
        assert!(!is_public(Method::GET, "/api/cloud/auth/oauth/google/start/extra"));
        assert!(!is_public(Method::GET, "/api/cloud/auth/oauth/google/other"));
        assert!(is_public(Method::POST, "/api/whatsapp/webhook"));
        assert!(is_public(Method::GET, "/api/whatsapp/webhook"));
        assert!(is_public(Method::POST, "/api/msteams/messages"));
        assert!(is_public(Method::POST, "/webhook/telegram/acme"));
        // #3094 — the gateway's inbound webhook is the platform's call and
        // proves itself with the bot's outgoing-webhook token; the matrix and
        // the delivery preview stay authenticated.
        assert!(is_public(Method::POST, "/api/channels/mattermost/webhook"));
        assert!(!is_public(Method::GET, "/api/channels/mattermost/webhook"));
        assert!(!is_public(Method::GET, "/api/channels/matrix"));
        assert!(!is_public(Method::POST, "/api/channels/slack/inbound"));
        assert!(is_public(Method::GET, "/api/catalog/products"));
        assert!(is_public(Method::GET, "/suite/desktop.html"));
        assert!(is_public(Method::GET, "/suite/sheet/sheet.js"));
        assert!(is_public(Method::GET, "/themes/dark.css"));
        assert!(is_public(Method::HEAD, "/health"));
        assert!(is_public(Method::HEAD, "/suite/desktop.html"));
    }

    #[test]
    fn event_sockets_are_capabilities_and_replay_is_not_anonymous() {
        // #2503 — the socket handlers verify their own tokens, so the routes
        // are capabilities; the replay API has no such gate. Other chat sockets
        // stay public while the monitoring stream stays authenticated.
        let declarations = platform_public_routes();
        for path in ["/ws/events", "/ws/events/stream"] {
            assert!(is_public(Method::GET, path), "{path}");
            assert!(
                declarations.iter().any(|r| {
                    r.access == PublicAccess::Capability && r.matches(&Method::GET, path)
                }),
                "{path}"
            );
        }
        assert!(!is_public(Method::POST, "/api/events/replay"));
        assert!(is_public(Method::GET, "/ws/acme"));
        assert!(is_public(Method::GET, "/ws/task-progress/42"));
        assert!(!is_public(Method::GET, "/ws/logs"));
    }

    #[test]
    fn email_tracking_routes_are_anonymous_only_in_their_declared_shapes() {
        // #2139 — a mail client cannot send a bearer token; only declared shapes.
        assert!(is_public(Method::GET, "/api/marketing/track/open/abc"));
        let click = "/api/marketing/track/click/6f1f6f9a-0d1a-4c02-9a53-2f7f4b0c1d11";
        assert!(is_public(Method::GET, click));
        // The legacy shape still reaches the handler for an explicit 400.
        assert!(is_public(
            Method::GET,
            "/api/marketing/track/click/6f1f6f9a-0d1a-4c02-9a53-2f7f4b0c1d11/https://evil.example"
        ));
        assert!(!is_public(Method::GET, "/api/marketing/track/open"));
        assert!(!is_public(Method::GET, "/api/marketing/track/click"));
        assert!(!is_public(Method::GET, "/api/marketing/track/open/abc/extra"));
        assert!(!is_public(Method::GET, "/api/marketing/campaigns"));
        assert!(!is_public(Method::POST, click));
    }

    #[test]
    fn a_parameterized_route_matches_exactly_one_segment() {
        assert!(is_public(Method::GET, "/api/bots/acme/access"));
        assert!(!is_public(Method::GET, "/api/bots/acme/access/extra"));
        assert!(!is_public(Method::GET, "/api/bots/access"));
        assert!(is_public(Method::GET, "/api/files/public/abc"));
        assert!(!is_public(Method::GET, "/api/files/public/abc/extra"));
    }

    #[test]
    fn setup_status_requires_authentication() {
        // #2767 — must never be reachable anonymously (fingerprints fresh installs).
        assert!(!is_public(Method::GET, "/api/setup/status"));
        assert!(!is_public(Method::HEAD, "/api/setup/status"));
    }

    #[test]
    fn the_integrations_catalog_requires_authentication() {
        // #2351 — the catalog exposes auth profiles and credential schemas.
        assert!(!is_public(Method::GET, "/api/apps/integrations/catalog"));
        assert!(!is_public(Method::GET, "/api/apps/integrations/catalog/github"));
        assert!(!is_public(Method::POST, "/api/apps/integrations/catalog"));
    }

    #[test]
    fn a_docs_share_link_is_a_read_only_capability() {
        assert!(is_public(Method::GET, "/api/docs/shared/abcd"));
        assert!(!is_public(Method::GET, "/api/docs/shared/abcd/extra"));
        assert!(!is_public(Method::POST, "/api/docs/shared/abcd"));
        assert!(!is_public(Method::PUT, "/api/docs/shared/abcd"));
        assert!(!is_public(Method::DELETE, "/api/docs/shared/abcd"));
        assert!(!is_public(Method::POST, "/api/docs/save"));
        assert!(!is_public(Method::POST, "/api/docs/autosave"));
        assert!(!is_public(Method::GET, "/api/docs/list"));
        assert!(is_public(Method::GET, "/api/slides/shared/abcd"));
        assert!(!is_public(Method::POST, "/api/slides/shared/abcd"));
        assert!(is_public(Method::POST, "/api/slides/shared/abcd/events"));
        assert!(is_public(Method::POST, "/api/slides/shared/abcd/slide-enter"));
        assert!(!is_public(Method::GET, "/api/slides/shared/abcd/events"));
        assert!(!is_public(Method::POST, "/api/slides/shared/abcd/events/extra"));
    }

    #[test]
    fn scale_host_channel_authenticates_itself_and_admin_routes_stay_private() {
        for path in [
            "/api/scale/hosts/register",
            "/api/scale/hosts/heartbeat",
            "/api/scale/hosts/commands/claim",
            "/api/scale/hosts/commands/j1/complete",
            "/api/scale/hosts/commands/j1/fail",
        ] {
            assert!(is_public(Method::POST, path), "{path}");
        }
        assert!(is_public(Method::GET, "/api/scale/edge/ready"));
        assert!(!is_public(Method::GET, "/api/scale/edge/caddyfile"));
        assert!(!is_public(Method::GET, "/api/scale/placements"));
        assert!(!is_public(Method::POST, "/api/scale/placements"));
    }

    #[test]
    fn storefront_public_routes_are_exact_and_writes_stay_limited() {
        for path in [
            "/api/cloud/storefront/providers",
            "/api/cloud/storefront/offers",
            "/api/cloud/storefront/resolve",
            "/api/cloud/storefront/context",
            "/api/cloud/storefront/handoff",
        ] {
            assert!(is_public(Method::GET, path), "GET {path} must be public");
            assert!(!is_public(Method::GET, &format!("{path}/extra")));
        }
        // #4227 — only the browser-bound signup context selection is a public
        // write; every other storefront write stays authenticated.
        for path in [
            "/api/cloud/storefront/providers",
            "/api/cloud/storefront/offers",
            "/api/cloud/storefront/resolve",
            "/api/cloud/storefront/handoff",
        ] {
            assert!(!is_public(Method::POST, path), "POST {path} must stay private");
        }
        assert!(is_public(Method::POST, "/api/cloud/storefront/context"));
        assert!(is_public(Method::POST, "/api/cloud/storefront/context/clear"));
        assert!(!is_public(Method::POST, "/api/cloud/storefront/context/other"));
        assert!(!is_public(Method::PUT, "/api/cloud/storefront/context"));
    }

    #[test]
    fn every_declaration_is_valid() {
        // A short list means a declaration was silently refused.
        let routes = platform_public_routes();
        assert!(routes.len() > 40, "declarations were refused");
        for route in &routes {
            assert!(route.pattern.starts_with('/'));
            assert!(route.access.allows_method(&route.method));
        }
    }
}
