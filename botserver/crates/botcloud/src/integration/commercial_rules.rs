//! Pure seller-side commercial projection and timeline rules (#4238).
//!
//! Everything in this module is deterministic and side-effect free so the
//! projection worker, the XRM review surfaces and the regression tests share
//! the exact same decisions. Durable writes live in
//! [`super::commercial_projection`].

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use super::commercial_events::CommercialEventKind;

/// A commercial event as read from the durable outbox.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionEvent {
    pub event_id: Uuid,
    pub source_event_id: String,
    pub provider_org_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
    pub kind: CommercialEventKind,
    pub payload: serde_json::Value,
    pub purchase_intent_key: Option<String>,
    pub stable_identity: Option<String>,
    pub customer_name: String,
    pub customer_email: String,
    pub quote_id: Option<Uuid>,
    pub invoice_id: Option<Uuid>,
    pub order_id: Option<Uuid>,
    pub offer_revision: Option<String>,
    pub amount: Option<f64>,
    pub currency: Option<String>,
    pub requirements: serde_json::Value,
    pub consent_email: bool,
    pub consent_whatsapp: bool,
    pub verified_email: bool,
    pub responsible_owner_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
}

/// Provider configuration required to project events into its operating branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionSettings {
    pub operating_branch_id: Option<Uuid>,
    pub lead_policy_creates_lead: bool,
    pub pipeline_mapping_configured: bool,
    pub stage_quote: Option<String>,
    pub stage_won: Option<String>,
    pub stage_lost: Option<String>,
    pub consent_required: bool,
}

/// Existing seller-side state that replay must respect.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectionContext {
    pub account_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub purchase_opportunity_id: Option<Uuid>,
    pub opportunity_owner_id: Option<Uuid>,
    pub opportunity_stage: Option<String>,
    pub opportunity_won: Option<bool>,
    pub opportunity_closed: bool,
    pub existing_activity_for_event: bool,
    pub preexisting_lead_contact_id: Option<Uuid>,
}

/// One constrained write planned for the seller's operating branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionAction {
    EnsureAccount {
        relationship_key: String,
    },
    EnsureContact {
        identity_key: String,
    },
    CreateOpportunity {
        purchase_intent_key: String,
        stage: String,
        owner_id: Option<Uuid>,
    },
    WinExactOpportunity {
        opportunity_id: Uuid,
        purchase_intent_key: String,
    },
    UpdateOpportunityStage {
        opportunity_id: Uuid,
        stage: String,
    },
    AddActivity {
        activity_type: String,
        subject: String,
        source_event_id: String,
    },
    LinkRecord {
        link_kind: String,
        relationship_key: String,
        entity_id: Option<Uuid>,
        external_ref: Option<String>,
    },
    CreateReviewItem {
        kind: String,
        summary: String,
    },
    ProtectManualState {
        opportunity_id: Uuid,
        reason: String,
    },
}

/// Stable relationship key for the immutable customer account.
pub fn customer_relationship_key(customer_org_id: Uuid) -> String {
    format!("customer:{customer_org_id}")
}

/// Identity key for a contact inside a seller account. Shared mailbox addresses
/// never become the identity key on their own: two people with the same email
/// but different verified identities stay two contacts.
pub fn contact_identity_key(event: &ProjectionEvent) -> String {
    match event
        .stable_identity
        .as_deref()
        .map(str::trim)
        .filter(|identity| !identity.is_empty())
    {
        Some(identity) => format!("contact:{}:{}", event.customer_org_id, identity),
        None => format!(
            "contact:{}:unverified:{}",
            event.customer_org_id, event.source_event_id
        ),
    }
}

fn locked_opportunity(event: &ProjectionEvent, ctx: &ProjectionContext, settings: &ProjectionSettings) -> Option<String> {
    let opportunity_id = ctx.purchase_opportunity_id?;
    if ctx.opportunity_closed
        || ctx.opportunity_won == Some(true)
        || ctx.opportunity_stage.as_ref().is_some_and(|stage| {
            Some(stage) == settings.stage_lost.as_ref() || Some(stage) == settings.stage_won.as_ref()
        })
        || matches!(
            ctx.opportunity_stage.as_deref(),
            Some("lost") | Some("closed") | Some("won")
        )
    {
        return Some(format!("opportunity {opportunity_id} is closed or lost"));
    }
    if let Some(owner) = ctx.opportunity_owner_id.filter(|id| !id.is_nil()) {
        if event.responsible_owner_id != Some(owner) {
            return Some(format!(
                "opportunity {opportunity_id} has a manually assigned owner"
            ));
        }
    }
    None
}

