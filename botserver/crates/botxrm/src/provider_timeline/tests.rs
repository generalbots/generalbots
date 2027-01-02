use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use super::auth::{base_scopes, scopes_for, Grant, Scope};
use super::summary::{
    amounts_json, counts_json, dedupe_by_source, resolve_links, sync_health_json,
    LinkPermissions, TimelineEventView,
};

fn ts(seconds: i64) -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp(seconds, 0).unwrap_or_else(Utc::now)
}

fn event(id: u128, source_id: &str, kind: &str, amount: Option<f64>, status: &str) -> TimelineEventView {
    TimelineEventView {
        id: Uuid::from_u128(id),
        source_event_id: source_id.to_string(),
        source: "test".to_string(),
        kind: kind.to_string(),
        customer_org_id: Uuid::from_u128(500),
        customer_name: "Buyer Co".to_string(),
        customer_email: "buyer@example.test".to_string(),
        quote_id: None,
        invoice_id: None,
        order_id: None,
        offer_revision: Some("r1".to_string()),
        amount,
        currency: Some("USD".to_string()),
        owner_id: Some(Uuid::from_u128(9)),
        owner_email: Some("seller@example.test".to_string()),
        occurred_at: ts(1_700_000_000 + id as i64),
        status: status.to_string(),
        last_error: None,
        processed_at: None,
        purchase_intent_key: Some("intent:1".to_string()),
    }
}

#[test]
fn role_scopes_and_revoked_grants_are_isolated() {
    let sales = scopes_for("sales", &json!([]));
    assert!(sales.contains(&Scope::BillingRead));
    assert!(!sales.contains(&Scope::SupportRetry));
    let finance = scopes_for("finance", &json!([]));
    assert!(finance.contains(&Scope::BillingRead));
    assert!(finance.contains(&Scope::CustomersSearch));
    assert!(!finance.contains(&Scope::SupportRetry));
    assert!(!finance.contains(&Scope::SyncRetry));
    let support = scopes_for("support", &json!([]));
    assert!(support.contains(&Scope::SupportRetry));
    assert!(support.contains(&Scope::SyncRetry));
    let extended = scopes_for("sales", &json!(["sync_retry"]));
    assert!(extended.contains(&Scope::SyncRetry));
    assert!(base_scopes("unknown_role").is_empty());
    assert!(scopes_for("unknown_role", &json!(["billing_read"])).contains(&Scope::BillingRead));
}

#[test]
fn deep_links_resolve_same_origin_and_omit_denied_targets() {
    let provider = Uuid::from_u128(100);
    let quote = Uuid::from_u128(200);
    let invoice = Uuid::from_u128(201);
    let branch = Uuid::from_u128(300);
    let grant = Grant {
        provider_org_id: provider,
        provider_name: "Seller".to_string(),
        provider_slug: "seller org/x".to_string(),
        role: "sales".to_string(),
        scopes: scopes_for("sales", &json!([])),
        operating_branch_id: Some(branch),
        default_currency: Some("USD".to_string()),
        timezone: Some("UTC".to_string()),
    };
    let links = resolve_links("seller org/x", provider, Some(quote), Some(invoice), Some(branch), LinkPermissions::for_grant(&grant));
    let quote_url = links.get("quote").and_then(Value::as_str).unwrap_or("");
    let invoice_url = links.get("invoice").and_then(Value::as_str).unwrap_or("");
    let service_url = links.get("service").and_then(Value::as_str).unwrap_or("");
    assert!(quote_url.starts_with("/suite/billing/billing.html?org=seller%20org%2Fx&org_id="));
    assert!(quote_url.contains(&format!("&branch_id={branch}&document={quote}&document_kind=quote&view=quotes")));
    assert!(invoice_url.contains(&format!("&branch_id={branch}&document={invoice}&document_kind=invoice&view=invoices")));
    assert!(service_url.contains(&format!("&branch_id={branch}&view=accounts")));
    let restricted = resolve_links(
        "seller",
        provider,
        Some(quote),
        Some(invoice),
        Some(branch),
        LinkPermissions { quote: false, invoice: false, service: true },
    );
    assert!(restricted.get("quote").is_some_and(Value::is_null));
    assert!(restricted.get("invoice").is_some_and(Value::is_null));
    assert!(restricted.get("service").and_then(Value::as_str).is_some());
    let no_branch = resolve_links(
        "seller",
        provider,
        Some(quote),
        Some(invoice),
        None,
        LinkPermissions { quote: true, invoice: true, service: true },
    );
    for key in ["quote", "invoice", "service"] {
        assert!(no_branch.get(key).is_some_and(Value::is_null));
    }
    let retry = include_str!("mod.rs");
    assert!(retry.contains("grant.operating_branch_id"));
    assert!(retry.contains("branch_id,"));
}

