//! Durable seller-side commercial outbox (#4238).
//!
//! Events are deduplicated by `(provider_org_id, source_event_id)` in the
//! database, so replaying a webhook, checkout or signup never duplicates a
//! commercial timeline entry. Projection failures are isolated from payment
//! and provisioning paths: enqueueing is best-effort and never rolls back the
//! buyer's purchase or service.

use super::*;
use diesel::OptionalExtension;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommercialEventKind {
    Signup,
    QuoteRequested,
    QuoteAccepted,
    QuoteDeclined,
    OrderCreated,
    PaymentSettled,
    PaymentFailed,
    RenewalCharged,
    Refunded,
    OrderCancelled,
    ProvisioningStarted,
    ProvisioningFailed,
    SubscriptionEnded,
}

impl CommercialEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Signup => "signup",
            Self::QuoteRequested => "quote_requested",
            Self::QuoteAccepted => "quote_accepted",
            Self::QuoteDeclined => "quote_declined",
            Self::OrderCreated => "order_created",
            Self::PaymentSettled => "payment_settled",
            Self::PaymentFailed => "payment_failed",
            Self::RenewalCharged => "renewal_charged",
            Self::Refunded => "refunded",
            Self::OrderCancelled => "order_cancelled",
            Self::ProvisioningStarted => "provisioning_started",
            Self::ProvisioningFailed => "provisioning_failed",
            Self::SubscriptionEnded => "subscription_ended",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "signup" => Some(Self::Signup),
            "quote_requested" => Some(Self::QuoteRequested),
            "quote_accepted" => Some(Self::QuoteAccepted),
            "quote_declined" => Some(Self::QuoteDeclined),
            "order_created" => Some(Self::OrderCreated),
            "payment_settled" => Some(Self::PaymentSettled),
            "payment_failed" => Some(Self::PaymentFailed),
            "renewal_charged" => Some(Self::RenewalCharged),
            "refunded" => Some(Self::Refunded),
            "order_cancelled" => Some(Self::OrderCancelled),
            "provisioning_started" => Some(Self::ProvisioningStarted),
            "provisioning_failed" => Some(Self::ProvisioningFailed),
            "subscription_ended" => Some(Self::SubscriptionEnded),
            _ => None,
        }
    }
}

/// Dedupe key exposed for tests and diagnostics.
pub fn outbox_dedupe_key(provider_org_id: Uuid, source_event_id: &str) -> String {
    format!("{provider_org_id}:{source_event_id}")
}

#[derive(Debug, Clone)]
pub struct CommercialEvent {
    pub provider_org_id: Uuid,
    pub provider_branch_id: Option<Uuid>,
    pub customer_relationship_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
    pub source_event_id: String,
    pub source: String,
    pub kind: CommercialEventKind,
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
    pub requirements: Value,
    pub consent_email: bool,
    pub consent_whatsapp: bool,
    pub verified_email: bool,
    pub responsible_owner_id: Option<Uuid>,
    pub payload: Value,
    pub occurred_at: chrono::DateTime<Utc>,
}

