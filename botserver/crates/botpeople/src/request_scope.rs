//! Every People query is scoped to a verified workspace. A CRM contact
//! with a matching email is not proof of membership in a tenant.

use super::*;

pub(super) fn tenant_branch(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<Uuid, ApiError> {
    let branch = scope::branch_from_claim(headers).or_else(|| {
        let email = scope::email_from_jwt(headers).or_else(|| scope::email_from_session(headers))?;
        botsecurity_core::tenant::branch_from_user_binding(conn, &email)
    });
    branch.filter(|id| !id.is_nil()).ok_or_else(|| {
        api_error(&locale_from_headers(headers), StatusCode::FORBIDDEN, "auth-error-unauthorized")
    })
}

/// `people` addressed by primary key *and* tenant branch.
pub(super) type ScopedPerson = diesel::dsl::Filter<
    diesel::dsl::Filter<people::table, diesel::dsl::Eq<people::id, Uuid>>,
    diesel::dsl::Eq<people::branch_id, Uuid>,
>;

/// The only accepted way to address one person.
pub(super) fn scoped_person(id: Uuid, branch_id: Uuid) -> ScopedPerson {
    people::table
        .filter(people::id.eq(id))
        .filter(people::branch_id.eq(branch_id))
}

/// `people_teams` addressed by primary key *and* tenant branch.
pub(super) type ScopedTeam = diesel::dsl::Filter<
    diesel::dsl::Filter<people_teams::table, diesel::dsl::Eq<people_teams::id, Uuid>>,
    diesel::dsl::Eq<people_teams::branch_id, Uuid>,
>;

/// The only accepted way to address one team.
pub(super) fn scoped_team(id: Uuid, branch_id: Uuid) -> ScopedTeam {
    people_teams::table
        .filter(people_teams::id.eq(id))
        .filter(people_teams::branch_id.eq(branch_id))
}

/// `people_time_off` addressed by primary key *and* tenant branch.
pub(super) type ScopedTimeOff = diesel::dsl::Filter<
    diesel::dsl::Filter<people_time_off::table, diesel::dsl::Eq<people_time_off::id, Uuid>>,
    diesel::dsl::Eq<people_time_off::branch_id, Uuid>,
>;

/// The only accepted way to address one time-off request.
pub(super) fn scoped_time_off(id: Uuid, branch_id: Uuid) -> ScopedTimeOff {
    people_time_off::table
        .filter(people_time_off::id.eq(id))
        .filter(people_time_off::branch_id.eq(branch_id))
}
