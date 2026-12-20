//! Typed RBAC gate for catalog commands (#2448 criterion 5).
//!
//! The per-verb `admin_only` flag is enforced here, in the trusted in-process
//! execution path — never by prompt text, tool availability or an input filter.
//! Role-resolution failures deny explicitly (fail closed) and the client only
//! ever receives a fixed, sanitized message.
//!
//! SECURITY (GHSA-x7gf-79ph-f85m): the role is always resolved **for the bot
//! the call targets** — `resolve_user_role_for_bot` over the bot's own
//! organisation — never with the global `resolve_user_role`. An admin of
//! tenant A talking to a public bot of tenant B is a regular user there, so the
//! same catalog row cannot be listed and cannot be executed in that tenant.

use super::*;
use crate::security::user_role::{
    admin_only_for_role, admin_only_routes, resolve_user_role_for_bot, AdminRoute, ROLE_ADMIN,
    ROLE_USER,
};

/// Denial reasons. Kept typed so every caller renders the same stable,
/// non-sensitive message instead of interpolating a command name, REST path or
/// a database error into the chat reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommandAuthError {
    AdminRequired,
    RoleUnresolved,
}

impl CommandAuthError {
    pub(super) fn sanitized_message(self) -> &'static str {
        match self {
            Self::AdminRequired => "command denied: admin role required",
            Self::RoleUnresolved => "command denied: caller role could not be resolved",
        }
    }
}

impl From<CommandAuthError> for String {
    fn from(error: CommandAuthError) -> Self {
        error.sanitized_message().to_string()
    }
}

/// Pure decision table — no DB, no I/O. `None` means the caller's role could
/// not be resolved and is always denied for an admin-gated verb.
pub(super) fn authorize_admin_command(
    role: Option<&str>,
    admin_only: bool,
) -> Result<(), CommandAuthError> {
    if !admin_only {
        return Ok(());
    }
    match role {
        Some(crate::security::user_role::ROLE_ADMIN) => Ok(()),
        Some(_) => Err(CommandAuthError::AdminRequired),
        None => Err(CommandAuthError::RoleUnresolved),
    }
}

/// True when the catalog marks the named verb admin-only.
pub(super) fn requires_admin(name: &str) -> bool {
    commands_list()
        .iter()
        .any(|c| c.name == name && c.admin_only)
}

/// Enforces the catalog's `admin_only` flag for the trusted in-process path
/// (#2448), resolving the role **inside the target bot's tenant**
/// (GHSA-x7gf-79ph-f85m). An unresolved role is denied, never treated as a
/// user.
pub(super) fn authorize_catalog_command(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_id: Uuid,
    name: &str,
) -> Result<(), CommandAuthError> {
    let gated = requires_admin(name);
    let role = gated
        .then(|| resolve_gated_role(state, user_id, bot_id))
        .flatten();
    authorize_admin_command(role.as_deref(), gated)
}

