use super::*;

use botbilling::commercial::{
    local_installation_id, CommercialRefusal, CommercialRefusalCode, ProviderStatus,
};
use crate::saas_provider_policy::{
    audit_details, evaluate_sale_readiness, validate_default_change, validate_registration,
    ProviderRecord, ProviderRegistrySnapshot, RegisterProviderInput,
};

use super::saas_provider_db::{
    api_error, conflict_error, internal_error, load_snapshot, provider_installation_id,
    record_provider_audit, require_platform_admin,
};

#[derive(Debug, Deserialize, Default)]
pub(crate) struct ProviderQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub installation_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateSaasProviderBody {
    pub installation_id: Option<Uuid>,
    pub operating_org_id: Uuid,
    pub commercial_branch_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub status: Option<String>,
    pub settlement_status: Option<String>,
    pub make_default: Option<bool>,
    pub expected_installation_revision: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpdateSaasProviderBody {
    pub expected_revision: i64,
    pub display_name: Option<String>,
    pub slug: Option<String>,
    pub status: Option<String>,
    pub settlement_status: Option<String>,
    pub offers_published: Option<bool>,
    pub operating_org_id: Option<Uuid>,
    pub commercial_branch_id: Option<Uuid>,
    pub set_default: Option<bool>,
    pub reason: Option<String>,
    pub customer_disposition: Option<String>,
    pub confirm_impact: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TransferSaasProviderBody {
    pub expected_revision: i64,
    pub operating_org_id: Uuid,
    pub commercial_branch_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ProviderDomainBody {
    pub host: String,
    pub verify: Option<bool>,
    pub revoke: Option<bool>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GrantOperatorBody {
    pub grantee_user_id: Uuid,
    pub role: Option<String>,
    pub reason: Option<String>,
}

pub(crate) fn parse_status(raw: Option<&str>) -> Result<Option<ProviderStatus>, (StatusCode, String)> {
    match raw {
        Some(value) => ProviderStatus::parse(value)
            .map(Some)
            .ok_or_else(|| api_error(CommercialRefusal::new(
                CommercialRefusalCode::InvalidInput,
                "Unknown provider status.",
            ))),
        None => Ok(None),
    }
}

pub(crate) fn provider_json(snapshot: &ProviderRegistrySnapshot, record: &ProviderRecord) -> serde_json::Value {
    let org = snapshot.organization(record.operating_org_id);
    let branch = snapshot.branch(record.commercial_branch_id);
    let verified_domains: Vec<String> = snapshot
        .domains
        .iter()
        .filter(|d| d.provider_id == record.id && d.verified && !d.revoked)
        .map(|d| d.normalized_host.clone())
        .collect();
    let readiness = evaluate_sale_readiness(
        record,
        &snapshot.domains,
        if record.offers_published { "published" } else { "draft" },
        0,
        None,
        true,
    );
    serde_json::json!({
        "id": record.id,
        "installation_id": record.installation_id,
        "operating_org_id": record.operating_org_id,
        "operating_org_name": org.map(|o| o.name.clone()),
        "operating_org_slug": org.map(|o| o.slug.clone()),
        "commercial_branch_id": record.commercial_branch_id,
        "commercial_branch_name": branch.map(|b| b.name.clone()),
        "commercial_branch_slug": branch.map(|b| b.slug.clone()),
        "slug": record.slug,
        "display_name": record.display_name,
        "status": record.status.as_str(),
        "revision": record.revision,
        "settlement_status": record.settlement_status,
        "offers_published": record.offers_published,
        "is_default": snapshot.default_provider_id == Some(record.id),
        "verified_domains": verified_domains,
        "offer_ready": readiness.ready,
        "preview_url": format!("/cloud/store?seller={}", record.slug),
    })
}

fn filter_providers(
    snapshot: &ProviderRegistrySnapshot,
    query: &ProviderQuery,
) -> Result<Vec<ProviderRecord>, (StatusCode, String)> {
    let status = parse_status(query.status.as_deref())?;
    let needle = query.q.as_deref().map(|s| s.trim().to_ascii_lowercase());
    let mut rows: Vec<ProviderRecord> = snapshot
        .providers
        .iter()
        .filter(|p| status.map_or(true, |s| p.status == s))
        .filter(|p| match &needle {
            Some(q) if !q.is_empty() => {
                let org = snapshot.organization(p.operating_org_id);
                let branch = snapshot.branch(p.commercial_branch_id);
                p.slug.to_ascii_lowercase().contains(q)
                    || p.display_name.to_ascii_lowercase().contains(q)
                    || org.is_some_and(|o| o.name.to_ascii_lowercase().contains(q))
                    || branch.is_some_and(|b| b.name.to_ascii_lowercase().contains(q))
            }
            _ => true,
        })
        .cloned()
        .collect();
    rows.sort_by(|a, b| a.display_name.cmp(&b.display_name).then_with(|| a.id.cmp(&b.id)));
    Ok(rows)
}

/// `GET /api/cloud/admin/saas-providers`
pub(crate) async fn list_saas_providers(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<ProviderQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = query.installation_id.unwrap_or_else(local_installation_id);
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let rows = filter_providers(&snapshot, &query)?;
    let providers: Vec<serde_json::Value> = rows.iter().map(|p| provider_json(&snapshot, p)).collect();
    Ok(Json(serde_json::json!({
        "installation_id": snapshot.installation_id,
        "default_provider_id": snapshot.default_provider_id,
        "providers": providers,
    })))
}

/// `GET /api/cloud/admin/saas-providers/search` — admin-only search fragment.
pub(crate) async fn search_saas_providers(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<ProviderQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    list_saas_providers(State(service), headers, Query(query)).await
}

/// `GET /api/cloud/admin/saas-providers/eligible-organizations` — admin-only
/// searchable organization picker with disambiguating branch and public name.
pub(crate) async fn eligible_saas_provider_organizations(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<ProviderQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = query.installation_id.unwrap_or_else(local_installation_id);
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let needle = query.q.as_deref().map(|s| s.trim().to_ascii_lowercase());
    let active_orgs: std::collections::HashSet<Uuid> = snapshot
        .providers
        .iter()
        .filter(|p| p.status == ProviderStatus::Active)
        .map(|p| p.operating_org_id)
        .collect();
    let mut organizations = Vec::new();
    for org in &snapshot.organizations {
        if active_orgs.contains(&org.id) {
            continue;
        }
        if crate::saas_provider_policy::is_upstream_infrastructure_provider(&org.slug).is_some() {
            continue;
        }
        let branches: Vec<serde_json::Value> = snapshot
            .branches
            .iter()
            .filter(|b| b.org_id == org.id && b.is_active)
            .filter(|b| match &needle {
                Some(q) if !q.is_empty() => {
                    org.name.to_ascii_lowercase().contains(q)
                        || org.slug.to_ascii_lowercase().contains(q)
                        || b.name.to_ascii_lowercase().contains(q)
                        || b.slug.to_ascii_lowercase().contains(q)
                }
                _ => true,
            })
            .map(|b| serde_json::json!({
                "id": b.id,
                "name": b.name,
                "slug": b.slug,
            }))
            .collect();
        if branches.is_empty() {
            continue;
        }
        organizations.push(serde_json::json!({
            "id": org.id,
            "name": org.name,
            "slug": org.slug,
            "branches": branches,
        }));
    }
    Ok(Json(serde_json::json!({
        "installation_id": installation_id,
        "organizations": organizations,
    })))
}

/// `POST /api/cloud/admin/saas-providers` — Save draft by default.
pub(crate) async fn create_saas_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<CreateSaasProviderBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = body.installation_id.unwrap_or_else(local_installation_id);
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let requested_status = parse_status(body.status.as_deref())?.unwrap_or(ProviderStatus::Draft);
    if !matches!(requested_status, ProviderStatus::Draft | ProviderStatus::Active) {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidStatusTransition,
            "New providers start as draft or active.",
        )));
    }
    let settlement_status = body.settlement_status.as_deref().unwrap_or("unconfigured").trim().to_ascii_lowercase();
    if !matches!(settlement_status.as_str(), "unconfigured" | "pending" | "configured" | "suspended") {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Unknown settlement status.",
        )));
    }
    let input = RegisterProviderInput {
        installation_id,
        operating_org_id: body.operating_org_id,
        commercial_branch_id: body.commercial_branch_id,
        slug: body.slug,
        display_name: body.display_name,
        requested_status,
        make_default: body.make_default.unwrap_or(false),
    };
    let normalized = validate_registration(&input, &snapshot).map_err(api_error)?;
    if normalized.make_default {
        validate_default_change(
            &snapshot,
            body.expected_installation_revision.unwrap_or(snapshot.revision),
            None,
        )
        .map_err(api_error)?;
    }
    let provider_id = Uuid::new_v4();
    diesel::sql_query("BEGIN").execute(&mut conn).map_err(|e| internal_error("BEGIN", e))?;
    let apply = (|| -> Result<(), (StatusCode, String)> {
        let inserted = diesel::sql_query(
            "INSERT INTO saas_providers \
             (id, installation_id, operating_org_id, commercial_branch_id, slug, display_name, \
              status, revision, settlement_status, offers_published, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8, false, NOW(), NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(provider_id)
        .bind::<diesel::sql_types::Uuid, _>(normalized.installation_id)
        .bind::<diesel::sql_types::Uuid, _>(normalized.operating_org_id)
        .bind::<diesel::sql_types::Uuid, _>(normalized.commercial_branch_id)
        .bind::<diesel::sql_types::Text, _>(&normalized.slug)
        .bind::<diesel::sql_types::Text, _>(&normalized.display_name)
        .bind::<diesel::sql_types::Text, _>(normalized.status.as_str())
        .bind::<diesel::sql_types::Text, _>(&settlement_status)
        .execute(&mut conn);
        if let Err(e) = inserted {
            let text = e.to_string();
            if text.contains("uq_saas_providers_installation_slug") {
                return Err(conflict_error(
                    CommercialRefusalCode::ProviderSlugConflict,
                    "Another provider in this installation already uses that public slug.",
                ));
            }
            if text.contains("uq_saas_providers_active_operating_org") {
                return Err(conflict_error(
                    CommercialRefusalCode::ProviderOrgConflict,
                    "This organization already has an active provider registration in this installation.",
                ));
            }
            return Err(internal_error("Provider insert", e));
        }
        if normalized.make_default {
            let updated = diesel::sql_query(
                "UPDATE saas_installations SET default_provider_id = $1, revision = revision + 1, \
                        updated_at = NOW() WHERE id = $2 AND revision = $3",
            )
            .bind::<diesel::sql_types::Uuid, _>(provider_id)
            .bind::<diesel::sql_types::Uuid, _>(installation_id)
            .bind::<diesel::sql_types::BigInt, _>(snapshot.revision)
            .execute(&mut conn)
            .map_err(|e| internal_error("Default provider update", e))?;
            if updated == 0 {
                return Err(conflict_error(
                    CommercialRefusalCode::StaleRevision,
                    "The installation default changed since it was loaded.",
                ));
            }
        }
        Ok(())
    })();
    if let Err(e) = apply {
        let _ = diesel::sql_query("ROLLBACK").execute(&mut conn);
        return Err(e);
    }
    diesel::sql_query("COMMIT").execute(&mut conn).map_err(|e| internal_error("COMMIT", e))?;

    let revision = 1_i64;
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.create",
        installation_id,
        Some(provider_id),
        Some(normalized.operating_org_id),
        Some(normalized.commercial_branch_id),
        revision,
        body.reason.as_deref(),
    );
    record_provider_audit(
        &service,
        &headers,
        Some(normalized.commercial_branch_id),
        "saas_provider.create",
        Some(provider_id),
        &details,
    );
    let updated_snapshot = load_snapshot(&mut conn, installation_id)?;
    let record = updated_snapshot
        .provider(provider_id)
        .ok_or_else(|| internal_error("Provider reload", "inserted provider missing"))?;
    Ok(Json(serde_json::json!({
        "status": "created",
        "provider": provider_json(&updated_snapshot, record),
    })))
}

/// `GET /api/cloud/admin/saas-providers/{provider_id}`
pub(crate) async fn get_saas_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let record = snapshot.provider(provider_id).ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    Ok(Json(serde_json::json!({ "provider": provider_json(&snapshot, record) })))
}