/// Inserts one outbox event, returning `true` only when the row was new.
pub fn enqueue_event_inner(
    conn: &mut PgConnection,
    event: &CommercialEvent,
) -> Result<bool, String> {
    use diesel::sql_types::{Bool, Jsonb};
    let amount = event.amount.map(botbilling::api_models::bd);
    let affected = diesel::sql_query(
        "INSERT INTO provider_commercial_events \
         (id, provider_org_id, provider_branch_id, customer_relationship_id, customer_org_id, \
          customer_branch_id, source_event_id, source, event_kind, purchase_intent_key, \
          stable_identity, customer_name, customer_email, quote_id, invoice_id, order_id, \
          offer_revision, amount, currency, requirements, consent_email, consent_whatsapp, \
          verified_email, responsible_owner_id, payload, occurred_at, status, attempts, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                 $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, 'pending', 0, NOW(), NOW()) \
         ON CONFLICT (provider_org_id, source_event_id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(Uuid::new_v4())
    .bind::<DieselUuid, _>(event.provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(event.provider_branch_id)
    .bind::<DieselUuid, _>(event.customer_relationship_id)
    .bind::<DieselUuid, _>(event.customer_org_id)
    .bind::<Nullable<DieselUuid>, _>(event.customer_branch_id)
    .bind::<Text, _>(&event.source_event_id)
    .bind::<Text, _>(&event.source)
    .bind::<Text, _>(event.kind.as_str())
    .bind::<Nullable<Text>, _>(event.purchase_intent_key.as_deref())
    .bind::<Nullable<Text>, _>(event.stable_identity.as_deref())
    .bind::<Text, _>(&event.customer_name)
    .bind::<Text, _>(&event.customer_email)
    .bind::<Nullable<DieselUuid>, _>(event.quote_id)
    .bind::<Nullable<DieselUuid>, _>(event.invoice_id)
    .bind::<Nullable<DieselUuid>, _>(event.order_id)
    .bind::<Nullable<Text>, _>(event.offer_revision.as_deref())
    .bind::<Nullable<Numeric>, _>(amount)
    .bind::<Nullable<Text>, _>(event.currency.as_deref())
    .bind::<Jsonb, _>(&event.requirements)
    .bind::<Bool, _>(event.consent_email)
    .bind::<Bool, _>(event.consent_whatsapp)
    .bind::<Bool, _>(event.verified_email)
    .bind::<Nullable<DieselUuid>, _>(event.responsible_owner_id)
    .bind::<Jsonb, _>(&event.payload)
    .bind::<Timestamptz, _>(event.occurred_at)
    .execute(conn)
    .map_err(|e| format!("Insert provider commercial event: {e}"))?;
    Ok(affected > 0)
}

/// Resolves the provider org that owns the seller workspace. Prefers the
/// explicit installation default provider (#4224), then the legacy default org.
pub fn resolve_default_provider_org_id(conn: &mut PgConnection) -> Result<Option<Uuid>, String> {
    if let Ok(raw) = std::env::var("GB_PROVIDER_ORG_ID") {
        if let Ok(id) = Uuid::parse_str(raw.trim()) {
            return Ok(Some(id));
        }
        tracing::warn!("GB_PROVIDER_ORG_ID is not a UUID; falling back to the provider registry");
    }
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        org_id: Uuid,
    }
    let installation_id = botbilling::commercial::local_installation_id();
    let provider = diesel::sql_query(
        "SELECT sp.operating_org_id AS org_id \
           FROM saas_installations si \
           JOIN saas_providers sp \
             ON sp.id = si.default_provider_id AND sp.installation_id = si.id \
          WHERE si.id = $1 LIMIT 1",
    )
    .bind::<DieselUuid, _>(installation_id)
    .get_result::<Row>(conn)
    .optional()
    .map_err(|e| format!("Resolve default seller provider: {e}"))?;
    if let Some(row) = provider {
        return Ok(Some(row.org_id));
    }
    diesel::sql_query(
        "SELECT org_id FROM organizations WHERE slug = 'default' ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<Row>(conn)
    .optional()
    .map(|row| row.map(|r| r.org_id))
    .map_err(|e| format!("Resolve provider organization: {e}"))
}

pub fn provider_operating_branch(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<Option<Uuid>, String> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        branch_id: Uuid,
    }
    let configured = diesel::sql_query(
        "SELECT operating_branch_id AS branch_id FROM provider_workspace_settings \
         WHERE provider_org_id = $1 LIMIT 1",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .get_result::<Row>(conn)
    .optional()
    .map_err(|e| format!("Resolve provider operating branch: {e}"))?;
    if let Some(row) = configured {
        return Ok(Some(row.branch_id));
    }
    diesel::sql_query(
        "SELECT commercial_branch_id AS branch_id FROM saas_providers \
          WHERE operating_org_id = $1 \
          ORDER BY (status = 'active') DESC, created_at ASC LIMIT 1",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .get_result::<Row>(conn)
    .optional()
    .map(|row| row.map(|r| r.branch_id))
    .map_err(|e| format!("Resolve provider commercial branch: {e}"))
}

/// Enqueues an event and opportunistically drains this provider's pending
/// projection queue. Projection errors are logged and never propagated to the
/// caller's payment/signup transaction.
pub fn enqueue_and_drain(
    pool: &DbPool,
    event: &CommercialEvent,
) -> Result<bool, String> {
    let inserted = {
        let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
        enqueue_event_inner(&mut conn, event)?
    };
    if inserted {
        if let Err(e) =
            super::commercial_projection::drain_pending_events(pool, event.provider_org_id, 25)
        {
            tracing::warn!(
                provider_org_id = %event.provider_org_id,
                "commercial outbox projection deferred: {e}"
            );
        }
    }
    Ok(inserted)
}

fn provider_identity(
    conn: &mut PgConnection,
    provider_org_id: Option<Uuid>,
) -> Result<(Uuid, Option<Uuid>), String> {
    let provider_org_id = match provider_org_id {
        Some(id) => id,
        None => resolve_default_provider_org_id(conn)?
            .ok_or_else(|| "No default provider organization configured".to_string())?,
    };
    let branch = provider_operating_branch(conn, provider_org_id)?;
    Ok((provider_org_id, branch))
}

pub struct SignupEventInput<'a> {
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub customer_name: &'a str,
    pub customer_email: &'a str,
    pub plan: &'a str,
    pub verified: bool,
    pub stable_identity: Option<&'a str>,
}

/// Records a signup commercial event in the provider outbox.
pub fn emit_signup_event(pool: &DbPool, input: SignupEventInput<'_>) -> Result<bool, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let (provider_org_id, provider_branch_id) = provider_identity(&mut conn, None)?;
    let event = CommercialEvent {
        provider_org_id,
        provider_branch_id,
        customer_relationship_id: input.customer_org_id,
        customer_org_id: input.customer_org_id,
        customer_branch_id: Some(input.customer_branch_id),
        source_event_id: format!("signup:{}", input.customer_org_id),
        source: "signup".to_string(),
        kind: CommercialEventKind::Signup,
        purchase_intent_key: None,
        stable_identity: input.stable_identity.map(str::to_string),
        customer_name: input.customer_name.to_string(),
        customer_email: input.customer_email.to_string(),
        quote_id: None,
        invoice_id: None,
        order_id: None,
        offer_revision: None,
        amount: Some(0.0),
        currency: Some("USD".to_string()),
        requirements: serde_json::json!([]),
        consent_email: false,
        consent_whatsapp: false,
        verified_email: input.verified,
        responsible_owner_id: None,
        payload: serde_json::json!({ "plan": input.plan }),
        occurred_at: Utc::now(),
    };
    drop(conn);
    enqueue_and_drain(pool, &event)
}

pub struct CheckoutEventInput<'a> {
    pub provider_org_id: Option<Uuid>,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
    pub customer_name: &'a str,
    pub customer_email: &'a str,
    pub plan: &'a str,
    pub invoice_id: Uuid,
    pub amount: f64,
    pub currency: &'a str,
    pub offer_revision: Option<&'a str>,
    pub requirements: Value,
    pub source: &'a str,
}

fn customer_relationship_id(customer_org_id: Uuid, email: &str) -> Uuid {
    if customer_org_id.is_nil() {
        Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("customer:{}", email.trim().to_ascii_lowercase()).as_bytes(),
        )
    } else {
        customer_org_id
    }
}

