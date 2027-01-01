use chrono::Utc;
use uuid::Uuid;

use super::authz::authorize_financial_change;
use super::model::{
    detail_permissions, detail_permissions_for_grant, grant_matrix, HandoffTarget, MetricCount,
    ProviderError, ProviderGrant, ProviderRole, ProviderScope,
};
use super::workspaces::{support_overview, support_readiness};
use super::settings::{
    build_onboarding_readiness, resolve_handoff_url, resolve_handoff_url_for, ProviderSettings,
};

fn grant(role: ProviderRole, extra_scopes: Vec<ProviderScope>) -> ProviderGrant {
    ProviderGrant {
        id: Uuid::new_v4(),
        provider_org_id: Uuid::from_u128(10),
        user_id: Some(Uuid::from_u128(1)),
        user_email: "staff@partner.example".to_string(),
        role,
        extra_scopes,
        revoked: false,
    }
}

#[test]
fn grant_matrix_covers_all_five_roles() {
    let roles: Vec<&str> = grant_matrix().into_iter().map(|row| row.role).collect();
    assert_eq!(
        roles,
        vec!["admin", "catalog_editor", "sales", "finance", "support"]
    );
}

#[test]
fn support_sees_health_and_safe_retry_but_cannot_change_prices_or_documents() {
    let support = grant(ProviderRole::Support, Vec::new());
    assert!(support.allows(ProviderScope::WorkspaceRead));
    assert!(support.allows(ProviderScope::SupportRetry));
    assert!(support.allows(ProviderScope::SyncRetry));
    assert!(!support.allows(ProviderScope::ProductsWrite));
    assert!(!support.allows(ProviderScope::BillingWrite));
    assert!(!support.allows(ProviderScope::FinanceWrite));
    assert!(!support.allows(ProviderScope::GrantsManage));
    let perms = detail_permissions(ProviderRole::Support);
    let legacy = grant(ProviderRole::Support, vec![
        ProviderScope::BillingRead,
        ProviderScope::XrmRead,
        ProviderScope::ProductsWrite,
        ProviderScope::FinanceWrite,
    ]);
    assert_eq!(legacy.scopes(), support.scopes());
    assert!(!support.allows(ProviderScope::XrmRead));
    assert!(!perms.contacts && !perms.quotes && !perms.invoices && !perms.audit);
    assert!(!perms.documents && !perms.usage);
    assert!(perms.retry);
}

#[test]
fn sales_can_act_on_quotes_but_cannot_publish_catalog_or_void_finance() {
    let sales = grant(ProviderRole::Sales, Vec::new());
    assert!(sales.allows(ProviderScope::QuotesWrite));
    assert!(sales.allows(ProviderScope::XrmWrite));
    assert!(!sales.allows(ProviderScope::ProductsWrite));
    assert!(!sales.allows(ProviderScope::FinanceWrite));
    assert!(!detail_permissions(ProviderRole::Sales).documents);
}

#[test]
fn catalog_editor_can_publish_offers_only() {
    let editor = grant(ProviderRole::CatalogEditor, Vec::new());
    assert!(editor.allows(ProviderScope::ProductsRead));
    assert!(editor.allows(ProviderScope::ProductsWrite));
    assert!(!editor.allows(ProviderScope::BillingWrite));
    assert!(!editor.allows(ProviderScope::QuotesWrite));
}

#[test]
fn financial_change_requires_dedicated_finance_scope_confirmation_and_reason() {
    let admin = grant(ProviderRole::Admin, Vec::new());
    assert!(authorize_financial_change(&admin, true, true, "approved").is_err());

    let finance = grant(ProviderRole::Finance, Vec::new());
    assert!(authorize_financial_change(&finance, true, true, "approved").is_ok());
    assert!(authorize_financial_change(&finance, false, true, "approved").is_err());
    assert!(authorize_financial_change(&finance, true, false, "approved").is_err());
    assert!(authorize_financial_change(&finance, true, true, "  ").is_err());

    let admin_with_dedicated = grant(ProviderRole::Admin, vec![ProviderScope::FinanceWrite]);
    assert!(authorize_financial_change(&admin_with_dedicated, true, true, "approved").is_ok());
}