fn add_activity(
    actions: &mut Vec<ProjectionAction>,
    ctx: &ProjectionContext,
    event: &ProjectionEvent,
    activity_type: &str,
    subject: &str,
) {
    if ctx.existing_activity_for_event {
        return;
    }
    actions.push(ProjectionAction::AddActivity {
        activity_type: activity_type.to_string(),
        subject: subject.to_string(),
        source_event_id: event.source_event_id.clone(),
    });
}

fn link_commercial_records(actions: &mut Vec<ProjectionAction>, event: &ProjectionEvent) {
    if let Some(quote_id) = event.quote_id {
        actions.push(ProjectionAction::LinkRecord {
            link_kind: "quote".to_string(),
            relationship_key: format!("quote:{quote_id}"),
            entity_id: Some(quote_id),
            external_ref: Some(format!("event:{}", event.source_event_id)),
        });
    }
    if let Some(invoice_id) = event.invoice_id {
        actions.push(ProjectionAction::LinkRecord {
            link_kind: "invoice".to_string(),
            relationship_key: format!("invoice:{invoice_id}"),
            entity_id: Some(invoice_id),
            external_ref: Some(format!("event:{}", event.source_event_id)),
        });
    }
    if let Some(order_id) = event.order_id {
        actions.push(ProjectionAction::LinkRecord {
            link_kind: "order".to_string(),
            relationship_key: format!("order:{order_id}"),
            entity_id: Some(order_id),
            external_ref: Some(format!("event:{}", event.source_event_id)),
        });
    }
}

