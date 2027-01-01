use super::*;
pub(crate) fn anonymous_routes() -> Vec<RoutePermission> {
    vec![
        RoutePermission::new("/health", "GET", "").with_anonymous(true),
        RoutePermission::new("/healthz", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/health", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/version", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/product", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/weather", "GET", "").with_anonymous(true),
        // `/api/bot/config` is NOT anonymous: the handler authorizes the
        // caller against the requested bot's tenant (#3639). The matching
        // authenticated entry lives in routes_user/app_routes.rs.
        RoutePermission::new("/api/i18n/**", "GET", "").with_anonymous(true),
        // App catalog drives every launcher — must be reachable by any user
        RoutePermission::new("/api/apps/catalog", "GET", "").with_anonymous(true),
        // Sandbox resources are protected by their own short-lived signed
        // token, not the suite session (#1674). Only the resource route is
        // public (#2760): config/status/revoke are management surfaces registered
        // in the authenticated catalogue (routes_user/app_routes.rs).
        RoutePermission::new("/sandbox/ui/**", "GET", "").with_anonymous(true),
        // WhatsApp webhook - anonymous for Meta verification and message delivery
        RoutePermission::new("/webhook/whatsapp/{bot_id}", "GET", "").with_anonymous(true),
        RoutePermission::new("/webhook/whatsapp/{bot_id}", "POST", "").with_anonymous(true),
        // Inbound channel webhooks - anonymous because the provider posts from
        // its own infrastructure and holds no token. The alternative is worse:
        // an unmatched path under `/api/...` is denied outright, so the
        // Instagram and Teams deliveries would never reach their handler. Each
        // handler verifies the call itself (#1327).
        RoutePermission::new("/webhook/telegram", "POST", "").with_anonymous(true),
        // Per-bot Telegram webhook: the bot name in the path selects the bot;
        // the handler proves the call with the secret-token header (#1327).
        RoutePermission::new("/webhook/telegram/{bot_name}", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/instagram/webhook", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/instagram/webhook", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/msteams/messages", "POST", "").with_anonymous(true),
        // CalDAV. Native clients (Thunderbird, Apple Calendar, DAVx5) probe
        // `/.well-known/caldav` and then speak the DAV verbs against `/caldav`,
        // authenticating with HTTP Basic — the only scheme they implement. The
        // DAV router authorizes each calendar itself, so these entries only need
        // to admit an authenticated caller: without them RBAC answers "No
        // matching route permission found" (403) even for a valid credential and
        // no client can ever sync (#1335, #1336).
        RoutePermission::new("/.well-known/caldav", "GET", ""),
        RoutePermission::new("/.well-known/caldav", "PROPFIND", ""),
        RoutePermission::new("/caldav/**", "OPTIONS", ""),
        RoutePermission::new("/caldav/**", "GET", ""),
        RoutePermission::new("/caldav/**", "HEAD", ""),
        RoutePermission::new("/caldav/**", "PUT", ""),
        RoutePermission::new("/caldav/**", "DELETE", ""),
        RoutePermission::new("/caldav/**", "PROPFIND", ""),
        RoutePermission::new("/caldav/**", "PROPPATCH", ""),
        RoutePermission::new("/caldav/**", "REPORT", ""),
        // Integration OAuth: the provider redirects the user's browser here
        // with no Authorization header. The request is authenticated by the
        // HMAC-signed `state` issued by the start handler, which also carries
        // the bot id — hence one stable callback path for the whole platform.
        RoutePermission::new("/api/integrations/oauth/**", "GET", "").with_anonymous(true),
        // Auth routes - login must be anonymous
        RoutePermission::new("/api/auth", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/auth/login", "POST", "").with_anonymous(true),
        // #4638 — login device pairing claim consumes a short-lived code from
        // an already signed-in page; start/status stay authenticated.
        RoutePermission::new("/api/auth/pair/claim", "POST", "").with_anonymous(true),
        // #4638 — confirmation-screen denial marks a pending request denied; it
        // never issues a session and stays same-origin fenced.
        RoutePermission::new("/api/auth/pair/deny", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/auth/login", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/auth/signup", "POST", "").with_anonymous(true),
        // #4591 — login provider discovery is anonymous read-only and returns
        // only enabled, usable providers. Admin writes below keep the handler
        // platform-admin gate.
        RoutePermission::new("/api/cloud/auth/providers", "GET", "").with_anonymous(true),
        // #4593 — Cloud OIDC login start/callback are browser navigations with
        // no session yet; the handlers verify signed state/nonce/PKCE/claims.
        RoutePermission::new("/api/cloud/auth/oauth/:provider/start", "GET", "")
            .with_anonymous(true),
        RoutePermission::new("/api/cloud/auth/oauth/:provider/callback", "GET", "")
            .with_anonymous(true),
        // #4227 — public storefront reads and browser-bound signup selection.
        // Reads expose only active opted-in sellers and published offers; the
        // selection writes create no account/customer/auth state.
        RoutePermission::new("/api/cloud/storefront/providers", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/storefront/offers", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/storefront/resolve", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/storefront/context", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/storefront/context", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/storefront/context/clear", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/storefront/handoff", "GET", "").with_anonymous(true),
        // Cloud dashboard: list the caller's workspace bots (scoped by the
        // JWT claims inside the handler; any authenticated tenant user).
        RoutePermission::new("/api/cloud/bots", "GET", ""),
        // #4241 — public offer/template fragments and the browser-bound signup
        // status fragment are reachable before a suite session exists. The
        // status handler verifies the HttpOnly signup-resume cookie itself.
        RoutePermission::new("/cloud/partials/offers", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/offers/**", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/templates", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/templates/**", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/public/**", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/plans/standard/compare", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/signup/status", "GET", "").with_anonymous(true),
        RoutePermission::new("/cloud/partials/signup/status/**", "GET", "").with_anonymous(true),
        // #4232 — Create bot in the current workspace; the handler resolves
        // seller/customer/branch/capability from the verified JWT and checks
        // ownership on every request.
        RoutePermission::new("/api/cloud/bots", "POST", ""),
        RoutePermission::new("/api/cloud/bots/create-context", "GET", ""),
        RoutePermission::new("/api/cloud/bots/creations", "GET", ""),
        RoutePermission::new("/api/cloud/bots/creations/**", "GET", ""),
        RoutePermission::new("/cloud/partials/bots/new", "GET", ""),
        RoutePermission::new("/cloud/partials/bots/create", "POST", ""),
        RoutePermission::new("/cloud/partials/bots/status/**", "GET", ""),
        // #4241 — dashboard shell fragment (no personalized data); authenticated
        // callers may load it before the bot list request completes.
        RoutePermission::new("/cloud/partials/home/bots", "GET", ""),
        RoutePermission::new("/cloud/partials/admin/ownership-summary", "GET", ""),
        RoutePermission::new("/cloud/partials/admin/eligible-organizations", "GET", ""),
        RoutePermission::new("/cloud/partials/admin/saas-providers", "GET", ""),
        // `GET /api/cloud/admin/saas-providers/**` — platform superadmin gate
        // is enforced inside every handler (#4224); RBAC admits the route so
        // the handler can answer instead of default-denying with 403.
        RoutePermission::new("/api/cloud/admin/saas-providers", "GET", ""),
        RoutePermission::new("/api/cloud/admin/saas-providers", "POST", ""),
        RoutePermission::new("/api/cloud/admin/saas-providers/**", "GET", ""),
        RoutePermission::new("/api/cloud/admin/saas-providers/**", "POST", ""),
        RoutePermission::new("/api/cloud/admin/saas-providers/**", "PUT", ""),
        RoutePermission::new("/api/cloud/admin/saas-providers/**", "DELETE", ""),
        // #4591 — identity-provider settings use the canonical platform-admin
        // helper inside every handler; RBAC admits authenticated callers so
        // the handler can answer 403/401 consistently.
        RoutePermission::new("/api/cloud/admin/auth-providers", "GET", ""),
        RoutePermission::new("/api/cloud/admin/auth-providers/**", "GET", ""),
        RoutePermission::new("/api/cloud/admin/auth-providers/**", "POST", ""),
        RoutePermission::new("/api/cloud/admin/auth-providers/**", "PUT", ""),
        RoutePermission::new("/api/cloud/organizations", "GET", ""),
        RoutePermission::new("/api/cloud/organizations/**", "GET", ""),
        RoutePermission::new("/api/cloud/profile", "GET", ""),
        RoutePermission::new("/api/cloud/profile", "POST", ""),
        RoutePermission::new("/api/cloud/profile", "PUT", ""),
        RoutePermission::new("/api/cloud/admin/server-capacity", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/cloud/services", "GET", ""),
        RoutePermission::new("/api/cloud/services/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/cloud/subscriptions", "GET", ""),
        RoutePermission::new("/api/cloud/invoices", "GET", ""),
        RoutePermission::new("/api/cloud/plans", "GET", ""),
        // The public auth gate admits anonymous GET /api/cloud/offers before
        // RBAC (auth_api::public_routes); keep the authenticated catalogue entry
        // so direct RBAC checks still deny anonymous callers and admit signed-in
        // tenant users, matching /api/cloud/plans.
        RoutePermission::new("/api/cloud/offers", "GET", ""),
        // #4647 — durable platform LLM usage/allowance for the caller's org.
        RoutePermission::new("/api/cloud/llm/usage", "GET", ""),
        // #4233 — server-priced quote checkout. Creating/reading a quote only
        // returns the caller's own snapshot (the handler checks tenant scope
        // and quote ownership); confirming creates the order/invoice/session
        // and stays admin-gated like the other cloud billing writes.
        RoutePermission::new("/api/cloud/quotes", "POST", ""),
        RoutePermission::new("/api/cloud/quotes/**", "GET", ""),
        RoutePermission::new("/api/cloud/quotes/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/cloud/checkout", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/cloud/checkout/success", "GET", ""),
        // #4226/#4227 — seller-scoped provider offers. The handlers resolve
        // the commercial grant/ownership from the verified caller before any
        // read or write, so RBAC only admits authenticated callers here.
        RoutePermission::new("/api/cloud/provider/offers", "GET", ""),
        RoutePermission::new("/api/cloud/provider/offers", "POST", ""),
        RoutePermission::new("/api/cloud/provider/offers/**", "PUT", ""),
        RoutePermission::new("/api/cloud/provider/offers/**", "POST", ""),
        // #4239 — delegated provider workspace/customer operations. Every
        // handler resolves the caller's provider grant and required scope, so
        // RBAC admits authenticated callers instead of returning 403 before
        // the handler can answer with a typed provider error.
        RoutePermission::new("/api/cloud/provider/workspaces", "GET", ""),
        RoutePermission::new("/api/cloud/provider/workspaces/**", "GET", ""),
        RoutePermission::new("/api/cloud/provider/workspaces/**", "POST", ""),
        // #4240 — public AI offer browse, caller-scoped subscription discovery
        // and the exact-tenant usage read contract. Handlers still enforce the
        // caller scope; RBAC only admits authenticated (or public) callers.
        RoutePermission::new("/api/cloud/ai/offers", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/cloud/ai/subscriptions/mine", "GET", ""),
        RoutePermission::new("/api/cloud/ai/subscriptions/:id/usage", "GET", ""),
        RoutePermission::new("/api/cloud/ai/provider/usage", "GET", ""),
        RoutePermission::new("/api/cloud/payment-cards", "GET", ""),
        RoutePermission::new("/api/cloud/payment-cards", "POST", ""),
        RoutePermission::new("/api/cloud/payment-cards/setup", "POST", ""),
        RoutePermission::new("/api/cloud/payment-cards/**", "DELETE", ""),
        RoutePermission::new("/api/cloud/tenant/settings/**", "GET", ""),
        RoutePermission::new("/api/cloud/tenant/settings/**", "POST", ""),
        RoutePermission::new("/api/cloud/tenant/settings/**", "PUT", ""),
        // #2723 — the advisory API is public, read-only and contains no
        // personal data. Operators and air-gapped CLIs must be able to query
        // it without a suite session.
        RoutePermission::new("/api/advisories", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/advisories/{id}", "GET", "").with_anonymous(true),
        // Client error reporting (#2962). #2133 made this endpoint
        // authenticated-only on the client: a signed-in page sends its suite
        // token, a logged-out one keeps errors local and gets a 401. Both
        // verbs therefore need an explicit authenticated entry — without one
        // RBAC's default-deny answers 401 (anonymous) or 403 (signed-in) on
        // the notepad sweep's GET probe. Anonymous stays denied.
        RoutePermission::new("/api/client-errors", "GET", ""),
        RoutePermission::new("/api/client-errors", "POST", ""),
        RoutePermission::new("/api/auth/bootstrap", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/sign-in", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/runs/:run/status", "GET", "").with_anonymous(true), RoutePermission::new("/api/settings/sample/runs/:run/records", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/runs/:run/records/:key/transition", "POST", "").with_anonymous(true), RoutePermission::new("/api/settings/sample/runs/:run/participants/:id/credentials", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/runs/:run/participants/:id/revoke", "POST", "").with_anonymous(true), RoutePermission::new("/api/settings/sample/runs/:run/reset", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/runs/:run/drive", "GET", "").with_anonymous(true), RoutePermission::new("/api/settings/sample/runs/:run/drive/content", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/runs/:run/drive/update", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/settings/sample/runs/:run/events", "GET", "").with_anonymous(true),
        // Browser extension pairing: the handler verifies and consumes the code.
        RoutePermission::new("/api/ai-accounts/free/pair", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/ai-accounts/free/pair/refresh", "POST", "")
            .with_anonymous(true),
        RoutePermission::new("/api/auth/refresh", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/auth/logout", "POST", ""),
        RoutePermission::new("/api/auth/me", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/auth/**", "GET", ""),
        RoutePermission::new("/api/auth/**", "POST", ""),
        // WebSocket - anonymous for chat support
        RoutePermission::new("/ws", "GET", "").with_anonymous(true),
        RoutePermission::new("/ws/**", "GET", "").with_anonymous(true),
        // Bot access check - anonymous so is_public bots can be accessed without login
        RoutePermission::new("/api/bots/{bot_name}/access", "GET", "").with_anonymous(true),
        // Chat - ANONYMOUS for customer support
        RoutePermission::new("/api/chat/**", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/chat/**", "POST", "").with_anonymous(true),
        // Sessions - anonymous can create sessions for chat
        RoutePermission::new("/api/sessions", "POST", "").with_anonymous(true),
        RoutePermission::new("/api/sessions", "GET", ""),
        RoutePermission::new("/api/sessions/**", "GET", ""),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_errors_has_authenticated_get_and_post_entries() {
        let routes = anonymous_routes();
        let entries: Vec<&RoutePermission> = routes
            .iter()
            .filter(|r| r.path_pattern == "/api/client-errors")
            .collect();
        assert_eq!(entries.len(), 2, "GET and POST must both be registered");
        for entry in &entries {
            assert!(
                !entry.allow_anonymous,
                "{} {} must deny anonymous callers",
                entry.method, entry.path_pattern
            );
            assert!(
                entry.required_permission.is_empty(),
                "any authenticated suite user may report a client error"
            );
        }
        assert!(entries.iter().any(|r| r.method == "GET"));
        assert!(entries.iter().any(|r| r.method == "POST"));

        // Unrelated public routes must not have been tightened by #2962.
        assert!(routes
            .iter()
            .any(|r| { r.path_pattern == "/api/auth" && r.method == "GET" && r.allow_anonymous }));
        assert!(routes
            .iter()
            .any(|r| { r.path_pattern == "/health" && r.method == "GET" && r.allow_anonymous }));
    }

    #[tokio::test]
    async fn client_errors_denies_anonymous_and_allows_signed_in() {
        let manager = RbacManager::with_defaults();
        manager.register_routes(anonymous_routes()).await;
        let anonymous = AuthenticatedUser::anonymous();
        let admin = AuthenticatedUser::new(Uuid::new_v4(), "admin@example.com".to_string())
            .with_role(Role::Admin);
        for method in ["GET", "POST"] {
            assert!(
                !manager
                    .check_route_access("/api/client-errors", method, &anonymous)
                    .await
                    .is_allowed(),
                "{method} must be denied without a session"
            );
            assert!(
                manager
                    .check_route_access("/api/client-errors", method, &admin)
                    .await
                    .is_allowed(),
                "{method} must be allowed for a signed-in admin"
            );
        }
    }

    #[tokio::test]
    async fn cloud_public_fragments_allow_anonymous_but_protected_stay_gated() {
        let manager = RbacManager::with_defaults();
        manager.register_routes(super::super::build_default_route_permissions()).await;
        let anonymous = AuthenticatedUser::anonymous();
        for path in [
            "/cloud/partials/public/offers",
            "/cloud/partials/public/templates",
            "/cloud/partials/offers",
            "/cloud/partials/templates",
            "/cloud/partials/signup/status",
            "/cloud/partials/plans/standard/compare",
        ] {
            assert!(
                manager
                    .check_route_access(path, "GET", &anonymous)
                    .await
                    .is_allowed(),
                "{path} must admit anonymous GET requests"
            );
        }
        for path in [
            "/cloud/partials/home/bots",
            "/cloud/partials/bots/new",
            "/cloud/partials/admin/ownership-summary",
            "/cloud/partials/admin/eligible-organizations",
            "/cloud/partials/admin/saas-providers",
        ] {
            assert!(
                !manager
                    .check_route_access(path, "GET", &anonymous)
                    .await
                    .is_allowed(),
                "{path} must stay protected"
            );
        }
        assert!(
            !manager
                .check_route_access("/cloud/partials/public/offers", "POST", &anonymous)
                .await
                .is_allowed(),
            "public fragments must stay read-only"
        );
    }

    #[tokio::test]
    async fn cloud_login_discovery_is_anonymous_and_admin_provider_api_stays_gated() {
        let manager = RbacManager::with_defaults();
        manager
            .register_routes(super::super::build_default_route_permissions())
            .await;
        let anonymous = AuthenticatedUser::anonymous();
        let user = AuthenticatedUser::new(Uuid::new_v4(), "tenant@example.com".to_string())
            .with_role(Role::User);

        assert!(
            manager
                .check_route_access("/api/cloud/auth/providers", "GET", &anonymous)
                .await
                .is_allowed(),
            "GET /api/cloud/auth/providers must be public discovery"
        );
        assert!(
            !manager
                .check_route_access("/api/cloud/auth/providers", "POST", &anonymous)
                .await
                .is_allowed(),
            "discovery must stay read-only"
        );
        for path in [
            "/api/cloud/auth/oauth/google/start",
            "/api/cloud/auth/oauth/google/callback",
            "/api/cloud/auth/oauth/microsoft/start",
            "/api/cloud/auth/oauth/microsoft/callback",
        ] {
            assert!(
                manager
                    .check_route_access(path, "GET", &anonymous)
                    .await
                    .is_allowed(),
                "GET {path} must be public OIDC navigation"
            );
            assert!(
                !manager
                    .check_route_access(path, "POST", &anonymous)
                    .await
                    .is_allowed(),
                "POST {path} must stay authenticated"
            );
        }

        let routes = anonymous_routes();
        for (method, path) in [
            ("GET", "/api/cloud/admin/auth-providers"),
            ("GET", "/api/cloud/admin/auth-providers/google"),
            ("PUT", "/api/cloud/admin/auth-providers/google"),
            ("POST", "/api/cloud/admin/auth-providers/google/enable"),
            ("POST", "/api/cloud/admin/auth-providers/google/disable"),
            ("POST", "/api/cloud/admin/auth-providers/google/secret"),
            ("POST", "/api/cloud/admin/auth-providers/google/test"),
        ] {
            assert!(
                routes
                    .iter()
                    .any(|r| r.method == method && r.matches_path(path) && !r.allow_anonymous),
                "{method} {path} needs an authenticated RBAC entry"
            );
            assert!(
                !manager
                    .check_route_access(path, method, &anonymous)
                    .await
                    .is_allowed(),
                "{method} {path} must deny anonymous callers"
            );
            // Tenant users are denied inside the handler by the canonical
            // platform-admin helper; RBAC must not shadow it with an
            // unrelated role check.
            assert!(
                manager
                    .check_route_access(path, method, &user)
                    .await
                    .is_allowed(),
                "{method} {path} must reach the platform-admin gate"
            );
        }
    }

    #[tokio::test]
    async fn storefront_public_catalogue_is_anonymous_and_unlisted_writes_stay_denied() {
        let manager = RbacManager::with_defaults();
        manager
            .register_routes(super::super::build_default_route_permissions())
            .await;
        let anonymous = AuthenticatedUser::anonymous();
        for (method, path) in [
            ("GET", "/api/cloud/storefront/providers"),
            ("GET", "/api/cloud/storefront/offers"),
            ("GET", "/api/cloud/storefront/resolve"),
            ("GET", "/api/cloud/storefront/context"),
            ("GET", "/api/cloud/storefront/handoff"),
            ("POST", "/api/cloud/storefront/context"),
            ("POST", "/api/cloud/storefront/context/clear"),
        ] {
            assert!(
                manager
                    .check_route_access(path, method, &anonymous)
                    .await
                    .is_allowed(),
                "{method} {path} must admit anonymous signup storefront access"
            );
        }
        for (method, path) in [
            ("POST", "/api/cloud/storefront/providers"),
            ("POST", "/api/cloud/storefront/offers"),
            ("PUT", "/api/cloud/storefront/context"),
            ("DELETE", "/api/cloud/storefront/context"),
        ] {
            assert!(
                !manager
                    .check_route_access(path, method, &anonymous)
                    .await
                    .is_allowed(),
                "{method} {path} must stay denied"
            );
        }
    }

    /// #3639 — tenant bot configuration must never be reachable anonymously.
    /// The handler enforces the tenant scope, but this test keeps the route
    /// itself from silently drifting back into the public table.
    #[tokio::test]
    async fn bot_config_is_authenticated_only() {
        let routes = anonymous_routes();
        assert!(
            !routes
                .iter()
                .any(|r| r.path_pattern == "/api/bot/config" && r.method == "GET"),
            "/api/bot/config must not be declared in the anonymous table"
        );

        let all = super::super::build_default_route_permissions();
        assert!(
            all.iter().any(|r| {
                r.path_pattern == "/api/bot/config" && r.method == "GET" && !r.allow_anonymous
            }),
            "an authenticated route entry must let the handler run its tenant check"
        );

        let manager = RbacManager::with_defaults();
        manager.register_routes(all).await;
        assert!(
            !manager
                .check_route_access("/api/bot/config", "GET", &AuthenticatedUser::anonymous())
                .await
                .is_allowed(),
            "anonymous callers must be rejected before the handler"
        );
    }
}