#[test]
fn extra_grant_scopes_expand_detail_permissions_and_retry() {
    let catalog = grant(
        ProviderRole::CatalogEditor,
        vec![ProviderScope::BillingRead, ProviderScope::SyncRetry],
    );
    let perms = detail_permissions_for_grant(&catalog);
    assert!(perms.quotes);
    assert!(perms.invoices);
    assert!(perms.retry);
    assert!(!perms.documents);
    assert!(catalog.allows(ProviderScope::SyncRetry));
    assert!(catalog.allows(ProviderScope::BillingRead));

    let revoked = ProviderGrant {
        revoked: true,
        ..catalog
    };
    assert!(!revoked.allows(ProviderScope::SyncRetry));
    let revoked_perms = detail_permissions_for_grant(&revoked);
    assert!(!revoked_perms.quotes);
    assert!(!revoked_perms.retry);
}

#[test]
fn finance_billing_role_cannot_read_customer_documents_or_conversations() {
    let finance = grant(ProviderRole::Finance, Vec::new());
    assert!(finance.allows(ProviderScope::BillingRead));
    assert!(finance.allows(ProviderScope::BillingWrite));
    assert!(finance.allows(ProviderScope::FinanceWrite));
    let perms = detail_permissions(ProviderRole::Finance);
    assert!(perms.invoices);
    assert!(perms.quotes);
    assert!(!perms.documents, "provider finance must not read customer documents");
    let grant_perms = detail_permissions_for_grant(&finance);
    assert!(!grant_perms.documents, "grant-derived detail permissions keep documents denied");
    assert!(!detail_permissions(ProviderRole::Support).documents);
    assert!(!detail_permissions(ProviderRole::Sales).documents);
    let admin = detail_permissions(ProviderRole::Admin);
    assert!(admin.documents, "provider admin keeps oversight copy access");
}

#[test]
fn revoked_grant_loses_all_scopes_immediately() {
    let mut revoked = grant(ProviderRole::Admin, Vec::new());
    revoked.revoked = true;
    assert!(!revoked.allows(ProviderScope::WorkspaceRead));
    assert!(!revoked.allows(ProviderScope::GrantsManage));
}

#[test]
fn revoking_a_grant_takes_effect_on_the_next_permission_check() {
    let mut active = grant(ProviderRole::Admin, Vec::new());
    let before = detail_permissions_for_grant(&active);
    assert!(before.contacts);
    assert!(before.quotes);
    assert!(before.invoices);
    assert!(before.documents);
    assert!(active.allows(ProviderScope::BillingRead));
    active.revoked = true;
    let after = detail_permissions_for_grant(&active);
    assert!(!after.contacts);
    assert!(!after.quotes);
    assert!(!after.invoices);
    assert!(!after.documents);
    assert!(!after.usage);
    assert!(!after.audit);
    assert!(!after.retry);
    assert!(!active.allows(ProviderScope::BillingRead));
    assert!(!active.allows(ProviderScope::WorkspaceRead));
}

#[test]
fn scope_and_forbidden_errors_are_typed() {
    let denied = ProviderError::ScopeDenied(ProviderScope::ProductsWrite);
    assert_eq!(denied.code(), "scope_denied");
    assert_eq!(denied.status(), axum::http::StatusCode::FORBIDDEN);
    assert!(denied.message().contains("products_write"));
    let blocked = ProviderError::Blocked("outside operating branch".to_string());
    assert_eq!(blocked.code(), "destination_blocked");
}

