//! Provider settings, onboarding readiness and server-resolved app handoffs
//! for the delegated workspace (#4239).

use axum::http::HeaderMap;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::Value;
use uuid::Uuid;

use crate::provider_workspace::authz::require_provider;
use crate::provider_workspace::model::{
    HandoffResolution, HandoffTarget, OnboardingItem, OnboardingReadiness, ProviderError,
    ProviderScope,
};

#[derive(Debug, Clone)]
pub struct ProviderSettings {
    pub provider_org_id: Uuid,
    pub operating_branch_id: Uuid,
    pub timezone: String,
    pub default_currency: String,
    pub lead_policy: String,
    pub consent_required: bool,
    pub pipeline_mapping: Value,
    pub settlement_configured: bool,
    pub domain_verified: bool,
    pub test_checkout_passed: bool,
    pub first_offer_id: Option<Uuid>,
    pub offer_share_slug: Option<String>,
    pub last_sync_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(QueryableByName)]
struct SettingsRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    operating_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    timezone: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    default_currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    lead_policy: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    consent_required: bool,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pipeline_mapping: Value,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    settlement_configured: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    domain_verified: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    test_checkout_passed: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    first_offer_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    offer_share_slug: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_sync_at: Option<chrono::DateTime<chrono::Utc>>,
}

