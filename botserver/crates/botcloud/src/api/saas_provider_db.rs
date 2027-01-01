use super::*;

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use crate::saas_provider_policy::{
    DomainRecord, OrgRef, ProviderImpactCounts, ProviderRecord, ProviderRegistrySnapshot,
};

pub(crate) fn api_error(err: CommercialRefusal) -> (StatusCode, String) {
    let status = match err.http_status() {
        401 => StatusCode::UNAUTHORIZED,
        403 => StatusCode::FORBIDDEN,
        409 => StatusCode::CONFLICT,
        400 => StatusCode::BAD_REQUEST,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        serde_json::json!({
            "error": err.code.as_str(),
            "message": err.message,
        })
        .to_string(),
    )
}

pub(crate) fn internal_error(context: &str, detail: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{context}: {detail}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        serde_json::json!({
            "error": "internal_error",
            "message": "The request could not be completed.",
        })
        .to_string(),
    )
}

/// Verified email claim from a real Bearer JWT (cookie sessions are bridged to
/// one by the Cloud middleware). Forged or missing tokens yield `None`.
pub(crate) fn verified_platform_admin_email(headers: &HeaderMap) -> Option<String> {
    botsecurity_auth::platform_admin::email_from_bearer(headers)
}

pub(crate) fn platform_forbidden() -> (StatusCode, String) {
    (
        StatusCode::FORBIDDEN,
        serde_json::json!({
            "error": "forbidden",
            "message": "Platform superadmin access is required.",
        })
        .to_string(),
    )
}

/// Verified email for a platform-admin request. Bearer claims come from the
/// signed Cloud JWT; the session extension is only populated by the global auth
/// middleware after it has verified the HttpOnly cookie/session.
pub(crate) fn platform_admin_email_from_request(
    headers: &HeaderMap,
    user: Option<&botsecurity_auth::auth_api::types::AuthenticatedUser>,
) -> Option<String> {
    if let Some(email) = verified_platform_admin_email(headers) {
        return Some(email);
    }
    user.and_then(|value| value.email.clone())
        .filter(|email| !email.trim().is_empty())
}

pub(crate) fn require_platform_admin_request(
    headers: &HeaderMap,
    user: Option<&botsecurity_auth::auth_api::types::AuthenticatedUser>,
    conn: &mut diesel::PgConnection,
) -> Result<(), (StatusCode, String)> {
    let Some(email) = platform_admin_email_from_request(headers, user) else {
        return Err(platform_forbidden());
    };
    match botsecurity_auth::platform_admin::is_platform_admin_for_email(conn, &email) {
        Ok(true) => Ok(()),
        Ok(false) => Err(platform_forbidden()),
        Err(e) => Err(internal_error("Authorization", e)),
    }
}

pub(crate) fn require_platform_admin(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<(), (StatusCode, String)> {
    require_platform_admin_request(headers, None, conn)
}

pub(crate) fn actor_email(headers: &HeaderMap) -> String {
    verified_platform_admin_email(headers).unwrap_or_else(|| "unknown".to_string())
}

pub(crate) fn record_provider_audit(
    service: &SaasService,
    headers: &HeaderMap,
    branch_id: Option<Uuid>,
    action: &str,
    provider_id: Option<Uuid>,
    details: &str,
) {
    let actor = actor_email(headers);
    let entity_id = provider_id.map(|id| id.to_string());
    crate::payment_cards::record_cloud_audit(
        service,
        branch_id.unwrap_or_else(Uuid::nil),
        Some(actor.as_str()),
        action,
        "saas_provider",
        entity_id.as_deref(),
        Some(details),
    );
}

#[derive(QueryableByName)]
struct InstallationSnapshotRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    default_provider_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
}

#[derive(QueryableByName)]
struct OrgSnapshotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

#[derive(QueryableByName)]
struct BranchSnapshotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
}