#[test]
fn handoff_resolves_exact_suite_target_and_blocks_foreign_objects() {
    let ok = resolve_handoff_url(
        HandoffTarget::Billing,
        Uuid::from_u128(10),
        Uuid::from_u128(11),
        Uuid::from_u128(40),
        true,
    );
    assert!(ok.authorized);
    let url = ok.url.unwrap_or_default();
    assert!(url.starts_with("/suite/billing/billing.html?"));
    assert!(url.contains("branch_id=00000000-0000-0000-0000-00000000000b"));
    assert!(url.contains("document=00000000-0000-0000-0000-000000000028"));

    let blocked = resolve_handoff_url(
        HandoffTarget::Xrm,
        Uuid::from_u128(10),
        Uuid::from_u128(11),
        Uuid::from_u128(41),
        false,
    );
    assert!(!blocked.authorized);
    assert!(blocked.url.is_none());
    assert_eq!(
        blocked.message_key.as_deref(),
        Some("provider-handoff-blocked")
    );
}

#[test]
fn onboarding_lists_missing_steps_and_shareable_offer_url() {
    let settings = ProviderSettings {
        provider_org_id: Uuid::from_u128(10),
        operating_branch_id: Uuid::from_u128(11),
        timezone: "UTC".to_string(),
        default_currency: "USD".to_string(),
        lead_policy: "activity".to_string(),
        consent_required: true,
        pipeline_mapping: serde_json::json!({ "quote": "qualification", "won": "won" }),
        settlement_configured: false,
        domain_verified: true,
        test_checkout_passed: false,
        first_offer_id: Some(Uuid::from_u128(50)),
        offer_share_slug: Some("starter".to_string()),
        last_sync_at: Some(Utc::now()),
    };
    let readiness = build_onboarding_readiness(
        Uuid::from_u128(10),
        "partner-a",
        Some(&settings),
        Some("starter"),
        "https://cloud.example",
        None,
        settings.last_sync_at,
    );
    assert!(!readiness.ready);
    let settlement = readiness
        .items
        .iter()
        .find(|item| item.key == "settlement")
        .expect("settlement item");
    assert!(!settlement.ready);
    assert!(settlement.link.contains("step=settlement"));
    let pipeline = readiness
        .items
        .iter()
        .find(|item| item.key == "sales_pipeline")
        .expect("pipeline item");
    assert!(pipeline.ready);
    assert_eq!(
        readiness.shareable_offer_url.as_deref(),
        Some("https://cloud.example/signup?provider=partner-a&offer=starter")
    );
    assert!(readiness.last_successful_sync_at.is_some());
}

#[test]
fn unavailable_metric_is_distinct_from_zero() {
    let zero = MetricCount::available(0);
    let unavailable = MetricCount::unavailable("payments_unavailable");
    assert_eq!(zero.value, Some(0));
    assert!(zero.unavailable_reason.is_none());
    assert!(unavailable.value.is_none());
    assert_eq!(
        unavailable.unavailable_reason.as_deref(),
        Some("payments_unavailable")
    );
}


#[test]
fn support_workspace_summaries_expose_health_without_commercial_counts_or_setup_links() {
    let provider = Uuid::from_u128(10);
    let overview = support_overview(
        provider, 30, "UTC", "USD", MetricCount::available(2),
    );
    assert_eq!(overview["service_health"]["open_exceptions"], 2);
    assert_eq!(overview["cards"]["quotes_awaiting_follow_up"]["value"], serde_json::Value::Null);
    assert_eq!(overview["cards"]["failed_payments"]["unavailable_reason"], "restricted_for_role");
    assert!(overview.get("filter_urls").is_none());

    let readiness = support_readiness(provider, Some(Utc::now()));
    assert!(readiness.get("provider_slug").is_none());
    assert!(readiness["readiness"].get("shareable_offer_url").is_none());
    assert!(readiness["readiness"].get("preview_url").is_none());
    assert!(readiness["readiness"]["items"].as_array().unwrap().is_empty());
}