pub fn emit_order_created_event(
    pool: &DbPool,
    input: CheckoutEventInput<'_>,
) -> Result<bool, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let (provider_org_id, provider_branch_id) =
        provider_identity(&mut conn, input.provider_org_id)?;
    let relationship = customer_relationship_id(input.customer_org_id, input.customer_email);
    let purchase_intent_key = format!("purchase:{}", input.invoice_id);
    let event = CommercialEvent {
        provider_org_id,
        provider_branch_id,
        customer_relationship_id: relationship,
        customer_org_id: input.customer_org_id,
        customer_branch_id: input.customer_branch_id,
        source_event_id: format!("order:{}", input.invoice_id),
        source: input.source.to_string(),
        kind: CommercialEventKind::OrderCreated,
        purchase_intent_key: Some(purchase_intent_key),
        stable_identity: None,
        customer_name: input.customer_name.to_string(),
        customer_email: input.customer_email.to_string(),
        quote_id: None,
        invoice_id: Some(input.invoice_id),
        order_id: Some(input.invoice_id),
        offer_revision: input.offer_revision.map(str::to_string),
        amount: Some(input.amount),
        currency: Some(input.currency.to_string()),
        requirements: input.requirements,
        consent_email: false,
        consent_whatsapp: false,
        verified_email: false,
        responsible_owner_id: None,
        payload: serde_json::json!({
            "plan": input.plan,
            "invoice_id": input.invoice_id.to_string(),
        }),
        occurred_at: Utc::now(),
    };
    drop(conn);
    enqueue_and_drain(pool, &event)
}