#[derive(QueryableByName)]
struct ProviderSnapshotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    operating_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    commercial_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    display_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    settlement_status: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    offers_published: bool,
}

#[derive(QueryableByName)]
struct DomainSnapshotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    normalized_host: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    verified: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    revoked: bool,
}

pub(crate) fn load_snapshot(
    conn: &mut diesel::PgConnection,
    installation_id: Uuid,
) -> Result<ProviderRegistrySnapshot, (StatusCode, String)> {
    let installation = diesel::sql_query(
        "SELECT default_provider_id, revision FROM saas_installations WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<InstallationSnapshotRow>(conn)
    .optional()
    .map_err(|e| internal_error("Installation lookup", e))?
    .ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            serde_json::json!({
                "error": "installation_not_found",
                "message": "The installation does not exist.",
            })
            .to_string(),
        )
    })?;

    let organizations = diesel::sql_query(
        "SELECT org_id, slug, name FROM organizations \
          WHERE org_id <> '00000000-0000-0000-0000-000000000000' ORDER BY name",
    )
    .load::<OrgSnapshotRow>(conn)
    .map_err(|e| internal_error("Organizations query", e))?
    .into_iter()
    .map(|r| OrgRef {
        id: r.org_id,
        slug: r.slug,
        name: r.name,
        is_active: true,
    })
    .collect();

    let branches = diesel::sql_query(
        "SELECT id, org_id, name, slug, is_active FROM branches \
          WHERE org_id IS NOT NULL ORDER BY name",
    )
    .load::<BranchSnapshotRow>(conn)
    .map_err(|e| internal_error("Branches query", e))?
    .into_iter()
    .map(|r| crate::saas_provider_policy::BranchRef {
        id: r.id,
        org_id: r.org_id,
        name: r.name,
        slug: r.slug,
        is_active: r.is_active,
    })
    .collect();

    let providers = diesel::sql_query(
        "SELECT id, installation_id, operating_org_id, commercial_branch_id, slug, \
                display_name, status, revision, settlement_status, offers_published \
           FROM saas_providers WHERE installation_id = $1 ORDER BY created_at, id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<ProviderSnapshotRow>(conn)
    .map_err(|e| internal_error("Providers query", e))?
    .into_iter()
    .map(|r| {
        let status = botbilling::commercial::ProviderStatus::parse(&r.status)
            .ok_or_else(|| internal_error("Provider status", format!("unknown status {}", r.status)))?;
        Ok(ProviderRecord {
            id: r.id,
            installation_id: r.installation_id,
            operating_org_id: r.operating_org_id,
            commercial_branch_id: r.commercial_branch_id,
            slug: r.slug,
            display_name: r.display_name,
            status,
            revision: r.revision,
            settlement_status: r.settlement_status,
            offers_published: r.offers_published,
        })
    })
    .collect::<Result<Vec<_>, (StatusCode, String)>>()?;

    let domains = diesel::sql_query(
        "SELECT d.provider_id, d.normalized_host, \
                (d.verified_at IS NOT NULL) AS verified, \
                (d.revoked_at IS NOT NULL) AS revoked \
           FROM saas_provider_domains d \
           JOIN saas_providers p ON p.id = d.provider_id \
          WHERE p.installation_id = $1 ORDER BY d.normalized_host",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<DomainSnapshotRow>(conn)
    .map_err(|e| internal_error("Domains query", e))?
    .into_iter()
    .map(|r| DomainRecord {
        provider_id: r.provider_id,
        normalized_host: r.normalized_host,
        verified: r.verified,
        revoked: r.revoked,
    })
    .collect();

    Ok(ProviderRegistrySnapshot {
        installation_id,
        default_provider_id: installation.default_provider_id,
        revision: installation.revision,
        organizations,
        branches,
        providers,
        domains,
    })
}

pub(crate) fn provider_installation_id(
    conn: &mut diesel::PgConnection,
    provider_id: Uuid,
) -> Result<Option<Uuid>, (StatusCode, String)> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        installation_id: Uuid,
    }
    diesel::sql_query("SELECT installation_id FROM saas_providers WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(provider_id)
        .get_result::<Row>(conn)
        .optional()
        .map(|row| row.map(|r| r.installation_id))
        .map_err(|e| internal_error("Provider lookup", e))
}