#[test]
fn dedupe_counts_and_revenue_never_double_count_replays() {
    let mut events = vec![
        event(1, "signup:1", "signup", None, "processed"),
        event(2, "quote:req", "quote_requested", None, "processed"),
        event(3, "quote:acc", "quote_accepted", None, "processed"),
        event(4, "quote:dec", "quote_declined", None, "processed"),
        event(5, "paid:1", "payment_settled", Some(100.0), "processed"),
        event(6, "renew:1", "renewal_charged", Some(100.0), "processed"),
        event(7, "refund:1", "refunded", Some(-20.0), "processed"),
    ];
    let duplicate = event(8, "paid:1", "payment_settled", Some(100.0), "processed");
    events.push(duplicate);
    let unique = dedupe_by_source(events);
    assert_eq!(unique.len(), 7);
    let counts = counts_json(&unique);
    assert_eq!(counts.get("total").and_then(Value::as_i64), Some(7));
    assert_eq!(counts.get("signup").and_then(Value::as_i64), Some(1));
    assert_eq!(counts.get("quotes").and_then(Value::as_i64), Some(3));
    assert_eq!(counts.get("quote_requested").and_then(Value::as_i64), Some(1));
    assert_eq!(counts.get("quote_accepted").and_then(Value::as_i64), Some(1));
    assert_eq!(counts.get("quote_declined").and_then(Value::as_i64), Some(1));
    assert_eq!(counts.get("invoices").and_then(Value::as_i64), Some(1));
    assert_eq!(counts.get("renewals").and_then(Value::as_i64), Some(1));
    assert_eq!(counts.get("refunds").and_then(Value::as_i64), Some(1));
    let amounts = amounts_json(&unique, "USD");
    let usd = amounts.get("USD").cloned().unwrap_or(Value::Null);
    assert_eq!(usd.get("new_business").and_then(Value::as_f64), Some(100.0));
    assert_eq!(usd.get("renewal").and_then(Value::as_f64), Some(100.0));
    assert_eq!(usd.get("refunded").and_then(Value::as_f64), Some(20.0));
    assert_eq!(usd.get("net").and_then(Value::as_f64), Some(80.0));
}

#[test]
fn sync_health_surfaces_pending_and_failed_projection() {
    let events = vec![
        event(1, "a", "signup", None, "processed"),
        event(2, "b", "payment_settled", Some(10.0), "pending"),
        event(3, "c", "payment_settled", Some(10.0), "failed"),
        event(4, "d", "quote_requested", None, "review"),
    ];
    let health = sync_health_json(&events);
    assert_eq!(health.get("pending").and_then(Value::as_i64), Some(1));
    assert_eq!(health.get("failed").and_then(Value::as_i64), Some(1));
    assert_eq!(health.get("review").and_then(Value::as_i64), Some(1));
    assert_eq!(health.get("processed").and_then(Value::as_i64), Some(1));
}