/// Plans the seller-side XRM writes for one commercial event.
///
/// Replayed events are idempotent by construction: activities are gated by
/// `existing_activity_for_event`, links are constrained by relationship keys,
/// renewals never create or win an opportunity, and a settlement can only win
/// the exact opportunity linked to that purchase intent.
pub fn plan_projection(
    event: &ProjectionEvent,
    ctx: &ProjectionContext,
    settings: &ProjectionSettings,
) -> Vec<ProjectionAction> {
    let mut actions = vec![ProjectionAction::EnsureAccount {
        relationship_key: customer_relationship_key(event.customer_org_id),
    }];
    // An invoice, renewal or refund is not a new person.
    let verified_person = event.verified_email
        && event.stable_identity.as_deref().is_some_and(|id| !id.trim().is_empty());
    if verified_person {
        actions.push(ProjectionAction::EnsureContact {
            identity_key: contact_identity_key(event),
        });
    }

    if settings.operating_branch_id.is_none() || !settings.pipeline_mapping_configured {
        actions.push(ProjectionAction::CreateReviewItem {
            kind: "missing_pipeline_mapping".to_string(),
            summary: "Provider operating branch or XRM pipeline mapping is missing".to_string(),
        });
        return actions;
    }

    if verified_person && ctx.contact_id.is_none() {
        if let Some(candidate) = ctx.preexisting_lead_contact_id {
            if !ctx.existing_activity_for_event {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "possible_contact_merge".to_string(),
                    summary: format!(
                        "Review a possible contact merge with existing lead contact {candidate}"
                    ),
                });
            }
        }
    }

    match event.kind {
        CommercialEventKind::Signup => {
            let is_free = event
                .payload
                .get("plan")
                .and_then(serde_json::Value::as_str)
                == Some("free");
            if is_free && event.verified_email {
                if settings.lead_policy_creates_lead {
                    if ctx.purchase_opportunity_id.is_none() {
                        let stage = settings
                            .stage_quote
                            .clone()
                            .unwrap_or_else(|| "qualification".to_string());
                        actions.push(ProjectionAction::CreateOpportunity {
                            purchase_intent_key: format!("signup:{}", event.customer_org_id),
                            stage,
                            owner_id: event.responsible_owner_id,
                        });
                    }
                } else {
                    add_activity(
                        &mut actions,
                        ctx,
                        event,
                        "account",
                        "Verified free signup",
                    );
                }
            }
        }
        CommercialEventKind::QuoteRequested => {
            if settings.stage_quote.is_none() {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "missing_pipeline_mapping".to_string(),
                    summary: "Provider has no quote stage configured".to_string(),
                });
            } else if ctx.purchase_opportunity_id.is_none() {
                let purchase_intent_key = event.purchase_intent_key.clone().unwrap_or_else(|| {
                    format!(
                        "quote:{}",
                        event
                            .quote_id
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| event.source_event_id.clone())
                    )
                });
                actions.push(ProjectionAction::CreateOpportunity {
                    purchase_intent_key,
                    stage: settings.stage_quote.clone().unwrap_or_default(),
                    owner_id: event.responsible_owner_id,
                });
            }
            add_activity(&mut actions, ctx, event, "quote", "Quote requested");
        }
        CommercialEventKind::QuoteAccepted => {
            if let Some(opportunity_id) = ctx.purchase_opportunity_id {
                if let Some(reason) = locked_opportunity(event, ctx, settings) {
                    actions.push(ProjectionAction::ProtectManualState {
                        opportunity_id,
                        reason,
                    });
                } else if let Some(stage) = settings.stage_quote.clone() {
                    actions.push(ProjectionAction::UpdateOpportunityStage {
                        opportunity_id,
                        stage,
                    });
                }
            }
            add_activity(&mut actions, ctx, event, "quote", "Quote accepted");
        }
        CommercialEventKind::QuoteDeclined => {
            if let Some(opportunity_id) = ctx.purchase_opportunity_id {
                if let Some(reason) = locked_opportunity(event, ctx, settings) {
                    actions.push(ProjectionAction::ProtectManualState {
                        opportunity_id,
                        reason,
                    });
                } else if let Some(stage) = settings.stage_lost.clone() {
                    actions.push(ProjectionAction::UpdateOpportunityStage {
                        opportunity_id,
                        stage,
                    });
                } else {
                    actions.push(ProjectionAction::CreateReviewItem {
                        kind: "missing_pipeline_mapping".to_string(),
                        summary: "Provider has no lost stage configured for declined quotes"
                            .to_string(),
                    });
                }
            }
            add_activity(&mut actions, ctx, event, "quote", "Quote declined");
        }
        CommercialEventKind::OrderCreated => {
            if settings.stage_quote.is_none() {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "missing_pipeline_mapping".to_string(),
                    summary: "Provider has no opportunity stage configured for orders".to_string(),
                });
            } else if ctx.purchase_opportunity_id.is_none() {
                let purchase_intent_key = event.purchase_intent_key.clone().unwrap_or_else(|| {
                    format!(
                        "order:{}",
                        event
                            .order_id
                            .or(event.invoice_id)
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| event.source_event_id.clone())
                    )
                });
                actions.push(ProjectionAction::CreateOpportunity {
                    purchase_intent_key,
                    stage: settings
                        .stage_quote
                        .clone()
                        .unwrap_or_default(),
                    owner_id: event.responsible_owner_id,
                });
            }
            add_activity(&mut actions, ctx, event, "order", "Order created");
        }
        CommercialEventKind::PaymentSettled => {
            if settings.stage_won.is_none() {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "missing_pipeline_mapping".to_string(),
                    summary: "Provider has no won stage for settlement".to_string(),
                });
            } else if event.purchase_intent_key.as_deref().is_none_or(|key| key.trim().is_empty()) {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "missing_purchase_intent".to_string(),
                    summary: "Settlement requires an exact purchase intent".to_string(),
                });
            } else if ctx.opportunity_won == Some(true) {
                // A later notification cannot reopen a completed sale.
            } else if let Some(opportunity_id) = ctx.purchase_opportunity_id {
                if let Some(reason) = locked_opportunity(event, ctx, settings) {
                    actions.push(ProjectionAction::ProtectManualState {
                        opportunity_id,
                        reason,
                    });
                } else {
                    actions.push(ProjectionAction::WinExactOpportunity {
                        opportunity_id,
                        purchase_intent_key: event
                            .purchase_intent_key
                            .clone()
                            .unwrap_or_default(),
                    });
                }
            } else {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "missing_opportunity_link".to_string(),
                    summary: "Settled purchase has no linked opportunity for its purchase intent"
                        .to_string(),
                });
            }
            add_activity(&mut actions, ctx, event, "payment", "Payment settled");
        }
        CommercialEventKind::RenewalCharged => {
            // Renewals are account history, never new pipeline or new revenue.
            add_activity(&mut actions, ctx, event, "renewal", "Renewal charged");
        }
        CommercialEventKind::PaymentFailed => {
            add_activity(&mut actions, ctx, event, "payment", "Payment failed");
        }
        CommercialEventKind::Refunded => {
            add_activity(&mut actions, ctx, event, "refund", "Refund issued");
        }
        CommercialEventKind::OrderCancelled => {
            add_activity(&mut actions, ctx, event, "order", "Order cancelled");
            if let Some(opportunity_id) = ctx.purchase_opportunity_id {
                if let Some(reason) = locked_opportunity(event, ctx, settings) {
                    actions.push(ProjectionAction::ProtectManualState {
                        opportunity_id,
                        reason,
                    });
                } else if let Some(stage) = settings.stage_lost.clone() {
                    actions.push(ProjectionAction::UpdateOpportunityStage { opportunity_id, stage });
                } else {
                    actions.push(ProjectionAction::CreateReviewItem {
                        kind: "missing_pipeline_mapping".to_string(),
                        summary: "Provider has no lost stage for cancellation".to_string(),
                    });
                }
            }
        }
        CommercialEventKind::ProvisioningStarted => {
            add_activity(
                &mut actions,
                ctx,
                event,
                "provisioning",
                "Provisioning started",
            );
        }
        CommercialEventKind::ProvisioningFailed => {
            add_activity(
                &mut actions,
                ctx,
                event,
                "provisioning",
                "Provisioning failed",
            );
            if !ctx.existing_activity_for_event {
                actions.push(ProjectionAction::CreateReviewItem {
                    kind: "provisioning_exception".to_string(),
                    summary: "Provisioning failed and needs operator review".to_string(),
                });
            }
        }
        CommercialEventKind::SubscriptionEnded => {
            add_activity(
                &mut actions,
                ctx,
                event,
                "subscription",
                "Subscription ended",
            );
        }
    }

    link_commercial_records(&mut actions, event);
    actions
}

