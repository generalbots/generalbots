use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use super::commercial_events::{outbox_dedupe_key, CommercialEventKind};
use super::commercial_rules::{
    can_enroll_campaign, contact_identity_key, decide_exact_win, match_contact,
    plan_projection, resolve_deep_links, ContactCandidate, ContactMatch, ExactWinDecision,
    ProjectionAction, ProjectionContext, ProjectionEvent, ProjectionSettings,
    TimelineLinkPermissions,
};

fn event(kind: CommercialEventKind) -> ProjectionEvent {
    ProjectionEvent {
        event_id: Uuid::new_v4(),
        source_event_id: format!("{}:1", kind.as_str()),
        provider_org_id: Uuid::from_u128(10),
        customer_org_id: Uuid::from_u128(20),
        customer_branch_id: Some(Uuid::from_u128(21)),
        kind,
        payload: json!({ "plan": "free" }),
        purchase_intent_key: None,
        stable_identity: Some("dir-user-1".to_string()),
        customer_name: "Ada Customer".to_string(),
        customer_email: "shared@example.com".to_string(),
        quote_id: None,
        invoice_id: None,
        order_id: None,
        offer_revision: None,
        amount: None,
        currency: None,
        requirements: json!(["approved requirement"]),
        consent_email: false,
        consent_whatsapp: false,
        verified_email: true,
        responsible_owner_id: Some(Uuid::from_u128(30)),
        occurred_at: Utc::now(),
    }
}

fn settings() -> ProjectionSettings {
    ProjectionSettings {
        operating_branch_id: Some(Uuid::from_u128(11)),
        lead_policy_creates_lead: false,
        pipeline_mapping_configured: true,
        stage_quote: Some("qualification".to_string()),
        stage_won: Some("won".to_string()),
        stage_lost: Some("lost".to_string()),
        consent_required: true,
    }
}

fn ctx() -> ProjectionContext {
    ProjectionContext::default()
}

#[test]
fn outbox_dedupe_key_scopes_source_event_by_provider() {
    let a = outbox_dedupe_key(Uuid::from_u128(1), "invoice_paid:1");
    let b = outbox_dedupe_key(Uuid::from_u128(2), "invoice_paid:1");
    assert_ne!(a, b);
    assert_eq!(a, "00000000-0000-0000-0000-000000000001:invoice_paid:1");
}

#[test]
fn verified_free_signup_adds_activity_unless_policy_creates_lead() {
    let ev = event(CommercialEventKind::Signup);
    let actions = plan_projection(&ev, &ctx(), &settings());
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::AddActivity { subject, .. } if subject.as_str() == "Verified free signup"
    )));
    assert!(!actions
        .iter()
        .any(|action| matches!(action, ProjectionAction::CreateOpportunity { .. })));

    let mut lead_settings = settings();
    lead_settings.lead_policy_creates_lead = true;
    let actions = plan_projection(&ev, &ctx(), &lead_settings);
    assert!(actions
        .iter()
        .any(|action| matches!(action, ProjectionAction::CreateOpportunity { .. })));
    assert!(!actions
        .iter()
        .any(|action| matches!(action, ProjectionAction::AddActivity { .. })));
}

#[test]
fn quote_request_creates_one_actionable_opportunity_and_replay_is_idempotent() {
    let mut ev = event(CommercialEventKind::QuoteRequested);
    ev.quote_id = Some(Uuid::from_u128(40));
    ev.purchase_intent_key = Some("quote:40".to_string());
    ev.amount = Some(1200.0);
    ev.currency = Some("USD".to_string());
    let actions = plan_projection(&ev, &ctx(), &settings());
    let opportunities: Vec<_> = actions
        .iter()
        .filter(|action| matches!(action, ProjectionAction::CreateOpportunity { .. }))
        .collect();
    assert_eq!(opportunities.len(), 1);
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::CreateOpportunity { stage, .. } if stage.as_str() == "qualification"
    )));

    let replay_ctx = ProjectionContext {
        purchase_opportunity_id: Some(Uuid::from_u128(50)),
        ..ProjectionContext::default()
    };
    let replay = plan_projection(&ev, &replay_ctx, &settings());
    assert!(!replay
        .iter()
        .any(|action| matches!(action, ProjectionAction::CreateOpportunity { .. })));
}