/// The organisation (`bots.org_id`) whose tenant owns `bot_id`.
///
/// GHSA-x7gf-79ph-f85m: the catalog judges the caller against the **target
/// bot's** tenant, never the caller's own. `None` (unknown bot, nil bot id or
/// a pool error) is fail-closed: `resolve_user_role_for_bot` then only grants
/// `admin` to a platform admin.
pub(super) fn bot_org(state: &Arc<AppState>, bot_id: Uuid) -> Option<Uuid> {
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    let mut conn = state.conn.get().ok()?;
    diesel::sql_query("SELECT org_id FROM bots WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result::<OrgRow>(&mut conn)
        .ok()
        .map(|row| row.org_id)
}

/// Resolves the role for an admin-gated call **inside the target bot's
/// tenant**. The shared resolver degrades to `user` on a pool failure; probing
/// the pool first lets this gate report a genuine unresolved-role denial instead
/// of silently treating it as a user.
pub(super) fn resolve_gated_role(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_id: Uuid,
) -> Option<String> {
    state.conn.get().ok()?;
    let org_id = bot_org(state, bot_id);
    let role = resolve_user_role_for_bot(&state.conn, user_id, bot_id, org_id);
    (!role.is_empty()).then_some(role)
}

/// The caller's role in one bot's tenant, plus the deployment's admin-only
/// endpoint matrix read once.
///
/// `api.find` and `commands.list` classify dozens of rows per call; resolving
/// the tenant role and reading `rbac_api_permissions` once keeps that cheap and
/// keeps every row of one answer on the same role (GHSA-x7gf-79ph-f85m).
pub(super) struct TenantRole {
    role: String,
    /// True only when the pool handed out a connection. An unresolved role is
    /// denied for admin-gated verbs (`authorize_admin_command(None, true)`).
    resolved: bool,
    routes: Result<Vec<AdminRoute>, String>,
}

impl TenantRole {
    pub(super) fn resolve(state: &Arc<AppState>, user_id: Uuid, bot_id: Uuid) -> Self {
        let resolved_role = resolve_gated_role(state, user_id, bot_id);
        let resolved = resolved_role.is_some();
        let role = resolved_role.unwrap_or_else(|| ROLE_USER.to_string());
        // An admin is never denied, so the matrix is not read for them (the
        // same shortcut `commands.list` used before).
        let routes = if role == ROLE_ADMIN {
            Ok(Vec::new())
        } else {
            admin_only_routes(&state.conn)
        };
        Self {
            role,
            resolved,
            routes,
        }
    }

    pub(super) fn role(&self) -> &str {
        &self.role
    }

    pub(super) fn is_admin(&self) -> bool {
        self.gate_role() == Some(ROLE_ADMIN)
    }

    /// The role handed to [`authorize_admin_command`]: `None` (deny) when the
    /// pool never resolved it.
    pub(super) fn gate_role(&self) -> Option<&str> {
        self.resolved.then_some(self.role.as_str())
    }

    /// True when `(method, path)` is administrator-only and this caller is not
    /// an administrator **in this bot's tenant**. A matrix read failure denies
    /// (fail closed, #2632).
    pub(super) fn denies_endpoint(&self, method: &str, path: &str) -> bool {
        admin_only_for_role(&self.routes, &self.role, method, path)
    }
}

#[cfg(test)]
impl TenantRole {
    /// A role + matrix pair without a database, so the bot-scoped decision
    /// table is testable where the rest of the gate is.
    pub(super) fn seeded(role: &str, routes: Result<Vec<AdminRoute>, String>) -> Self {
        Self {
            role: role.to_string(),
            resolved: true,
            routes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2448 — an admin may run an admin-only verb; a regular user may not.
    #[test]
    fn admin_allowed_non_admin_denied() {
        assert_eq!(authorize_admin_command(Some(ROLE_ADMIN), true), Ok(()));
        assert_eq!(
            authorize_admin_command(Some(ROLE_USER), true),
            Err(CommandAuthError::AdminRequired)
        );
    }

    /// #2448 — a failure to resolve the role denies (fail closed), while a
    /// non-gated verb stays callable by everyone.
    #[test]
    fn unresolved_role_denied_and_plain_verbs_open() {
        assert_eq!(
            authorize_admin_command(None, true),
            Err(CommandAuthError::RoleUnresolved)
        );
        assert_eq!(authorize_admin_command(None, false), Ok(()));
        assert_eq!(authorize_admin_command(Some(ROLE_USER), false), Ok(()));
        assert_eq!(
            CommandAuthError::AdminRequired.sanitized_message(),
            "command denied: admin role required"
        );
    }

    /// #2752 — non-admins are rejected before any handler runs.
    #[test]
    fn state_changing_commands_require_admin() {
        for name in [
            "database.rows.insert",
            "database.rows.update",
            "database.rows.import",
            "database.rows.delete",
            "database.rows.batch_delete",
            "database.table.create",
            "database.column.add",
            "database.connections.create",
            "compliance.framework.create",
            "compliance.control.add",
            "compliance.evidence.attach",
            "integrations.api-keys.create",
            "integrations.webhooks.create",
            "docs.track_changes.accept_all",
            "sheet.worksheets.delete",
        ] {
            assert!(requires_admin(name), "{name} is not gated for admin");
        }
        assert!(!requires_admin("database.tables.list"));
    }

    /// #2752 — adding a database verb without `admin_only: true` fails here.
    #[cfg(feature = "database")]
    #[test]
    fn every_database_verb_is_admin_only() {
        for name in database_verbs::declared_verbs() {
            assert!(
                requires_admin(name),
                "database verb {name} needs admin_only"
            );
        }
    }

    /// GHSA-x7gf-79ph-f85m — a caller who is an admin of another tenant reaches
    /// the catalog as `user`: the deployment matrix hides its rows from
    /// `api.find`/`commands.list` and the executor refuses the verb.
    #[test]
    fn tenant_scoped_admin_hides_rows_and_denies_the_verb() {
        let admin_elsewhere = TenantRole::seeded(
            ROLE_USER,
            Ok(vec![("*".to_string(), "/api/billing%".to_string())]),
        );
        assert!(!admin_elsewhere.is_admin());
        assert!(admin_elsewhere.denies_endpoint("POST", "/api/billing/invoices"));
        assert!(!admin_elsewhere.denies_endpoint("GET", "/api/chat/messages"));
        assert_eq!(
            authorize_admin_command(admin_elsewhere.gate_role(), true),
            Err(CommandAuthError::AdminRequired)
        );

        // The admin of the target bot's own tenant keeps both surfaces.
        let bot_admin = TenantRole::seeded(ROLE_ADMIN, Ok(Vec::new()));
        assert!(bot_admin.is_admin());
        assert!(!bot_admin.denies_endpoint("POST", "/api/billing/invoices"));
        assert_eq!(authorize_admin_command(bot_admin.gate_role(), true), Ok(()));
    }

    /// A role the pool could not resolve is not a `user`: an admin-gated verb
    /// is refused as unresolved and every endpoint stays denied.
    #[test]
    fn unresolved_tenant_role_fails_closed() {
        let unresolved = TenantRole {
            role: ROLE_USER.to_string(),
            resolved: false,
            routes: Err("pool closed".to_string()),
        };
        assert_eq!(unresolved.gate_role(), None);
        assert_eq!(
            authorize_admin_command(unresolved.gate_role(), true),
            Err(CommandAuthError::RoleUnresolved)
        );
        assert!(
            unresolved.denies_endpoint("GET", "/api/chat/messages"),
            "a matrix read failure must deny every endpoint"
        );
    }
}
