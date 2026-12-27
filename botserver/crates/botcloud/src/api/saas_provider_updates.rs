//! Version-checked provider updates, audited transfers and lifecycle impact (#4224).

use super::*;

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode, ProviderStatus};
use crate::saas_provider_policy::{
    audit_details, impact_preview, requires_impact_confirmation, validate_branch_membership,
    validate_default_change_for_status, validate_impact_action, validate_seller_not_upstream,
    validate_update, FieldDiff, ProviderRecord, ProviderUpdateInput, UpdateDecision,
};

use super::saas_provider_db::{
    api_error, conflict_error, internal_error, load_impact_counts, load_snapshot,
    provider_installation_id, record_provider_audit, require_platform_admin,
};
use super::saas_provider_offer_db::load_provider_offers;
use super::saas_provider_projection::provider_json;
use super::saas_providers::{
    parse_status, TransferSaasProviderBody, UpdateSaasProviderBody,
};

fn stale_provider_response(
    current_revision: i64,
    current: ProviderRecord,
    diff: Vec<FieldDiff>,
) -> (StatusCode, String) {
    (
        StatusCode::CONFLICT,
        serde_json::json!({
            "error": "stale_revision",
            "message": "The provider was edited by another request; reload before saving.",
            "current_revision": current_revision,
            "current": current,
            "diff": diff,
        })
        .to_string(),
    )
}