#[test]
fn shared_mailbox_contacts_stay_distinct_by_stable_identity() {
    let existing = ContactCandidate {
        contact_id: Uuid::from_u128(60),
        stable_identity: Some("dir-user-a".to_string()),
        email: Some("shared@example.com".to_string()),
    };
    assert_eq!(
        match_contact(&[existing.clone()], Some("dir-user-a"), "shared@example.com"),
        ContactMatch::Matched(existing.contact_id)
    );
    assert_eq!(
        match_contact(&[existing.clone()], Some("dir-user-b"), "shared@example.com"),
        ContactMatch::NeedsReview {
            candidate_id: existing.contact_id,
            reason: "same mailbox as an existing lead; stable identity differs".to_string(),
        }
    );
    assert_eq!(
        match_contact(&[existing.clone()], Some("dir-user-c"), "other@example.com"),
        ContactMatch::NewDistinct
    );
    assert!(matches!(
        match_contact(&[existing], None, "SHARED@example.com"),
        ContactMatch::NeedsReview { .. }
    ));
}

#[test]
fn unverified_contact_identity_key_is_scoped_to_source_event() {
    let mut first = event(CommercialEventKind::Signup);
    first.stable_identity = None;
    first.source_event_id = "signup:a".to_string();
    let mut second = first.clone();
    second.source_event_id = "signup:b".to_string();
    assert_ne!(contact_identity_key(&first), contact_identity_key(&second));
}

#[test]
fn settled_purchase_wins_only_exact_purchase_intent_opportunity() {
    let mut ev = event(CommercialEventKind::PaymentSettled);
    ev.purchase_intent_key = Some("purchase:invoice-1".to_string());
    ev.invoice_id = Some(Uuid::from_u128(70));
    let opp_id = Uuid::from_u128(80);
    let context = ProjectionContext {
        purchase_opportunity_id: Some(opp_id),
        ..ProjectionContext::default()
    };
    let actions = plan_projection(&ev, &context, &settings());
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::WinExactOpportunity { opportunity_id, .. } if *opportunity_id == opp_id
    )));

    assert_eq!(
        decide_exact_win(
            Some(opp_id),
            Some("purchase:invoice-1"),
            Some("purchase:invoice-1"),
            false,
            Some("qualification"),
            false,
            None,
            Some(Uuid::from_u128(30)),
        ),
        ExactWinDecision::Win(opp_id)
    );
    assert_eq!(
        decide_exact_win(
            Some(opp_id),
            Some("purchase:invoice-1"),
            Some("purchase:invoice-other"),
            false,
            Some("qualification"),
            false,
            None,
            None,
        ),
        ExactWinDecision::Mismatch
    );
    assert_eq!(
        decide_exact_win(
            Some(opp_id),
            Some("purchase:invoice-1"),
            Some("purchase:invoice-1"),
            true,
            Some("won"),
            false,
            None,
            None,
        ),
        ExactWinDecision::AlreadyWon
    );
}

#[test]
fn renewal_adds_activity_and_never_creates_or_wins_pipeline() {
    let mut ev = event(CommercialEventKind::RenewalCharged);
    ev.invoice_id = Some(Uuid::from_u128(90));
    ev.purchase_intent_key = Some("purchase:invoice-1".to_string());
    ev.amount = Some(99.0);
    ev.currency = Some("USD".to_string());
    let context = ProjectionContext {
        purchase_opportunity_id: Some(Uuid::from_u128(80)),
        opportunity_won: Some(true),
        ..ProjectionContext::default()
    };
    let actions = plan_projection(&ev, &context, &settings());
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::AddActivity { subject, .. } if subject.as_str() == "Renewal charged"
    )));
    assert!(!actions.iter().any(|action| matches!(
        action,
        ProjectionAction::CreateOpportunity { .. }
            | ProjectionAction::WinExactOpportunity { .. }
    )));
}