pub fn load_settings(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<Option<ProviderSettings>, ProviderError> {
    let row = diesel::sql_query(
        "SELECT provider_org_id, operating_branch_id, timezone, default_currency, \
                lead_policy, consent_required, pipeline_mapping, settlement_configured, \
                domain_verified, test_checkout_passed, first_offer_id, offer_share_slug, \
                last_sync_at \
           FROM provider_workspace_settings WHERE provider_org_id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .get_result::<SettingsRow>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?;
    if let Some(row) = row {
        return Ok(Some(ProviderSettings {
            provider_org_id: row.provider_org_id,
            operating_branch_id: row.operating_branch_id,
            timezone: row.timezone,
            default_currency: row.default_currency,
            lead_policy: row.lead_policy,
            consent_required: row.consent_required,
            pipeline_mapping: row.pipeline_mapping,
            settlement_configured: row.settlement_configured,
            domain_verified: row.domain_verified,
            test_checkout_passed: row.test_checkout_passed,
            first_offer_id: row.first_offer_id,
            offer_share_slug: row.offer_share_slug,
            last_sync_at: row.last_sync_at,
        }));
    }
    // Fallback to the provider registry (#4224) so a configured partner org
    // has an operating branch even before a dedicated settings row exists.
    let registry = diesel::sql_query(
        "SELECT p.operating_org_id AS provider_org_id, p.commercial_branch_id AS operating_branch_id, \
                (p.settlement_status = 'configured') AS settlement_configured, \
                EXISTS(SELECT 1 FROM saas_provider_domains d \
                        WHERE d.provider_id = p.id AND d.verified_at IS NOT NULL \
                          AND d.revoked_at IS NULL) AS domain_verified \
           FROM saas_providers p \
          WHERE p.operating_org_id = $1 \
            AND p.status IN ('active', 'paused', 'retired') \
          ORDER BY (p.status = 'active') DESC, p.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .get_result::<RegistrySettingsRow>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?;
    Ok(registry.map(|row| ProviderSettings {
        provider_org_id: row.provider_org_id,
        operating_branch_id: row.operating_branch_id,
        timezone: "UTC".to_string(),
        default_currency: "USD".to_string(),
        lead_policy: "activity".to_string(),
        consent_required: true,
        pipeline_mapping: serde_json::json!({}),
        settlement_configured: row.settlement_configured,
        domain_verified: row.domain_verified,
        test_checkout_passed: false,
        first_offer_id: None,
        offer_share_slug: None,
        last_sync_at: None,
    }))
}

#[derive(QueryableByName)]
struct RegistrySettingsRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    operating_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    settlement_configured: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    domain_verified: bool,
}

#[derive(QueryableByName)]
struct OrgSlugRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
}

pub fn load_provider_slug(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<String, ProviderError> {
    diesel::sql_query("SELECT slug FROM organizations WHERE org_id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
        .get_result::<OrgSlugRow>(conn)
        .optional()
        .map_err(|_| ProviderError::Database)?
        .map(|row| row.slug)
        .ok_or_else(|| ProviderError::NotFound("Provider organization not found.".to_string()))
}

fn readiness_link(provider_org_id: Uuid, section: &str) -> String {
    format!("/cloud/provider?provider={provider_org_id}&step={section}")
}

#[must_use]
pub fn build_onboarding_readiness(
    provider_org_id: Uuid,
    provider_slug: &str,
    settings: Option<&ProviderSettings>,
    active_offer_slug: Option<&str>,
    base_url: &str,
    login_origin: Option<&str>,
    last_sync: Option<chrono::DateTime<chrono::Utc>>,
) -> OnboardingReadiness {
    let settlement = settings.is_some_and(|s| s.settlement_configured);
    let offer_published = active_offer_slug.is_some()
        || settings.is_some_and(|s| s.first_offer_id.is_some());
    let pipeline_configured = settings.is_some_and(|s| {
        s.pipeline_mapping
            .as_object()
            .is_some_and(|map| !map.is_empty())
    });
    let domain_verified = settings.is_some_and(|s| s.domain_verified);
    let test_checkout = settings.is_some_and(|s| s.test_checkout_passed);
    let items = vec![
        OnboardingItem {
            key: "settlement",
            ready: settlement,
            link: readiness_link(provider_org_id, "settlement"),
        },
        OnboardingItem {
            key: "first_offer",
            ready: offer_published,
            link: readiness_link(provider_org_id, "products"),
        },
        OnboardingItem {
            key: "sales_pipeline",
            ready: pipeline_configured,
            link: readiness_link(provider_org_id, "xrm-pipeline"),
        },
        OnboardingItem {
            key: "domain_verification",
            ready: domain_verified,
            link: readiness_link(provider_org_id, "domains"),
        },
        OnboardingItem {
            key: "test_checkout",
            ready: test_checkout,
            link: readiness_link(provider_org_id, "test-checkout"),
        },
    ];
    let ready = items.iter().all(|item| item.ready);
    let preview_url = Some(format!(
        "{}/store?provider={provider_slug}",
        base_url.trim_end_matches('/')
    ));
    let login_origin = login_origin
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(base_url);
    let shareable_offer_url = active_offer_slug
        .or_else(|| settings.and_then(|s| s.offer_share_slug.as_deref()))
        .map(|offer| {
            crate::domains::storefront_context::build_share_link(
                login_origin,
                provider_slug,
                Some(offer),
                None,
            )
            .unwrap_or_else(|_| {
                format!(
                    "{}/store?provider={provider_slug}&offer={offer}",
                    base_url.trim_end_matches('/')
                )
            })
        });
    OnboardingReadiness {
        ready,
        items,
        preview_url,
        shareable_offer_url,
        last_successful_sync_at: last_sync,
    }
}

#[must_use]
pub fn resolve_handoff_url(
    target: HandoffTarget,
    provider_org_id: Uuid,
    operating_branch_id: Uuid,
    object_id: Uuid,
    authorized_object: bool,
) -> HandoffResolution {
    resolve_handoff_url_for(
        target,
        provider_org_id,
        operating_branch_id,
        object_id,
        authorized_object,
        None,
    )
}

/// Build the target application deep link. The canonical parameter matches
/// each app's own deep-link contract (product, document/kind, account_id or
/// deal_id) while the provider record id is retained for traceability.
#[must_use]
pub fn resolve_handoff_url_for(
    target: HandoffTarget,
    provider_org_id: Uuid,
    operating_branch_id: Uuid,
    object_id: Uuid,
    authorized_object: bool,
    object_kind: Option<&str>,
) -> HandoffResolution {
    if !authorized_object {
        return HandoffResolution {
            target,
            authorized: false,
            url: None,
            message_key: Some("provider-handoff-blocked".to_string()),
        };
    }
    let kind = object_kind.unwrap_or("").trim().to_ascii_lowercase();
    let url = match target {
        HandoffTarget::Products => format!(
            "/suite/products/products.html?org_id={provider_org_id}&branch_id={operating_branch_id}&product={object_id}&view=catalog"
        ),
        HandoffTarget::Billing => {
            let quote = kind == "quote";
            let document_kind = if quote { "quote" } else { "invoice" };
            let view = if quote { "quotes" } else { "invoices" };
            format!(
                "/suite/billing/billing.html?org_id={provider_org_id}&branch_id={operating_branch_id}&document={object_id}&document_kind={document_kind}&view={view}"
            )
        }
        HandoffTarget::Xrm => {
            let entity_param = if matches!(kind.as_str(), "deal" | "opportunity") {
                "deal_id"
            } else {
                "account_id"
            };
            format!(
                "/suite/xrm/xrm.html?org_id={provider_org_id}&branch_id={operating_branch_id}&record={object_id}&{entity_param}={object_id}"
            )
        }
    };
    HandoffResolution {
        target,
        authorized: true,
        url: Some(url),
        message_key: None,
    }
}

fn object_belongs_to_provider_branch(
    conn: &mut PgConnection,
    table: &'static str,
    object_id: Uuid,
    branch_id: Uuid,
) -> Result<bool, ProviderError> {
    let sql = match table {
        "products" => "SELECT EXISTS(SELECT 1 FROM products WHERE id = $1 AND branch_id = $2) AS present",
        "billing_quotes" => {
            "SELECT EXISTS(SELECT 1 FROM billing_quotes WHERE id = $1 AND branch_id = $2) AS present"
        }
        "billing_invoices" => {
            "SELECT EXISTS(SELECT 1 FROM billing_invoices WHERE id = $1 AND branch_id = $2) AS present"
        }
        "xrm_accounts" => {
            "SELECT EXISTS(SELECT 1 FROM xrm_accounts WHERE id = $1 AND branch_id = $2) AS present"
        }
        "xrm_deals" => {
            "SELECT EXISTS(SELECT 1 FROM xrm_deals WHERE id = $1 AND branch_id = $2) AS present"
        }
        _ => return Err(ProviderError::Database),
    };
    #[derive(QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        present: bool,
    }
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(object_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<ExistsRow>(conn)
        .map(|row| row.present)
        .map_err(|_| ProviderError::Database)
}

/// Resolves a server-side app handoff after reauthorizing the target object in
/// the provider's operating branch.
pub fn resolve_handoff(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    provider_org_id: Uuid,
    target: HandoffTarget,
    object_kind: Option<&str>,
    object_id: Uuid,
) -> Result<HandoffResolution, ProviderError> {
    let authorized = require_provider(conn, headers, provider_org_id, target.required_scope())?;
    let settings = load_settings(conn, provider_org_id)?.ok_or_else(|| {
        ProviderError::Blocked("Provider operating branch is not configured.".to_string())
    })?;
    if !authorized.grant.allows(ProviderScope::WorkspaceRead) {
        return Err(ProviderError::ScopeDenied(ProviderScope::WorkspaceRead));
    }
    let table = match (target, object_kind.unwrap_or("")) {
        (HandoffTarget::Products, _) => "products",
        (HandoffTarget::Billing, "quote") => "billing_quotes",
        (HandoffTarget::Billing, "invoice") => "billing_invoices",
        (HandoffTarget::Xrm, "account") => "xrm_accounts",
        (HandoffTarget::Xrm, "deal" | "opportunity") => "xrm_deals",
        _ => {
            return Ok(HandoffResolution {
                target,
                authorized: false,
                url: None,
                message_key: Some("provider-handoff-blocked".to_string()),
            })
        }
    };
    let belongs = object_belongs_to_provider_branch(
        conn,
        table,
        object_id,
        settings.operating_branch_id,
    )?;
    Ok(resolve_handoff_url_for(
        target,
        provider_org_id,
        settings.operating_branch_id,
        object_id,
        belongs,
        object_kind,
    ))
}
