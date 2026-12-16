//! Explicit seller/customer ownership isolation for XRM (#4238).
//!
//! A provider staff grant (or membership in a provider organization) never
//! grants access to a buyer's own CRM branch. Provider operations work on
//! seller-owned commercial copies in the provider's operating branch, linked
//! by `provider_commercial_links`. This guard is applied centrally by
//! [`crate::scope::branch_from_jwt`] so every XRM read/write inherits it.

use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsolationDecision {
    pub provider_staff: bool,
    pub buyer_member: bool,
}

impl IsolationDecision {
    #[must_use]
    pub fn deny_provider_only(self) -> bool {
        self.provider_staff && !self.buyer_member
    }
}

#[must_use]
pub fn deny_provider_only(provider_staff: bool, buyer_member: bool) -> bool {
    IsolationDecision {
        provider_staff,
        buyer_member,
    }
    .deny_provider_only()
}

#[derive(QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    present: bool,
}

#[derive(QueryableByName)]
struct TargetOrgRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
}

fn actor_email(headers: &HeaderMap) -> Option<String> {
    crate::scope::email_from_jwt(headers)
        .or_else(|| crate::scope::email_from_session(headers))
        .map(|email| email.trim().to_ascii_lowercase())
        .filter(|email| !email.is_empty())
}

fn target_org(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    use diesel::OptionalExtension;
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<TargetOrgRow>(conn)
        .optional()
        .map(|row| row.map(|r| r.org_id))
}

fn is_provider_staff_for_customer(
    conn: &mut PgConnection,
    email: &str,
    customer_org_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT EXISTS( \
            SELECT 1 FROM provider_workspace_grants g \
            JOIN provider_commercial_links l ON l.provider_org_id = g.provider_org_id \
            WHERE g.revoked_at IS NULL \
              AND (lower(g.user_email) = lower($1) \
                   OR g.user_id = (SELECT id FROM users \
                                    WHERE lower(email) = lower($1) \
                                      AND is_active = true LIMIT 1)) \
              AND l.customer_org_id = $2 \
          ) OR EXISTS( \
            SELECT 1 FROM saas_provider_grants g \
            JOIN users u ON u.id = g.grantee_user_id \
            JOIN saas_providers p ON p.id = g.provider_id AND p.installation_id = g.installation_id \
            JOIN saas_customer_accounts a \
              ON a.provider_id = p.id AND a.installation_id = p.installation_id \
            WHERE g.status = 'active' \
              AND u.is_active = true \
              AND lower(u.email) = lower($1) \
              AND a.customer_org_id = $2 \
          ) AS present",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .get_result::<ExistsRow>(conn)?
    .present;
    Ok(row)
}

fn is_buyer_member(
    conn: &mut PgConnection,
    email: &str,
    customer_org_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    // Membership is an explicit organization relationship. Being recorded as a
    // contact email inside a buyer's CRM branch never grants buyer membership:
    // otherwise a provider staff member could add their own email as a contact
    // and bypass the seller/buyer isolation boundary.
    let row = diesel::sql_query(
        "SELECT EXISTS( \
            SELECT 1 FROM user_organizations uo \
            JOIN users u ON u.id = uo.user_id \
            WHERE lower(u.email) = lower($1) AND uo.org_id = $2 \
              AND u.is_active = true \
          ) AS present",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .get_result::<ExistsRow>(conn)?
    .present;
    Ok(row)
}

pub fn isolation_decision(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    target_branch_id: Uuid,
) -> Result<IsolationDecision, diesel::result::Error> {
    if target_branch_id.is_nil() {
        return Ok(IsolationDecision {
            provider_staff: false,
            buyer_member: false,
        });
    }
    let Some(email) = actor_email(headers) else {
        return Ok(IsolationDecision {
            provider_staff: false,
            buyer_member: false,
        });
    };
    let Some(org_id) = target_org(conn, target_branch_id)? else {
        return Ok(IsolationDecision {
            provider_staff: false,
            buyer_member: false,
        });
    };
    let provider_staff = is_provider_staff_for_customer(conn, &email, org_id)?;
    if !provider_staff {
        return Ok(IsolationDecision {
            provider_staff: false,
            buyer_member: false,
        });
    }
    let buyer_member = is_buyer_member(conn, &email, org_id)?;
    Ok(IsolationDecision {
        provider_staff,
        buyer_member,
    })
}

/// Central branch scope guard: a provider-only staff identity is scoped to the
/// nil branch for buyer CRM data, so no buyer records can be read or written.
pub fn restrict_branch_for_provider_staff(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    branch_id: Option<Uuid>,
) -> Option<Uuid> {
    let branch_id = branch_id?;
    match isolation_decision(conn, headers, branch_id) {
        Ok(decision) if decision.deny_provider_only() => {
            log::warn!(
                "XRM isolation: provider staff denied access to linked buyer branch {branch_id}"
            );
            Some(Uuid::nil())
        }
        Ok(_) => Some(branch_id),
        Err(error) => {
            log::warn!("XRM isolation check failed for branch {branch_id}: {error}");
            Some(Uuid::nil())
        }
    }
}

/// Explicit typed guard for new callers that must return 403 instead of an
/// empty branch.
pub fn ensure_buyer_crm_access(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    target_branch_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    match isolation_decision(conn, headers, target_branch_id) {
        Ok(decision) if decision.deny_provider_only() => Err((
            StatusCode::FORBIDDEN,
            "provider staff cannot access a customer's CRM records".to_string(),
        )),
        Ok(_) => Ok(()),
        Err(error) => {
            log::error!("XRM isolation check failed: {error}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unable to verify customer ownership.".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_staff_without_buyer_membership_is_denied() {
        assert!(deny_provider_only(true, false));
        assert!(!deny_provider_only(true, true));
        assert!(!deny_provider_only(false, false));
    }

    #[test]
    fn explicit_guard_denies_seller_membership_as_buyer_owner() {
        assert!(IsolationDecision {
            provider_staff: true,
            buyer_member: false
        }
        .deny_provider_only());
    }
}