/// Contact candidate used for stable-identity matching inside a seller account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactCandidate {
    pub contact_id: Uuid,
    pub stable_identity: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContactMatch {
    Matched(Uuid),
    NewDistinct,
    NeedsReview { candidate_id: Uuid, reason: String },
}

fn normalized_email(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

/// Matches a verified subject by stable identity, never by shared mailbox alone.
/// When a preexisting lead has the same email but no matching identity, the
/// caller must create a review item rather than merging automatically.
pub fn match_contact(
    candidates: &[ContactCandidate],
    stable_identity: Option<&str>,
    email: &str,
) -> ContactMatch {
    let identity = stable_identity
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(identity) = identity {
        if let Some(candidate) = candidates
            .iter()
            .find(|candidate| candidate.stable_identity.as_deref() == Some(identity))
        {
            return ContactMatch::Matched(candidate.contact_id);
        }
        if let Some(candidate) = candidates.iter().find(|candidate| {
            candidate.contact_id != Uuid::nil()
                && candidate
                    .email
                    .as_deref()
                    .is_some_and(|value| normalized_email(value) == normalized_email(email))
        }) {
            return ContactMatch::NeedsReview {
                candidate_id: candidate.contact_id,
                reason: "same mailbox as an existing lead; stable identity differs".to_string(),
            };
        }
        return ContactMatch::NewDistinct;
    }

    if let Some(candidate) = candidates.iter().find(|candidate| {
        candidate
            .email
            .as_deref()
            .is_some_and(|value| normalized_email(value) == normalized_email(email))
    }) {
        return ContactMatch::NeedsReview {
            candidate_id: candidate.contact_id,
            reason: "unverified contact shares a mailbox with an existing lead".to_string(),
        };
    }
    ContactMatch::NewDistinct
}

/// Result of checking whether a payment may win a particular opportunity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExactWinDecision {
    Win(Uuid),
    AlreadyWon,
    Protected(String),
    Mismatch,
}