pub(crate) fn load_impact_counts(
    conn: &mut diesel::PgConnection,
    installation_id: Uuid,
    provider_id: Uuid,
) -> Result<ProviderImpactCounts, (StatusCode, String)> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    #[derive(QueryableByName)]
    struct CurrencyRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        currency: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        total: String,
    }

    let active_customer_accounts = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM saas_customer_accounts \
          WHERE installation_id = $1 AND provider_id = $2 AND status = 'active'",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .get_result::<CountRow>(conn)
    .map_err(|e| internal_error("Account count", e))?
    .count;

    let active_service_bindings = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM saas_customer_service_bindings \
          WHERE installation_id = $1 AND provider_id = $2 AND status = 'active'",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .get_result::<CountRow>(conn)
    .map_err(|e| internal_error("Binding count", e))?
    .count;

    let existing_invoices = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM saas_commercial_record_links \
          WHERE installation_id = $1 AND provider_id = $2 \
            AND record_type = 'invoice' AND status <> 'archived'",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .get_result::<CountRow>(conn)
    .map_err(|e| internal_error("Invoice link count", e))?
    .count;

    let rows = diesel::sql_query(
        "SELECT bi.currency AS currency, COALESCE(SUM(bi.total), 0)::text AS total \
           FROM saas_commercial_record_links l \
           JOIN billing_invoices bi ON bi.id = l.record_id \
          WHERE l.installation_id = $1 AND l.provider_id = $2 \
            AND l.record_type = 'invoice' AND l.status <> 'archived' \
          GROUP BY bi.currency ORDER BY bi.currency",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .load::<CurrencyRow>(conn)
    .map_err(|e| internal_error("Invoice currency totals", e))?;
    let currency_totals = rows.into_iter().map(|r| (r.currency, r.total)).collect();

    Ok(ProviderImpactCounts {
        active_customer_accounts,
        active_service_bindings,
        existing_invoices,
        currency_totals,
    })
}

pub(crate) fn conflict_error(
    code: CommercialRefusalCode,
    message: &str,
) -> (StatusCode, String) {
    api_error(CommercialRefusal::new(code, message))
}

pub(crate) fn ensure_organization_not_referenced(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let count = diesel::sql_query(
        "SELECT (\
            (SELECT COUNT(*) FROM saas_providers WHERE operating_org_id = $1) + \
            (SELECT COUNT(*) FROM saas_customer_accounts WHERE customer_org_id = $1) + \
            (SELECT COUNT(*) FROM saas_commercial_record_links \
              WHERE legal_issuer_org_id = $1 OR historic_owner_org_id = $1)\
         )::bigint AS count",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<CountRow>(conn)
    .map_err(|e| internal_error("Organization reference check", e))?
    .count;
    if count > 0 {
        return Err(conflict_error(
            CommercialRefusalCode::OrganizationInUse,
            "The organization is referenced by a provider, customer account or historic commercial record.",
        ));
    }
    Ok(())
}

pub(crate) fn ensure_branch_not_referenced(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let count = diesel::sql_query(
        "SELECT (\
            (SELECT COUNT(*) FROM saas_providers WHERE commercial_branch_id = $1) + \
            (SELECT COUNT(*) FROM saas_customer_service_bindings WHERE customer_branch_id = $1)\
         )::bigint AS count",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<CountRow>(conn)
    .map_err(|e| internal_error("Branch reference check", e))?
    .count;
    if count > 0 {
        return Err(conflict_error(
            CommercialRefusalCode::BranchInUse,
            "The branch is referenced by a provider or customer service binding.",
        ));
    }
    Ok(())
}