#[test]
fn settled_purchase_wins_new_open_opportunity_with_won_false() {
    let mut ev = event(CommercialEventKind::PaymentSettled);
    ev.purchase_intent_key = Some("purchase:invoice-1".to_string());
    ev.invoice_id = Some(Uuid::from_u128(70));
    let opp_id = Uuid::from_u128(80);
    let context = ProjectionContext {
        purchase_opportunity_id: Some(opp_id),
        opportunity_stage: Some("qualification".to_string()),
        opportunity_won: Some(false),
        ..ProjectionContext::default()
    };
    let actions = plan_projection(&ev, &context, &settings());
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::WinExactOpportunity { opportunity_id, .. } if *opportunity_id == opp_id
    )));
    assert!(!actions
        .iter()
        .any(|action| matches!(action, ProjectionAction::ProtectManualState { .. })));
}

#[test]
fn quote_acceptance_updates_open_opportunity_with_won_false() {
    let mut ev = event(CommercialEventKind::QuoteAccepted);
    ev.quote_id = Some(Uuid::from_u128(40));
    let opp_id = Uuid::from_u128(80);
    let context = ProjectionContext {
        purchase_opportunity_id: Some(opp_id),
        opportunity_stage: Some("qualification".to_string()),
        opportunity_won: Some(false),
        ..ProjectionContext::default()
    };
    let actions = plan_projection(&ev, &context, &settings());
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::UpdateOpportunityStage { opportunity_id, .. } if *opportunity_id == opp_id
    )));
    assert!(!actions
        .iter()
        .any(|action| matches!(action, ProjectionAction::ProtectManualState { .. })));
}

#[test]
fn manual_owner_and_lost_status_are_protected_from_blind_replay() {
    let mut ev = event(CommercialEventKind::QuoteDeclined);
    ev.quote_id = Some(Uuid::from_u128(40));
    let opp_id = Uuid::from_u128(80);
    let context = ProjectionContext {
        purchase_opportunity_id: Some(opp_id),
        opportunity_stage: Some("lost".to_string()),
        opportunity_owner_id: Some(Uuid::from_u128(99)),
        ..ProjectionContext::default()
    };
    let actions = plan_projection(&ev, &context, &settings());
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::ProtectManualState { opportunity_id, .. } if *opportunity_id == opp_id
    )));
    assert!(!actions
        .iter()
        .any(|action| matches!(action, ProjectionAction::UpdateOpportunityStage { .. })));
}

#[test]
fn missing_pipeline_mapping_creates_visible_review_item() {
    let mut broken = settings();
    broken.pipeline_mapping_configured = false;
    let actions = plan_projection(&event(CommercialEventKind::QuoteRequested), &ctx(), &broken);
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::CreateReviewItem { kind, .. } if kind.as_str() == "missing_pipeline_mapping"
    )));
}

#[test]
fn consent_is_required_before_campaign_enrollment() {
    assert!(!can_enroll_campaign(false, false));
    assert!(can_enroll_campaign(true, false));
    assert!(can_enroll_campaign(false, true));
}

