//! Search, security, session and settings routes of the API catalogue.

use crate::core::bot::api_catalog::ApiEndpoint;

#[rustfmt::skip]
pub(crate) const ROUTES: &[ApiEndpoint] = &[
    ApiEndpoint {
        method: "GET",
        path: "/api/search/entities",
        summary: "registered in crates/botsearch/src/routes.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/search/entity",
        summary: "registered in crates/botsearch/src/routes.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/search/reindex",
        summary: "registered in crates/botsearch/src/routes.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/search/reindex/:source",
        summary: "registered in crates/botsearch/src/routes.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/search/settings",
        summary: "registered in crates/botsearch/src/routes.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/search/stats",
        summary: "registered in crates/botsearch/src/routes.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/biometric/verify",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/fix",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/fix/status",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/kyc/profiles",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/kyc/profiles/:id",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/kyc/profiles/:id/checks",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/:tool/auto",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/:tool/install",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/protection/:tool/report",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/:tool/run",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/:tool/start",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/:tool/stop",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/protection/clamav/quarantine",
        summary: "registered in crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs; admin-only: list the canonical hostile-file quarantine (upload gate + ClamAV records), scoped to the caller's tenant",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/clamav/quarantine/{id}",
        summary: "registered in crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs; admin-only: re-scan then restore a quarantined file, refusing infected payloads, scoped to the caller's tenant",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/protection/lmd/quarantine",
        summary: "registered in crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs; admin-only: list LMD's own quarantine store (#2600)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/lmd/quarantine/{id}",
        summary: "registered in crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs; admin-only: restore a file from LMD's quarantine store (#2600)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/protection/status",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/{tool}/disable",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/{tool}/enable",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/security/protection/{tool}/status",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/{tool}/uninstall",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/protection/{tool}/update",
        summary: "registered in crates/botsecurity-protection/src/protection/api.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/signatures/:id/validate",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/signatures/requests",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/security/signatures/requests/:id/complete",
        summary: "registered in crates/botsecurity/src/routes_security.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/services/summary",
        summary: "registered in src/main_module/routes/misc_handlers.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/sessions/current/message",
        summary: "registered in src/main_module/routes/chat_handlers.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/accounts/smtp",
        summary: "registered in crates/botsettings/src/lib.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample",
        summary: "registered in src/main_module/routes/sample_settings.rs",
    },
    ApiEndpoint {
        method: "PUT",
        path: "/api/settings/sample",
        summary: "registered in src/main_module/routes/sample_settings.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample/preview",
        summary: "registered in src/main_module/routes/sample_settings.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/sample/sign-in",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 isolated colleague sign-in)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample/runs/:run/status",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 run status)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/sample/runs/:run/participants/:id/credentials",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 one-time credential rotation)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/sample/runs/:run/participants/:id/revoke",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 colleague revocation)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/sample/runs/:run/reset",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 confirmed reset)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample/runs/:run/records",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 typed records)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/sample/runs/:run/records/:key/transition",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 workflow transitions)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample/runs/:run/drive",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 working drive objects)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample/runs/:run/drive/content",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 working drive download)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/sample/runs/:run/drive/update",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 editable working copies)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/sample/runs/:run/events",
        summary: "registered in src/main_module/routes/sample_settings.rs (#4244 live sample refresh)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/search",
        summary: "registered in crates/botsettings/src/lib.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/api-keys",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "DELETE",
        path: "/api/settings/security/api-keys/:key_id",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/audit",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/cors",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/mfa",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/overview",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/password-policy",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/rate-limit",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/security/scan",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/sessions",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "DELETE",
        path: "/api/settings/security/sessions/:session_id",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/settings/security/tls",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "DELETE",
        path: "/api/settings/security/users/{user_id}/sessions",
        summary: "registered in crates/botsettings/src/security_admin.rs",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/settings/smtp/test",
        summary: "registered in crates/botsettings/src/lib.rs",
    },
];