/// A settled purchase can only win the exact opportunity linked to the same
/// purchase intent. Branch/name lookups are deliberately impossible here.
pub fn decide_exact_win(
    linked_opportunity_id: Option<Uuid>,
    linked_purchase_intent_key: Option<&str>,
    event_purchase_intent_key: Option<&str>,
    already_won: bool,
    stage: Option<&str>,
    closed: bool,
    owner_id: Option<Uuid>,
    responsible_owner_id: Option<Uuid>,
) -> ExactWinDecision {
    let Some(opportunity_id) = linked_opportunity_id else {
        return ExactWinDecision::Mismatch;
    };
    let Some(event_key) = event_purchase_intent_key.filter(|key| !key.trim().is_empty()) else {
        return ExactWinDecision::Mismatch;
    };
    if linked_purchase_intent_key != Some(event_key) {
        return ExactWinDecision::Mismatch;
    }
    if already_won {
        return ExactWinDecision::AlreadyWon;
    }
    if closed || matches!(stage, Some("lost") | Some("closed")) {
        return ExactWinDecision::Protected(format!(
            "opportunity {opportunity_id} is already lost or closed"
        ));
    }
    if let Some(owner) = owner_id.filter(|id| !id.is_nil()) {
        if responsible_owner_id != Some(owner) {
            return ExactWinDecision::Protected(format!(
                "opportunity {opportunity_id} has a manually assigned owner"
            ));
        }
    }
    ExactWinDecision::Win(opportunity_id)
}

/// Marketing enrollment never happens on projection; callers must check
/// channel consent and explicit seller permission before enrolling contacts.
pub fn can_enroll_campaign(consent_email: bool, consent_whatsapp: bool) -> bool {
    consent_email || consent_whatsapp
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineLinkPermissions {
    pub quote: bool,
    pub invoice: bool,
    pub service: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeepLinks {
    pub quote: Option<String>,
    pub invoice: Option<String>,
    pub service: Option<String>,
}

fn suite_url(base: &str, app: &str, params: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    if params.is_empty() {
        format!("{trimmed}/{app}/{app}.html")
    } else {
        format!("{trimmed}/{app}/{app}.html?{params}")
    }
}

/// Resolves quote, invoice and service deep links on the server inside the
/// caller's active Suite organization. Permission-denied links are omitted.
/// Paths use the canonical parameters parsed by the Billing and XRM apps.
pub fn resolve_deep_links(
    suite_base: &str,
    org_slug: &str,
    organization_id: Uuid,
    quote_id: Option<Uuid>,
    invoice_id: Option<Uuid>,
    service_branch_id: Option<Uuid>,
    permissions: TimelineLinkPermissions,
) -> DeepLinks {
    let org: String =
        url::form_urlencoded::byte_serialize(org_slug.as_bytes()).collect();
    let base_params = format!("org={org}&org_id={organization_id}");
    let Some(branch_id) = service_branch_id else {
        return DeepLinks {
            quote: None,
            invoice: None,
            service: None,
        };
    };
    let scoped = format!("{base_params}&branch_id={branch_id}");
    let quote = quote_id.filter(|_| permissions.quote).map(|id| {
        suite_url(
            suite_base,
            "billing",
            &format!("{scoped}&document={id}&document_kind=quote&view=quotes"),
        )
    });
    let invoice = invoice_id.filter(|_| permissions.invoice).map(|id| {
        suite_url(
            suite_base,
            "billing",
            &format!("{scoped}&document={id}&document_kind=invoice&view=invoices"),
        )
    });
    let service = permissions.service.then(|| {
        suite_url(suite_base, "xrm", &format!("{scoped}&view=accounts"))
    });
    DeepLinks {
        quote,
        invoice,
        service,
    }
}