#[test]
fn deep_links_respect_permissions_and_stay_in_suite_org() {
    let links = resolve_deep_links(
        "/suite",
        "partner-a",
        Uuid::from_u128(10),
        Some(Uuid::from_u128(40)),
        Some(Uuid::from_u128(41)),
        Some(Uuid::from_u128(11)),
        TimelineLinkPermissions {
            quote: true,
            invoice: false,
            service: true,
        },
    );
    let quote = links.quote.unwrap_or_default();
    assert!(quote.contains("/suite/billing/billing.html?"));
    assert!(quote.contains("org=partner-a"));
    let organization_id = Uuid::from_u128(10);
    let branch = Uuid::from_u128(11);
    assert!(quote.contains(&format!("org_id={organization_id}")));
    assert!(quote.contains(&format!("branch_id={branch}")));
    assert!(quote.contains("document_kind=quote"));
    assert!(quote.contains("view=quotes"));
    assert!(links.invoice.is_none());
    let service = links.service.unwrap_or_default();
    assert!(service.contains("/suite/xrm/xrm.html?"));
    assert!(service.contains("view=accounts"));
}

#[test]
fn timeline_producers_and_operating_branch_scope_have_regressions() {
    let billing_api = include_str!("../api/billing_api.rs");
    assert!(billing_api.contains("RETURNING branch_id, last_invoice_id, customer_name, customer_email"));
    assert!(billing_api.contains("record_subscription_ended("));
    let provider_billing = include_str!("../provider_workspace/billing.rs");
    assert!(provider_billing.contains("record_order_cancelled_for_invoice("));
    let commercial_events = include_str!("commercial_events.rs");
    assert!(commercial_events.contains("event_kind = 'order_created'"));
    assert!(commercial_events.contains("'order_cancelled'"));
    let projection = include_str!("commercial_projection.rs");
    assert!(projection.contains("provider_branch_id = COALESCE(provider_branch_id, $4)"));
    assert!(projection.contains("provider_branch_id IS NOT DISTINCT FROM $3"));
    let customers = include_str!("../provider_workspace/customers.rs");
    assert!(customers.contains("AND provider_branch_id = $3"));
    assert!(customers.contains("provider_review_pending("));
    assert!(customers.contains("settings.operating_branch_id,"));
    assert!(customers.contains("provider_branch_id = $3) AS pending"));
    assert!(customers.contains("SET status = 'resolved', resolved_at = NOW()"));
    let xrm_retry = include_str!("../../../botxrm/src/provider_timeline/mod.rs");
    assert!(xrm_retry.contains("grant.operating_branch_id"));
    assert!(xrm_retry.contains("branch_id,"));
}

#[test]
fn provisioning_events_add_activity_and_failure_review_item() {
    let started = plan_projection(
        &event(CommercialEventKind::ProvisioningStarted),
        &ctx(),
        &settings(),
    );
    assert!(started.iter().any(|action| matches!(
        action,
        ProjectionAction::AddActivity { subject, .. } if subject.as_str() == "Provisioning started"
    )));

    let failed = plan_projection(
        &event(CommercialEventKind::ProvisioningFailed),
        &ctx(),
        &settings(),
    );
    assert!(failed.iter().any(|action| matches!(
        action,
        ProjectionAction::AddActivity { subject, .. } if subject.as_str() == "Provisioning failed"
    )));
    assert!(failed.iter().any(|action| matches!(
        action,
        ProjectionAction::CreateReviewItem { kind, .. } if kind.as_str() == "provisioning_exception"
    )));
}

#[test]
fn cancelled_order_adds_dated_activity_and_marks_its_opportunity_lost() {
    let opp_id = Uuid::from_u128(80);
    let context = ProjectionContext {
        purchase_opportunity_id: Some(opp_id),
        opportunity_stage: Some("qualification".to_string()),
        ..ProjectionContext::default()
    };
    let actions = plan_projection(
        &event(CommercialEventKind::OrderCancelled),
        &context,
        &settings(),
    );
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::AddActivity { subject, .. } if subject.as_str() == "Order cancelled"
    )));
    assert!(actions.iter().any(|action| matches!(
        action,
        ProjectionAction::UpdateOpportunityStage { opportunity_id, stage }
            if *opportunity_id == opp_id && stage.as_str() == "lost"
    )));
}
