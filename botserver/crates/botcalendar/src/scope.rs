use super::*;

/// Tenant scope written alongside every calendar row. `calendars` and
/// `calendar_events` declare all three columns as `NOT NULL` without a default,
/// so a write that omits any of them is rejected by PostgreSQL.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CalendarScope {
    pub(crate) org_id: Uuid,
    pub(crate) bot_id: Uuid,
    pub(crate) branch_id: Uuid,
}

impl CalendarScope {
    pub(crate) fn require_workspace(self) -> Result<Self, StatusCode> {
        if self.org_id.is_nil() || self.branch_id.is_nil() || self.bot_id.is_nil() {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(self)
    }

    /// The unresolved scope, used when no branch can be resolved (anonymous caller
    /// or unreachable database). The read paths have always fallen back to it,
    /// and the write paths still need concrete values for the `NOT NULL`
    /// columns rather than a failed insert.
    pub(crate) const NIL: Self = Self {
        org_id: Uuid::nil(),
        bot_id: Uuid::nil(),
        branch_id: Uuid::nil(),
    };
}

/// Resolves the caller's org, bot and branch scope from the Authorization
/// header. The branch comes from the server-minted JWT claim or the
/// user→org binding fallback (botsecurity-core); the org is the branch's
/// owning tenant and the bot is the branch's default bot. Falls back to nil
/// (global/default scope) for anonymous callers — matching the legacy
/// behavior while making authenticated requests see their own data.
pub(crate) fn resolve_calendar_scope(
    headers: &axum::http::HeaderMap,
    conn: &mut diesel::PgConnection,
) -> CalendarScope {
    use diesel::sql_query;
    use botsecurity_core::tenant;
    let org = tenant::org_from_request(headers);
    let branch = tenant::branch_from_request(headers, conn).or_else(|| {
        // Legacy sessions without an organization can use their verified binding.
        if org.is_some() { return None; }
        let email = tenant::email_from_request(headers)?;
        tenant::branch_from_user_binding(conn, &email)
    });
    let Some(branch_id) = branch.filter(|id| !id.is_nil()) else {
        return CalendarScope::NIL;
    };

    #[derive(diesel::QueryableByName)]
    struct ScopeRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        bot_id: Uuid,
    }
    let row = sql_query(
        "SELECT b.org_id, bot.id AS bot_id FROM branches b
         JOIN bots bot ON bot.branch_id = b.id AND bot.org_id = b.org_id
         WHERE b.id = $1 AND b.is_active AND bot.is_active
           AND ($2::uuid IS NULL OR b.org_id = $2)
         ORDER BY bot.is_default_for_branch DESC, bot.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(org)
    .get_result::<ScopeRow>(conn)
    .optional()
    .ok()
    .flatten();
    match row {
        Some(r) => CalendarScope {
            org_id: r.org_id,
            bot_id: r.bot_id,
            branch_id,
        },
        None => CalendarScope::NIL,
    }
}

/// Resolves the caller's (org_id, bot_id) scope for the read paths, which
/// filter on those two columns only.
pub(crate) fn resolve_scope(
    headers: &axum::http::HeaderMap,
    conn: &mut diesel::PgConnection,
) -> (Uuid, Uuid) {
    let scope = resolve_calendar_scope(headers, conn);
    (scope.org_id, scope.bot_id)
}

/// Scope used by the write paths, resolved from request headers with a graceful
/// fallback to the global scope when the database is unreachable.
pub(crate) fn write_scope_from_headers(
    state: &Arc<DbPool>,
    headers: &axum::http::HeaderMap,
) -> CalendarScope {
    match state.get() {
        Ok(mut conn) => resolve_calendar_scope(headers, &mut conn),
        Err(_) => CalendarScope::NIL,
    }
}

/// Pure tenant-ownership predicate for a calendar reference (issue #2894).
///
/// Every `calendars` row carries the three scope columns. A write handler may
/// only follow a client-supplied `calendar_id` when all three match the caller's
/// verified scope — otherwise the event would be attributed to a calendar in a
/// different org/branch. Kept free of any DB/IO so the cross-tenant rule can be
/// unit-tested without a running server.
pub(crate) fn calendar_in_scope(
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    scope: &CalendarScope,
) -> bool {
    org_id == scope.org_id && bot_id == scope.bot_id && branch_id == scope.branch_id
}

/// Loads the calendar referenced by a client-supplied id and rejects it unless
/// it belongs to the caller's verified tenant scope (issue #2894).
///
/// Returns NOT_FOUND when no calendar with that id exists and FORBIDDEN when it
/// exists but belongs to another tenant. Erring on the side of hiding existence
/// is deliberate: a cross-tenant id must never be followed by a write.
pub(crate) async fn ensure_calendar_in_scope(
    state: &Arc<DbPool>,
    scope: &CalendarScope,
    calendar_id: Uuid,
) -> Result<(), StatusCode> {
    let pool = state.clone();
    let target = *scope;
    let calendar = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        calendars::table
            .find(calendar_id)
            .first::<CalendarRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;

    match calendar {
        None => Err(StatusCode::NOT_FOUND),
        Some(record)
            if !calendar_in_scope(record.org_id, record.bot_id, record.branch_id, &target) =>
        {
            Err(StatusCode::FORBIDDEN)
        }
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
mod calendar_scope_guard_tests {
    use super::*;

    fn scope() -> CalendarScope {
        CalendarScope {
            org_id: Uuid::new_v4(),
            bot_id: Uuid::new_v4(),
            branch_id: Uuid::new_v4(),
        }
    }

    #[test]
    fn accepts_a_calendar_whose_full_scope_matches() {
        let s = scope();
        assert!(calendar_in_scope(s.org_id, s.bot_id, s.branch_id, &s));
    }

    #[test]
    fn rejects_a_calendar_from_another_org() {
        let s = scope();
        assert!(!calendar_in_scope(
            Uuid::new_v4(),
            s.bot_id,
            s.branch_id,
            &s
        ));
    }

    #[test]
    fn rejects_a_calendar_from_another_bot() {
        let s = scope();
        assert!(!calendar_in_scope(
            s.org_id,
            Uuid::new_v4(),
            s.branch_id,
            &s
        ));
    }

    #[test]
    fn rejects_a_calendar_from_another_branch_of_the_same_org() {
        let s = scope();
        assert!(!calendar_in_scope(s.org_id, s.bot_id, Uuid::new_v4(), &s));
    }

    #[test]
    fn rejects_real_tenant_when_caller_scope_is_nil() {
        let s = CalendarScope::NIL;
        assert!(!calendar_in_scope(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            &s
        ));
    }
}

/// Resolves the user email from an opaque suite session token (`gb_*`) in the
/// Authorization header via the shared session cache lookup.
pub(crate) fn session_email(headers: &axum::http::HeaderMap) -> Option<String> {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok())?;
    let token = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))?;
    botsecurity_core::lookup_session_cache(token).map(|u| u.email)
}

pub trait SecretsProvider: Send + Sync + 'static {
    fn get_value(&self, path: &str, key: &str) -> Option<String>;
}

pub trait DefaultBotProvider: Send + Sync + 'static {
    fn get_default_bot(&self, conn: &mut diesel::PgConnection) -> (Uuid, String);
}

pub trait CalendarEngineProvider: Send + Sync + 'static {}


#[test]
fn workspace_calendars_reject_unbound_sessions() {
    assert_eq!(CalendarScope::NIL.require_workspace().err(), Some(StatusCode::FORBIDDEN));
    let scoped = CalendarScope { org_id: Uuid::new_v4(), branch_id: Uuid::new_v4(), bot_id: Uuid::new_v4() };
    assert!(scoped.require_workspace().is_ok());
    assert!(CalendarScope { branch_id: Uuid::nil(), ..scoped }.require_workspace().is_err());
}