/// `PUT /api/cloud/admin/saas-providers/{provider_id}` — version-checked update.
pub(crate) async fn update_saas_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
    Json(body): Json<UpdateSaasProviderBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let current = snapshot.provider(provider_id).cloned().ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    let requested_status = parse_status(body.status.as_deref())?;
    let input = ProviderUpdateInput {
        expected_revision: body.expected_revision,
        display_name: body.display_name,
        slug: body.slug,
        status: requested_status,
        settlement_status: body.settlement_status,
        offers_published: body.offers_published,
        operating_org_id: body.operating_org_id,
        commercial_branch_id: body.commercial_branch_id,
        set_default: body.set_default,
        reason: body.reason.clone(),
        customer_disposition: body.customer_disposition.clone(),
    };
    let decision = validate_update(&current, &input, &snapshot).map_err(api_error)?;
    let validated = match decision {
        UpdateDecision::Stale { current_revision, current, diff } => {
            return Err(stale_provider_response(current_revision, current, diff));
        }
        UpdateDecision::Apply(validated) => validated,
    };
    if requires_impact_confirmation(
        current.status,
        validated.status,
        body.confirm_impact == Some(true),
    ) {
        let counts = load_impact_counts(&mut conn, installation_id, provider_id)?;
        let preview = impact_preview(&current, validated.status.as_str(), &counts);
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "impact_confirmation_required",
                "message": "Preview the pause/retire impact and confirm the action.",
                "impact_preview": preview,
            })
            .to_string(),
        ));
    }
    if validated.set_default == Some(true) {
        validate_default_change_for_status(
            &snapshot,
            snapshot.revision,
            Some(provider_id),
            Some(validated.status),
        )
        .map_err(api_error)?;
    }

    diesel::sql_query("BEGIN").execute(&mut conn).map_err(|e| internal_error("BEGIN", e))?;
    let apply = (|| -> Result<(), (StatusCode, String)> {
        let updated = diesel::sql_query(
            "UPDATE saas_providers SET display_name = $1, slug = $2, status = $3, \
                    settlement_status = $4, offers_published = $5, revision = revision + 1, \
                    updated_at = NOW() WHERE id = $6 AND revision = $7",
        )
        .bind::<diesel::sql_types::Text, _>(&validated.display_name)
        .bind::<diesel::sql_types::Text, _>(&validated.slug)
        .bind::<diesel::sql_types::Text, _>(validated.status.as_str())
        .bind::<diesel::sql_types::Text, _>(&validated.settlement_status)
        .bind::<diesel::sql_types::Bool, _>(validated.offers_published)
        .bind::<diesel::sql_types::Uuid, _>(provider_id)
        .bind::<diesel::sql_types::BigInt, _>(current.revision)
        .execute(&mut conn)
        .map_err(|e| {
            let text = e.to_string();
            if text.contains("uq_saas_providers_installation_slug") {
                conflict_error(
                    CommercialRefusalCode::ProviderSlugConflict,
                    "Another provider in this installation already uses that public slug.",
                )
            } else if text.contains("uq_saas_providers_active_operating_org") {
                conflict_error(
                    CommercialRefusalCode::ProviderOrgConflict,
                    "This organization already has an active provider registration in this installation.",
                )
            } else {
                internal_error("Provider update", e)
            }
        })?;
        if updated == 0 {
            return Err(stale_provider_response(
                current.revision,
                current.clone(),
                Vec::new(),
            ));
        }
        match validated.set_default {
            Some(true) => {
                let changed = diesel::sql_query(
                    "UPDATE saas_installations SET default_provider_id = $1, revision = revision + 1, \
                            updated_at = NOW() WHERE id = $2 AND revision = $3",
                )
                .bind::<diesel::sql_types::Uuid, _>(provider_id)
                .bind::<diesel::sql_types::Uuid, _>(installation_id)
                .bind::<diesel::sql_types::BigInt, _>(snapshot.revision)
                .execute(&mut conn)
                .map_err(|e| internal_error("Default provider update", e))?;
                if changed == 0 {
                    return Err(conflict_error(
                        CommercialRefusalCode::StaleRevision,
                        "The installation default changed since it was loaded.",
                    ));
                }
            }
            Some(false) if snapshot.default_provider_id == Some(provider_id) => {
                let changed = diesel::sql_query(
                    "UPDATE saas_installations SET default_provider_id = NULL, revision = revision + 1, \
                            updated_at = NOW() WHERE id = $1 AND revision = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(installation_id)
                .bind::<diesel::sql_types::BigInt, _>(snapshot.revision)
                .execute(&mut conn)
                .map_err(|e| internal_error("Default provider clear", e))?;
                if changed == 0 {
                    return Err(conflict_error(
                        CommercialRefusalCode::StaleRevision,
                        "The installation default changed since it was loaded.",
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    })();
    if let Err(e) = apply {
        let _ = diesel::sql_query("ROLLBACK").execute(&mut conn);
        return Err(e);
    }
    diesel::sql_query("COMMIT").execute(&mut conn).map_err(|e| internal_error("COMMIT", e))?;

    let new_revision = current.revision + 1;
    let operation = match validated.status {
        ProviderStatus::Paused => "saas_provider.pause",
        ProviderStatus::Retired => "saas_provider.retire",
        _ => "saas_provider.update",
    };
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        operation,
        installation_id,
        Some(provider_id),
        Some(current.operating_org_id),
        Some(current.commercial_branch_id),
        new_revision,
        Some(&validated.reason),
    );
    record_provider_audit(
        &service,
        &headers,
        Some(current.commercial_branch_id),
        operation,
        Some(provider_id),
        &details,
    );
    let updated_snapshot = load_snapshot(&mut conn, installation_id)?;
    let offers = load_provider_offers(&mut conn, installation_id)?;
    let record = updated_snapshot
        .provider(provider_id)
        .ok_or_else(|| internal_error("Provider reload", "updated provider missing"))?;
    let mut response = serde_json::json!({
        "status": "updated",
        "provider": provider_json(&updated_snapshot, record, &offers),
    });
    if matches!(validated.status, ProviderStatus::Paused | ProviderStatus::Retired) {
        let counts = load_impact_counts(&mut conn, installation_id, provider_id)?;
        response["impact_preview"] = serde_json::to_value(impact_preview(record, validated.status.as_str(), &counts))
            .map_err(|e| internal_error("Impact preview", e))?;
    }
    Ok(Json(response))
}

/// `POST /api/cloud/admin/saas-providers/{provider_id}/transfer` — audited
/// operating-organization transfer, separate from ordinary edits.
pub(crate) async fn transfer_saas_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
    Json(body): Json<TransferSaasProviderBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let current = snapshot.provider(provider_id).cloned().ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    if body.expected_revision != current.revision {
        return Err(stale_provider_response(
            current.revision,
            current,
            Vec::new(),
        ));
    }
    if body.reason.trim().is_empty() {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Transfers require an audit reason.",
        )));
    }
    validate_branch_membership(&snapshot, body.operating_org_id, body.commercial_branch_id)
        .map_err(api_error)?;
    validate_seller_not_upstream(&snapshot, body.operating_org_id, &current.slug)
        .map_err(api_error)?;
    if current.status == ProviderStatus::Active
        && snapshot.providers.iter().any(|p| {
            p.id != provider_id
                && p.operating_org_id == body.operating_org_id
                && p.status == ProviderStatus::Active
        })
    {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::ProviderOrgConflict,
            "The target organization already has an active provider registration.",
        )));
    }
    let updated = diesel::sql_query(
        "UPDATE saas_providers SET operating_org_id = $1, commercial_branch_id = $2, \
                revision = revision + 1, updated_at = NOW() WHERE id = $3 AND revision = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.operating_org_id)
    .bind::<diesel::sql_types::Uuid, _>(body.commercial_branch_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .bind::<diesel::sql_types::BigInt, _>(current.revision)
    .execute(&mut conn)
    .map_err(|e| {
        let text = e.to_string();
        if text.contains("uq_saas_providers_active_operating_org") {
            conflict_error(
                CommercialRefusalCode::ProviderOrgConflict,
                "The target organization already has an active provider registration.",
            )
        } else {
            internal_error("Provider transfer", e)
        }
    })?;
    if updated == 0 {
        return Err(stale_provider_response(
            current.revision,
            current.clone(),
            Vec::new(),
        ));
    }
    let details = serde_json::json!({
        "actor": super::saas_provider_db::actor_email(&headers),
        "operation": "saas_provider.transfer",
        "installation_id": installation_id,
        "provider_id": provider_id,
        "previous_org_id": current.operating_org_id,
        "previous_branch_id": current.commercial_branch_id,
        "operating_org_id": body.operating_org_id,
        "commercial_branch_id": body.commercial_branch_id,
        "revision": current.revision + 1,
        "reason": body.reason.trim(),
    })
    .to_string();
    record_provider_audit(
        &service,
        &headers,
        Some(body.commercial_branch_id),
        "saas_provider.transfer",
        Some(provider_id),
        &details,
    );
    let updated_snapshot = load_snapshot(&mut conn, installation_id)?;
    let offers = load_provider_offers(&mut conn, installation_id)?;
    let record = updated_snapshot
        .provider(provider_id)
        .ok_or_else(|| internal_error("Provider reload", "transferred provider missing"))?;
    Ok(Json(serde_json::json!({
        "status": "transferred",
        "provider": provider_json(&updated_snapshot, record, &offers),
    })))
}

/// `GET /api/cloud/admin/saas-providers/{provider_id}/impact?action=pause|retire`
pub(crate) async fn preview_saas_provider_impact(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let record = snapshot.provider(provider_id).ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    let action = validate_impact_action(params.get("action").map(String::as_str))
        .map_err(api_error)?;
    let counts = load_impact_counts(&mut conn, installation_id, provider_id)?;
    Ok(Json(serde_json::json!({
        "impact_preview": impact_preview(record, &action, &counts),
    })))
}
