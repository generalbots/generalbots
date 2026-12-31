use super::*;

pub(crate) fn admin_routes() -> Vec<RoutePermission> {
    vec![
        // #2468/#2481 — the OS appliance diagnostics and settings APIs are
        // admin-only. Without these entries default-deny rejected every call
        // before the handler ran, so the shipped diagnostics bundle was
        // unreachable from the Settings UI.
        RoutePermission::new("/api/os/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/os/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/os/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/os/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/{id}", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/{id}", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/{id}", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/users/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Groups management
        RoutePermission::new("/api/groups/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/groups/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/groups/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/groups/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Bot management (create/delete)
        RoutePermission::new("/api/bots", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/bots/{id}", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/bots/{id}", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/bots/{id}/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/bots/{id}/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Analytics (admin view)
        RoutePermission::new("/api/analytics/**", "GET", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        RoutePermission::new("/api/ui/analytics/**", "GET", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        // Monitoring
        RoutePermission::new("/api/monitoring/live/fixture/alerts/{id}/action", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/monitoring/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/monitoring/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Run quality (admin observability view, #1679)
        RoutePermission::new("/api/runs/quality", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Audit logs
        RoutePermission::new("/api/audit/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/audit/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Security settings
        RoutePermission::new("/api/security/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/security/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/security/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/security/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Admin panel
        RoutePermission::new("/api/admin/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/admin/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/admin/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/admin/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/admin/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Attendant (customer service)
        RoutePermission::new("/api/attendant/**", "GET", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        RoutePermission::new("/api/attendant/**", "POST", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        // #4425 — the session/queue/agent write routes are PUT/DELETE. Without
        // these rules default-deny returns 403 before the handlers run, so
        // transfers, assignment, end/rate and queue cleanup were unreachable.
        RoutePermission::new("/api/attendant/**", "PUT", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        RoutePermission::new("/api/attendant/**", "DELETE", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        RoutePermission::new("/api/ui/attendant/**", "GET", "").with_roles(vec![
            "Admin".into(),
            "SuperAdmin".into(),
            "Moderator".into(),
        ]),
        // Organization settings
        RoutePermission::new("/api/organizations/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/organizations/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/organizations/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Compliance — the Compliance suite app (checks, issues, audit-log,
        // risks, training, dashboard, frameworks) is shown in the desktop to
        // every logged-in user; reads and record creation must not be gated
        // behind an Admin role or the whole app 403s for normal users.
        // Sensitive remediation stays enforced at handler level.
        RoutePermission::new("/api/compliance/**", "GET", ""),
        RoutePermission::new("/api/compliance/**", "POST", ""),
        RoutePermission::new("/api/compliance/**", "PUT", ""),
        RoutePermission::new("/api/compliance/**", "DELETE", ""),
        // Timeclock / Attendance (suite apps mounted on the API router)
        RoutePermission::new("/api/timeclock/**", "GET", ""),
        RoutePermission::new("/api/timeclock/**", "POST", ""),
        RoutePermission::new("/api/timeclock/**", "PUT", ""),
        RoutePermission::new("/api/timeclock/**", "DELETE", ""),
        RoutePermission::new("/api/attendance/**", "GET", ""),
        RoutePermission::new("/api/attendance/**", "POST", ""),
        // #3239 — Settings > Agent saves the five `attendant-*` switches through
        // `PUT /api/attendance/llm/config/:bot_id`, the same gate the read uses.
        RoutePermission::new("/api/attendance/**", "PUT", ""),
        // Sales / XRM deals. #2540: /api/sales/* are now 410 tombstones, but
        // the permissions must stay — default_deny would turn the migration
        // hint into a 403 before the tombstone handler could run.
        RoutePermission::new("/api/sales/**", "GET", ""),
        RoutePermission::new("/api/sales/**", "POST", ""),
        RoutePermission::new("/api/sales/**", "PUT", ""),
        RoutePermission::new("/api/sales/**", "DELETE", ""),
        RoutePermission::new("/api/catalog/**", "GET", ""),
        // Desktop / VDI (VNC + RDP) — handlers enforce authentication and
        // per-session ownership (can_access_session); the middleware must not
        // default-deny the whole /api/desktop prefix or the app 403s for
        // every logged-in user.
        RoutePermission::new("/api/desktop/**", "GET", ""),
        RoutePermission::new("/api/desktop/**", "POST", ""),
        RoutePermission::new("/api/desktop/**", "PUT", ""),
        RoutePermission::new("/api/desktop/**", "DELETE", ""),
        // Templates / Minutes / ITSM / Legal / ERP
        RoutePermission::new("/api/templates/**", "GET", ""),
        RoutePermission::new("/api/templates/**", "POST", ""),
        RoutePermission::new("/api/templates/**", "PUT", ""),
        RoutePermission::new("/api/templates/**", "DELETE", ""),
        RoutePermission::new("/api/minutes/**", "GET", ""),
        RoutePermission::new("/api/minutes/**", "POST", ""),
        RoutePermission::new("/api/minutes/**", "PUT", ""),
        RoutePermission::new("/api/minutes/**", "DELETE", ""),
        RoutePermission::new("/api/itsm/**", "GET", ""),
        RoutePermission::new("/api/itsm/**", "POST", ""),
        RoutePermission::new("/api/itsm/**", "PUT", ""),
        RoutePermission::new("/api/itsm/**", "DELETE", ""),
        RoutePermission::new("/api/legal/**", "GET", ""),
        RoutePermission::new("/api/legal/**", "POST", ""),
        RoutePermission::new("/api/legal/**", "PUT", ""),
        RoutePermission::new("/api/legal/**", "DELETE", ""),
        RoutePermission::new("/api/erp/**", "GET", ""),
        RoutePermission::new("/api/erp/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/erp/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/erp/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Plan / Projects / Resources / Workflow
        RoutePermission::new("/api/plan/**", "GET", ""),
        RoutePermission::new("/api/plan/**", "POST", ""),
        RoutePermission::new("/api/plan/**", "PUT", ""),
        RoutePermission::new("/api/plan/**", "DELETE", ""),
        RoutePermission::new("/api/resources/**", "GET", ""),
        RoutePermission::new("/api/resources/**", "POST", ""),
        RoutePermission::new("/api/resources/**", "PUT", ""),
        RoutePermission::new("/api/resources/**", "DELETE", ""),
        RoutePermission::new("/api/workflow/**", "GET", ""),
        RoutePermission::new("/api/workflow/**", "POST", ""),
        // Deployment / Domains / Features / Reports
        RoutePermission::new("/api/deployment/**", "GET", ""),
        RoutePermission::new("/api/deployment/**", "POST", ""),
        RoutePermission::new("/api/deployment/**", "PUT", ""),
        RoutePermission::new("/api/deployment/**", "DELETE", ""),
        RoutePermission::new("/api/domains/**", "GET", ""),
        RoutePermission::new("/api/domains/**", "POST", ""),
        RoutePermission::new("/api/domains/**", "PUT", ""),
        RoutePermission::new("/api/domains/**", "DELETE", ""),
        RoutePermission::new("/api/features/**", "GET", ""),
        RoutePermission::new("/api/features/**", "POST", ""),
        RoutePermission::new("/api/reports/**", "GET", ""),
        RoutePermission::new("/api/reports/**", "POST", ""),
        // Setup / System / Governance / Ops
        // #2747 — `POST /api/setup/configure` creates the initial bot row, so
        // it must not be writable by any authenticated non-admin. Without the
        // roles, manager.rs lets every session through (role list is empty).
        RoutePermission::new("/api/setup/**", "GET", ""),
        RoutePermission::new("/api/setup/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/system/**", "GET", ""),
        RoutePermission::new("/api/system/**", "POST", ""),
        RoutePermission::new("/api/governance/**", "GET", ""),
        // #2775 — POST /api/governance/sessions/kill reaches
        // botmonitoring::governance::handle_kill_session, an admin-shaped stub
        // with no role check of its own. Without roles here manager.rs returns
        // on the first match and any authenticated session may call it.
        RoutePermission::new("/api/governance/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // #2854 — /api/ops/** exposes operational status, metrics, traces and
        // error logs. Without roles the first matching route lets any
        // authenticated user through (manager.rs returns on first match).
        RoutePermission::new("/api/ops/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ops/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Peer-network control surface (#2141). `enable`/`disable` used to be
        // anonymous, so they were never in the registry; now that they require
        // a normal session, default-deny would answer 403 for everyone. Only an
        // administrator may flip the node (the handler re-checks the same rule).
        RoutePermission::new("/api/peer/enable", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/peer/disable", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // AI / Speech / Services / Activity
        RoutePermission::new("/api/ai/**", "GET", ""),
        RoutePermission::new("/api/ai/**", "POST", ""),
        RoutePermission::new("/api/speech/**", "GET", ""),
        RoutePermission::new("/api/speech/**", "POST", ""),
        RoutePermission::new("/api/services/**", "GET", ""),
        RoutePermission::new("/api/services/**", "POST", ""),
        RoutePermission::new("/api/activity/**", "GET", ""),
        RoutePermission::new("/api/activity/**", "POST", ""),
        // KB / OAuth connect + callback (browser redirects carry no token)
        RoutePermission::new("/api/kb/**", "GET", ""),
        RoutePermission::new("/api/kb/**", "POST", ""),
        RoutePermission::new("/api/oauth/**", "GET", ""),
        RoutePermission::new("/api/oauth/**", "POST", ""),
        // Fiscal Brazil (NF-e/CTE/NFS-e forms) + legacy PT connector endpoints
        RoutePermission::new("/api/brazil/**", "GET", ""),
        RoutePermission::new("/api/brazil/**", "POST", ""),
        RoutePermission::new("/api/pedidos/**", "GET", ""),
        RoutePermission::new("/api/categorias/**", "GET", ""),
        // Browser
        RoutePermission::new("/api/browser/**", "GET", ""),
        RoutePermission::new("/api/browser/**", "POST", ""),
        RoutePermission::new("/api/browser/**", "DELETE", ""),
        // Terminal (sandboxed PTY sessions; any authenticated user)
        RoutePermission::new("/api/terminal/**", "GET", ""),
        RoutePermission::new("/api/terminal/**", "POST", ""),
        // People / Directory
        RoutePermission::new("/api/people/**", "GET", ""),
        RoutePermission::new("/api/people/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/people/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/people/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Limit individual employee records (including salary) to HR administrators.
        RoutePermission::new("/api/hr/employees/{id}", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/hr/candidates", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/hr/candidates/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // #4442 — public applications contain candidate contact details, so
        // this read stays HR-administrator-only ahead of the broad GET rule.
        RoutePermission::new("/api/hr/recruitment/{id}/applications", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/hr/**", "GET", ""),
        RoutePermission::new("/api/hr/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/hr/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/hr/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/hr/**", "GET", ""),
        // Vision
        RoutePermission::new("/api/vision/**", "GET", ""),
        RoutePermission::new("/api/vision/**", "POST", ""),
        RoutePermission::new("/api/ui/vision/**", "GET", ""),
        // POS / Retail
        RoutePermission::new("/api/pos/**", "GET", ""),
        RoutePermission::new("/api/pos/**", "POST", ""),
        RoutePermission::new("/api/pos/**", "PUT", ""),
        RoutePermission::new("/api/pos/**", "DELETE", ""),
        RoutePermission::new("/api/retail/**", "GET", ""),
        RoutePermission::new("/api/retail/**", "POST", ""),
        RoutePermission::new("/api/retail/**", "PUT", ""),
        RoutePermission::new("/api/retail/**", "DELETE", ""),
        RoutePermission::new("/api/ui/pos/**", "GET", ""),
        RoutePermission::new("/api/ui/retail/**", "GET", ""),
        // Handoff (customer service)
        RoutePermission::new("/api/handoff/**", "GET", ""),
        RoutePermission::new("/api/handoff/**", "POST", ""),
        RoutePermission::new("/api/handoff/**", "PUT", ""),
        RoutePermission::new("/api/handoff/**", "DELETE", ""),
        RoutePermission::new("/api/ui/handoff/**", "GET", ""),
        // KYC / Biometry
        RoutePermission::new("/api/kyc/**", "GET", ""),
        RoutePermission::new("/api/kyc/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/kyc/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/kyc/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/biometry/**", "GET", ""),
        RoutePermission::new("/api/biometry/**", "POST", ""),
        RoutePermission::new("/api/biometry/**", "PUT", ""),
        RoutePermission::new("/api/biometry/**", "DELETE", ""),
        RoutePermission::new("/api/ui/kyc/**", "GET", ""),
        RoutePermission::new("/api/ui/biometry/**", "GET", ""),
        // Fraud
        RoutePermission::new("/api/fraud/**", "GET", ""),
        RoutePermission::new("/api/fraud/**", "POST", ""),
        RoutePermission::new("/api/fraud/**", "PUT", ""),
        RoutePermission::new("/api/fraud/**", "DELETE", ""),
        RoutePermission::new("/api/ui/fraud/**", "GET", ""),
        // Integrations
        RoutePermission::new("/api/integrations/**", "GET", ""),
        RoutePermission::new("/api/integrations/**", "POST", ""),
        RoutePermission::new("/api/integrations/**", "PUT", ""),
        RoutePermission::new("/api/integrations/**", "DELETE", ""),
        RoutePermission::new("/api/ui/integrations/**", "GET", ""),
        // The suite's connection picker and the chat composer's @mention list
        // live under /api/apps/integrations. The handler filters connections by
        // owner_user_id, so any authenticated user may read their own list.
        RoutePermission::new("/api/apps/integrations/**", "GET", ""),
        // #2346 — provider editor writes are admin-only; reads stay available
        // to every authenticated user through the line above.
        RoutePermission::new("/api/apps/integrations/providers", "POST", ""),
        RoutePermission::new("/api/apps/integrations/providers/**", "PUT", ""),
        RoutePermission::new("/api/apps/integrations/providers/**", "DELETE", ""),
        // User self-service (profile, security, storage)
        RoutePermission::new("/api/ui/user/**", "GET", ""),
        RoutePermission::new("/api/ui/user/**", "POST", ""),
        RoutePermission::new("/api/ui/user/**", "PUT", ""),
        RoutePermission::new("/api/ui/user/**", "DELETE", ""),
        // Workspace shell and pages (blocks)
        RoutePermission::new("/api/ui/workspaces/**", "GET", ""),
        RoutePermission::new("/api/ui/workspaces/**", "POST", ""),
        RoutePermission::new("/api/ui/workspaces/**", "PUT", ""),
        RoutePermission::new("/api/ui/workspaces/**", "DELETE", ""),
        RoutePermission::new("/api/ui/pages/**", "GET", ""),
        RoutePermission::new("/api/ui/pages/**", "POST", ""),
        RoutePermission::new("/api/ui/pages/**", "PUT", ""),
        RoutePermission::new("/api/ui/pages/**", "DELETE", ""),
        // Tax (Brazilian NF-e/CT-e/NFS-e/SPED)
        RoutePermission::new("/api/tax/**", "GET", ""),
        RoutePermission::new("/api/tax/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/tax/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/tax/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/tax/**", "GET", ""),
        RoutePermission::new("/api/fiscal/**", "GET", ""),
        RoutePermission::new("/api/fiscal/**", "POST", ""),
        RoutePermission::new("/api/banking/**", "GET", ""),
        RoutePermission::new("/api/banking/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/banking/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/banking/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Directory / Users & Groups management
        RoutePermission::new("/users/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/users/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/users/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/users/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/groups/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/groups/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/groups/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/groups/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // SCIM 2.0 endpoints (Azure AD sync)
        RoutePermission::new("/scim/v2/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/scim/v2/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/scim/v2/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/scim/v2/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        // Directory management (nested under /api/directory/)
        RoutePermission::new("/api/directory/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/directory/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/directory/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/directory/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
    ]
}

pub(crate) fn rbac_self_service_routes() -> Vec<RoutePermission> {
    vec![
        RoutePermission::new("/api/rbac/my-permissions", "GET", ""),
        RoutePermission::new("/api/rbac/check", "POST", ""),
        RoutePermission::new("/api/rbac/users/{user_id}/permissions", "GET", ""),
    ]
}

pub(crate) fn super_admin_routes() -> Vec<RoutePermission> {
    vec![
        RoutePermission::new("/api/rbac/**", "GET", "").with_roles(vec!["SuperAdmin".into()]),
        RoutePermission::new("/api/rbac/**", "POST", "").with_roles(vec!["SuperAdmin".into()]),
        RoutePermission::new("/api/rbac/**", "PUT", "").with_roles(vec!["SuperAdmin".into()]),
        RoutePermission::new("/api/rbac/**", "DELETE", "").with_roles(vec!["SuperAdmin".into()]),
    ]
}

// #2948 — separate file keeps this module below the 450-line limit while the
// banking RBAC decision table stays next to its route entries.
#[cfg(test)]
#[path = "routes_admin_banking_tests.rs"]
mod banking_routes_tests;