pub fn emit_purchase_settled_event(
    pool: &DbPool,
    input: CheckoutEventInput<'_>,
) -> Result<bool, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let (provider_org_id, provider_branch_id) =
        provider_identity(&mut conn, input.provider_org_id)?;
    let relationship = customer_relationship_id(input.customer_org_id, input.customer_email);
    let purchase_intent_key = format!("purchase:{}", input.invoice_id);
    let event = CommercialEvent {
        provider_org_id,
        provider_branch_id,
        customer_relationship_id: relationship,
        customer_org_id: input.customer_org_id,
        customer_branch_id: input.customer_branch_id,
        source_event_id: format!("invoice_paid:{}", input.invoice_id),
        source: "billing".to_string(),
        kind: CommercialEventKind::PaymentSettled,
        purchase_intent_key: Some(purchase_intent_key),
        stable_identity: None,
        customer_name: input.customer_name.to_string(),
        customer_email: input.customer_email.to_string(),
        quote_id: None,
        invoice_id: Some(input.invoice_id),
        order_id: Some(input.invoice_id),
        offer_revision: input.offer_revision.map(str::to_string),
        amount: Some(input.amount),
        currency: Some(input.currency.to_string()),
        requirements: input.requirements,
        consent_email: false,
        consent_whatsapp: false,
        verified_email: false,
        responsible_owner_id: None,
        payload: serde_json::json!({
            "plan": input.plan,
            "invoice_id": input.invoice_id.to_string(),
            "source": input.source,
        }),
        occurred_at: Utc::now(),
    };
    drop(conn);
    enqueue_and_drain(pool, &event)
}

pub struct BillingLifecycleInput<'a> {
    pub provider_org_id: Option<Uuid>,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
    pub customer_name: &'a str,
    pub customer_email: &'a str,
    pub invoice_id: Option<Uuid>,
    pub source_event_id: String,
    pub kind: CommercialEventKind,
    pub amount: Option<f64>,
    pub currency: Option<&'a str>,
    pub payload: Value,
}

pub fn emit_billing_lifecycle_event(
    pool: &DbPool,
    input: BillingLifecycleInput<'_>,
) -> Result<bool, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let (provider_org_id, provider_branch_id) =
        provider_identity(&mut conn, input.provider_org_id)?;
    let relationship = customer_relationship_id(input.customer_org_id, input.customer_email);
    let event = CommercialEvent {
        provider_org_id,
        provider_branch_id,
        customer_relationship_id: relationship,
        customer_org_id: input.customer_org_id,
        customer_branch_id: input.customer_branch_id,
        source_event_id: input.source_event_id,
        source: "billing".to_string(),
        kind: input.kind,
        purchase_intent_key: None,
        stable_identity: None,
        customer_name: input.customer_name.to_string(),
        customer_email: input.customer_email.to_string(),
        quote_id: None,
        invoice_id: input.invoice_id,
        order_id: None,
        offer_revision: None,
        amount: input.amount,
        currency: input.currency.map(str::to_string),
        requirements: serde_json::json!([]),
        consent_email: false,
        consent_whatsapp: false,
        verified_email: false,
        responsible_owner_id: None,
        payload: input.payload,
        occurred_at: Utc::now(),
    };
    drop(conn);
    enqueue_and_drain(pool, &event)
}