#[test]
fn xrm_routes_and_ui_use_the_owned_provider_timeline_contract() {
    let routes = include_str!("../routes.rs");
    assert!(routes.contains("/api/xrm/provider-timeline"));
    assert!(routes.contains("/api/xrm/provider-timeline/retry"));
    assert!(routes.contains("/api/xrm/accounts/:id/saas-activity"));
    let ui = include_str!("../../../../../botui/ui/suite/xrm/xrm-provider-timeline.js");
    let panel = include_str!("../../../../../botui/ui/suite/xrm/xrm-provider-panel.js");
    assert!(ui.contains("/api/xrm/provider-timeline"));
    assert!(ui.contains("xrm-provider-timeline"));
    assert!(panel.contains("/api/xrm/provider-timeline"));
    assert!(panel.contains("xrm-provider-switcher"));
    assert!(panel.contains("xrm-provider-customer"));
    assert!(panel.contains("xrm-provider-retry"));
    assert!(panel.contains("xrm-provider-empty"));
    assert!(!ui.contains("innerHTML"));
    assert!(!panel.contains("innerHTML"));
}

#[test]
#[ignore = "requires XRM_TEST_DATABASE_URL and PostgreSQL temporary tables"]
fn provider_timeline_isolates_events_customers_and_reviews() -> Result<(), Box<dyn std::error::Error>> {
    use diesel::connection::SimpleConnection;
    use diesel::prelude::*;
    use diesel::sql_types::Uuid as SqlUuid;

    let url = std::env::var("XRM_TEST_DATABASE_URL")?;
    let conn = &mut PgConnection::establish(&url)?;
    conn.batch_execute(
        "CREATE TEMP TABLE provider_commercial_events
             (LIKE public.provider_commercial_events INCLUDING DEFAULTS);
         CREATE TEMP TABLE provider_commercial_links
             (LIKE public.provider_commercial_links INCLUDING DEFAULTS);
         CREATE TEMP TABLE provider_review_items
             (LIKE public.provider_review_items INCLUDING DEFAULTS);",
    )?;
    let seller = Uuid::new_v4();
    let branch = Uuid::new_v4();
    let buyer = Uuid::new_v4();
    for (org, location, customer) in [
        (seller, branch, buyer),
        (seller, branch, Uuid::new_v4()),
        (seller, Uuid::new_v4(), Uuid::new_v4()),
        (Uuid::new_v4(), branch, Uuid::new_v4()),
    ] {
        for statement in [
            "INSERT INTO pg_temp.provider_commercial_events
             (provider_org_id, provider_branch_id, customer_org_id, customer_relationship_id,
              source_event_id, source, event_kind, occurred_at)
             VALUES ($1,$2,$3,gen_random_uuid(),gen_random_uuid()::text,'billing','paid',NOW())",
            "INSERT INTO pg_temp.provider_commercial_links
             (provider_org_id,provider_branch_id,customer_org_id,relationship_key,link_kind,entity_id)
             VALUES ($1,$2,$3,'customer:' || $3::text,'account',$3)",
            "INSERT INTO pg_temp.provider_review_items
             (provider_org_id,provider_branch_id,customer_org_id,kind,summary)
             VALUES ($1,$2,$3,'test','same')",
        ] {
            diesel::sql_query(statement)
                .bind::<SqlUuid, _>(org)
                .bind::<SqlUuid, _>(location)
                .bind::<SqlUuid, _>(customer)
                .execute(conn)?;
        }
    }
    let grant = Grant {
        provider_org_id: seller,
        provider_name: "Seller".to_string(),
        provider_slug: "seller".to_string(),
        role: "sales".to_string(),
        scopes: scopes_for("sales", &json!([])),
        operating_branch_id: Some(branch),
        default_currency: Some("USD".to_string()),
        timezone: Some("UTC".to_string()),
    };
    let grants = [grant];
    let overview = super::query::build_response(conn, &grants, Some(seller), None, None, None)
        .map_err(|_| "provider overview failed")?;
    assert_eq!(overview["customers"].as_array().ok_or("expected customers")?.len(), 2);
    let result = super::query::build_response(
        conn, &grants, Some(seller), Some(buyer), None, Some(buyer),
    )
        .map_err(|_| "timeline query failed")?;
    for key in ["customers", "timeline", "review_items"] {
        let rows = result[key].as_array().ok_or("expected rows")?;
        assert_eq!(rows.len(), 1, "{key}");
        assert_eq!(rows[0]["customer_org_id"], json!(buyer), "{key}");
    }
    Ok(())
}