#[test]
fn handoff_urls_carry_each_target_apps_canonical_deep_link_parameter() {
    let provider = Uuid::from_u128(10);
    let branch = Uuid::from_u128(11);
    let object = Uuid::from_u128(40);

    let xrm_account = resolve_handoff_url_for(
        HandoffTarget::Xrm,
        provider,
        branch,
        object,
        true,
        Some("account"),
    );
    let account_url = xrm_account.url.unwrap_or_default();
    assert!(account_url.contains(&format!("account_id={object}")));
    assert!(!account_url.contains("deal_id="));

    let xrm_deal = resolve_handoff_url_for(
        HandoffTarget::Xrm,
        provider,
        branch,
        object,
        true,
        Some("opportunity"),
    );
    let deal_url = xrm_deal.url.unwrap_or_default();
    assert!(deal_url.contains(&format!("deal_id={object}")));
    assert!(!deal_url.contains("account_id="));

    let quote = resolve_handoff_url_for(
        HandoffTarget::Billing,
        provider,
        branch,
        object,
        true,
        Some("quote"),
    );
    let quote_url = quote.url.unwrap_or_default();
    assert!(quote_url.contains(&format!("document={object}")));
    assert!(quote_url.contains("document_kind=quote"));
    assert!(quote_url.contains("view=quotes"));

    let invoice = resolve_handoff_url_for(
        HandoffTarget::Billing,
        provider,
        branch,
        object,
        true,
        Some("invoice"),
    );
    let invoice_url = invoice.url.unwrap_or_default();
    assert!(invoice_url.contains("document_kind=invoice"));
    assert!(invoice_url.contains("view=invoices"));

    let product = resolve_handoff_url_for(
        HandoffTarget::Products,
        provider,
        branch,
        object,
        true,
        Some("product"),
    );
    let product_url = product.url.unwrap_or_default();
    assert!(product_url.contains(&format!("product={object}")));
    assert!(product_url.contains("view=catalog"));
}


#[test]
fn provider_ai_offer_pack_and_usage_endpoints_are_scoped_and_registered() {
    let routes = include_str!("routes.rs");
    for route in [
        "/api/cloud/provider/workspaces/:provider_org_id/ai/offers",
        "/api/cloud/provider/workspaces/:provider_org_id/ai/packs",
        "/api/cloud/provider/workspaces/:provider_org_id/ai/usage",
    ] {
        assert!(routes.contains(route), "provider AI route missing: {route}");
    }
    assert!(
        routes.contains("get(list_provider_ai_offers).post(publish_provider_ai_offer)"),
        "AI offers are readable and publishable through the provider workspace"
    );
    assert!(
        routes.contains("post(publish_provider_ai_pack)"),
        "AI credit packs publish through the provider workspace"
    );
    assert!(
        routes.contains("get(get_provider_ai_usage)"),
        "provider AI usage summary is read-only"
    );

    let handlers = include_str!("ai.rs");
    assert_eq!(handlers.matches("ProviderScope::ProductsRead").count(), 1);
    assert_eq!(handlers.matches("ProviderScope::ProductsWrite").count(), 2);
    assert_eq!(handlers.matches("ProviderScope::BillingRead").count(), 1);
    assert!(handlers.contains("require_provider("), "provider grant authorization precedes every operation");
    assert!(handlers.contains("operating_branch(&mut conn, provider_org_id)"), "offer branch comes from provider settings");
    assert!(handlers.contains("\"ai_offer_revision_publish\""), "offer publish is audited");
    assert!(handlers.contains("\"ai_credit_pack_publish\""), "pack publish is audited");
    assert!(handlers.contains("provider_usage_summary(service.pool(), provider_org_id, period_start, period_end)"),
        "provider usage uses the seller-scoped currency summary");
    assert!(!handlers.contains("handle_list_public_offers"),
        "provider handlers never reuse the anonymous public offer list");
    assert!(!handlers.contains("prompt"), "provider AI summary never references prompt content");
}
