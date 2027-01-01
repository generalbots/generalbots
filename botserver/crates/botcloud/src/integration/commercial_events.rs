//! Durable seller-side commercial outbox (#4238).
//!
//! Events are deduplicated by `(provider_org_id, source_event_id)` in the
//! database, so replaying a webhook, checkout or signup never duplicates a
//! commercial timeline entry. Projection failures are isolated from payment
//! and provisioning paths: enqueueing is best-effort and never rolls back the
//! buyer's purchase or service.

use super::*;
use serde_json::json;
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

#[derive(QueryableByName)]
struct SellerBinding {
    #[diesel(sql_type = DieselUuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    customer_account_id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    operating_branch_id: Option<Uuid>,
}

/// Resolve one active #4225 relationship. Never guess a seller or customer
/// from a mailbox, invoice issuer organization or installation default.
fn bound_event(
    conn: &mut PgConnection,
    buyer: Uuid,
    issuer: Option<Uuid>,
    kind: CommercialEventKind,
    source_id: Uuid,
) -> Result<CommercialEvent, String> {
    let rows = diesel::sql_query(
        "SELECT p.operating_org_id AS provider_org_id, a.id AS customer_account_id, \
                a.customer_org_id, s.operating_branch_id \
           FROM saas_customer_service_bindings b \
           JOIN saas_customer_accounts a ON a.installation_id = b.installation_id \
            AND a.provider_id = b.provider_id AND a.id = b.customer_account_id \
            AND a.customer_org_id = b.customer_org_id \
           JOIN saas_providers p ON p.installation_id = b.installation_id AND p.id = b.provider_id \
           LEFT JOIN provider_workspace_settings s ON s.provider_org_id = p.operating_org_id \
          WHERE b.installation_id = $1 AND b.customer_branch_id = $2 \
            AND b.status = 'active' AND b.service_scope = 'workspace' AND a.status = 'active' \
            AND ($3::uuid IS NULL OR p.commercial_branch_id = $3) LIMIT 2",
    )
    .bind::<DieselUuid, _>(botbilling::commercial::local_installation_id())
    .bind::<DieselUuid, _>(buyer)
    .bind::<Nullable<DieselUuid>, _>(issuer)
    .load::<SellerBinding>(conn)
    .map_err(|_| "Seller binding lookup failed".to_string())?;
    let [binding] = rows.as_slice() else {
        return Err("Missing or ambiguous seller binding".to_string());
    };
    Ok(CommercialEvent {
        provider_org_id: binding.provider_org_id,
        provider_branch_id: binding.operating_branch_id,
        customer_relationship_id: binding.customer_account_id,
        customer_org_id: binding.customer_org_id,
        customer_branch_id: Some(buyer),
        source_event_id: format!("{}:{source_id}", kind.as_str()),
        source: "checkout".to_string(),
        kind,
        purchase_intent_key: None,
        stable_identity: None,
        customer_name: String::new(),
        customer_email: String::new(),
        quote_id: None,
        invoice_id: None,
        order_id: None,
        offer_revision: None,
        amount: None,
        currency: None,
        requirements: json!([]),
        consent_email: false,
        consent_whatsapp: false,
        verified_email: false,
        responsible_owner_id: None,
        payload: json!({}),
        occurred_at: Utc::now(),
    })
}

fn publish(conn: &mut PgConnection, event: &CommercialEvent) -> Result<(), String> {
    enqueue_event_inner(conn, event)?;
    super::commercial_projection::drain_on_connection(conn, event.provider_org_id, 25)?;
    Ok(())
}

pub(crate) fn record_verified_signup(
    conn: &mut PgConnection,
    attempt: &crate::resume::AttemptRow,
) -> Result<(), String> {
    let (Some(branch), Some(account)) = (attempt.branch_id, attempt.customer_account_id) else {
        return Ok(());
    };
    let private = attempt.plan == "private-cloud";
    let kind = if private {
        CommercialEventKind::QuoteRequested
    } else {
        CommercialEventKind::Signup
    };
    let mut event = bound_event(conn, branch, None, kind, attempt.id)?;
    if event.customer_relationship_id != account || Some(event.customer_org_id) != attempt.org_id {
        return Err("Signup relationship changed".to_string());
    }
    event.source = "signup".to_string();
    event.customer_name.clone_from(&attempt.display_name);
    event.customer_email.clone_from(&attempt.email);
    event.stable_identity.clone_from(&attempt.directory_user_id);
    event.verified_email = true;
    event.occurred_at = attempt.verified_at.unwrap_or_else(Utc::now);
    event.payload = json!({ "plan": attempt.plan });
    if private {
        event.purchase_intent_key = Some(format!("request:{}", attempt.id));
        event.requirements = json!({ "plan": attempt.plan });
    }
    publish(conn, &event)
}

pub(crate) fn record_checkout(
    conn: &mut PgConnection,
    buyer: Uuid,
    invoice: &botbilling::api_models::BillingInvoice,
    plan: &str,
) -> Result<(), String> {
    let mut event = bound_event(
        conn, buyer, Some(invoice.branch_id), CommercialEventKind::OrderCreated, invoice.id,
    )?;
    event.purchase_intent_key = Some(format!("purchase:{}", invoice.id));
    event.invoice_id = Some(invoice.id);
    event.customer_name.clone_from(&invoice.customer_name);
    event.customer_email = invoice.customer_email.clone().unwrap_or_default();
    event.amount = Some(botbilling::api_models::bd_to_f64(&invoice.total));
    event.currency = Some(invoice.currency.clone());
    event.payload = json!({ "plan": plan });
    publish(conn, &event)
}

pub(crate) fn record_quote(
    conn: &mut PgConnection,
    quote: &botbilling::commerce::QuoteSnapshot,
    order: Option<&crate::quote_service::OrderIntent>,
) -> Result<(), String> {
    let mut event = bound_event(
        conn, quote.customer_account_branch_id, Some(quote.seller_branch_id),
        CommercialEventKind::QuoteRequested, quote.quote_id,
    )?;
    if event.customer_org_id != quote.customer_account_org_id {
        return Err("Quote account mismatch".to_string());
    }
    let amount = botbilling::commerce::from_minor_units(quote.total_minor, &quote.currency)
        .map_err(|_| "Invalid quote currency".to_string())?;
    event.source = "cloud_quote".to_string();
    event.purchase_intent_key = Some(format!("quote:{}", quote.quote_id));
    event.customer_email.clone_from(&quote.customer_email);
    event.quote_id = Some(quote.quote_id);
    event.offer_revision = Some(quote.offer_revision.to_string());
    event.amount = Some(botbilling::api_models::bd_to_f64(&amount));
    event.currency = Some(quote.currency.clone());
    event.requirements = json!({ "offer_id": quote.offer_id, "quantity": quote.quantity });
    event.payload = json!({ "offer_id": quote.offer_id, "plan": quote.entitlement_plan });
    event.occurred_at = quote.issued_at;
    enqueue_event_inner(conn, &event)?;
    if let Some(order) = order {
        event.kind = CommercialEventKind::QuoteAccepted;
        event.source_event_id = format!("quote_accepted:{}", quote.quote_id);
        event.occurred_at = order.accepted_at;
        enqueue_event_inner(conn, &event)?;
        event.kind = CommercialEventKind::OrderCreated;
        event.source_event_id = format!("order_created:{}", order.order_id);
        event.order_id = Some(order.order_id);
        event.invoice_id = order.invoice_id;
        event.occurred_at = order.created_at;
        enqueue_event_inner(conn, &event)?;
    }
    super::commercial_projection::drain_on_connection(conn, event.provider_org_id, 25)?;
    Ok(())
}

/// The previous invoice is supplied only by the verified recurring mapping.
/// A failed renewal may already have advanced last_invoice_id to this invoice.
/// Never reconstruct customer identity from invoice notes or the issuing branch.
pub(crate) fn record_invoice_event(
    pool: &DbPool,
    invoice_id: Uuid,
    parent_invoice: Uuid,
    kind: CommercialEventKind,
    source_id: Uuid,
    refund: Option<&bigdecimal::BigDecimal>,
) {
    use diesel::OptionalExtension;
    let Ok(mut conn) = pool.get() else {
        tracing::warn!("Seller invoice outbox unavailable");
        return;
    };
    let result = diesel::sql_query(
        "WITH anchor AS ( \
            SELECT e.*, count(*) OVER () AS matches \
              FROM provider_commercial_events e \
              JOIN billing_invoices original ON original.id = e.invoice_id \
              JOIN billing_invoices i ON i.id = $1 AND i.branch_id = original.branch_id \
              JOIN branches issuer ON issuer.id = i.branch_id AND issuer.org_id = e.provider_org_id \
             WHERE e.invoice_id = $2 AND ( \
                ($3 = 'payment_settled' AND $1 = $2 AND e.event_kind = 'order_created' \
                  AND e.purchase_intent_key IS NOT NULL AND i.status = 'paid') OR \
                ($3 = 'refunded' AND $1 = $2 AND e.event_kind IN ('payment_settled','renewal_charged')) OR \
                ($3 IN ('renewal_charged','payment_failed','subscription_ended') \
                  AND e.event_kind IN ('payment_settled','renewal_charged','payment_failed') \
                  AND (e.event_kind <> 'payment_failed' OR NOT EXISTS ( \
                     SELECT 1 FROM provider_commercial_events paid WHERE paid.invoice_id = $2 \
                       AND paid.event_kind = 'renewal_charged'))) \
             ) \
         ) INSERT INTO provider_commercial_events \
           (provider_org_id, provider_branch_id, customer_relationship_id, customer_org_id, \
            customer_branch_id, source_event_id, source, event_kind, purchase_intent_key, \
            customer_name, customer_email, quote_id, invoice_id, order_id, offer_revision, \
            amount, currency, occurred_at) \
         SELECT e.provider_org_id, e.provider_branch_id, e.customer_relationship_id, e.customer_org_id, \
                e.customer_branch_id, $4, 'billing', $3, \
                CASE WHEN $3 = 'payment_settled' THEN e.purchase_intent_key END, \
                e.customer_name, e.customer_email, e.quote_id, i.id, e.order_id, e.offer_revision, \
                CASE WHEN $3 = 'subscription_ended' THEN NULL ELSE COALESCE($5, i.total) END, \
                i.currency, CASE WHEN $3 IN ('payment_settled','renewal_charged') \
                    THEN COALESCE(i.paid_at, NOW()) ELSE NOW() END \
           FROM anchor e JOIN billing_invoices i ON i.id = $1 WHERE e.matches = 1 \
         ON CONFLICT (provider_org_id, source_event_id) DO NOTHING RETURNING provider_org_id AS id",
    )
    .bind::<DieselUuid, _>(invoice_id)
    .bind::<DieselUuid, _>(parent_invoice)
    .bind::<Text, _>(kind.as_str())
    .bind::<Text, _>(format!("{}:{source_id}", kind.as_str()))
    .bind::<Nullable<Numeric>, _>(refund)
    .get_result::<IdRow>(&mut conn)
    .optional();
    drop(conn);
    match result {
        Ok(Some(row)) => {
            // XRM availability must not gate GL, entitlement or service restoration.
            let pool = pool.clone();
            tokio::task::spawn_blocking(move || {
                if drain_pending_events(&pool, row.id, 25).is_err() {
                    tracing::warn!("Seller invoice projection deferred");
                }
            });
        }
        Ok(None) => tracing::debug!("Duplicate or unbound commercial invoice event"),
        Err(_) => tracing::warn!("Seller invoice event could not be queued"),
    }
}

pub(crate) fn record_paid_invoice(pool: &DbPool, invoice_id: Uuid) {
    record_invoice_event(
        pool, invoice_id, invoice_id, CommercialEventKind::PaymentSettled, invoice_id, None,
    );
}

/// Records a dated cancellation for an unpaid order linked to this invoice.
/// The order is never guessed from invoice notes or issuer branch: the anchor
/// must be the provider's own `order_created` event in the operating branch.
/// Projection failures never block or roll back invoice voiding.
pub(crate) fn record_order_cancelled_for_invoice(
    pool: &DbPool,
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    invoice_id: Uuid,
    source_id: Uuid,
) {
    use diesel::OptionalExtension;
    let Ok(mut conn) = pool.get() else {
        tracing::warn!("Seller order cancellation outbox unavailable");
        return;
    };
    let result = diesel::sql_query(
        "WITH anchor AS ( \
            SELECT e.*, count(*) OVER () AS matches \
              FROM provider_commercial_events e \
             WHERE e.provider_org_id = $1 AND e.provider_branch_id = $2 \
               AND e.invoice_id = $3 AND e.event_kind = 'order_created' \
         ) INSERT INTO provider_commercial_events \
           (provider_org_id, provider_branch_id, customer_relationship_id, customer_org_id, \
            customer_branch_id, source_event_id, source, event_kind, purchase_intent_key, \
            customer_name, customer_email, quote_id, invoice_id, order_id, offer_revision, \
            amount, currency, occurred_at) \
         SELECT e.provider_org_id, e.provider_branch_id, e.customer_relationship_id, e.customer_org_id, \
                e.customer_branch_id, $4, 'billing', 'order_cancelled', e.purchase_intent_key, \
                e.customer_name, e.customer_email, e.quote_id, i.id, e.order_id, e.offer_revision, \
                i.total, i.currency, NOW() \
           FROM anchor e JOIN billing_invoices i ON i.id = e.invoice_id WHERE e.matches = 1 \
         ON CONFLICT (provider_org_id, source_event_id) DO NOTHING RETURNING provider_org_id AS id",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<DieselUuid, _>(provider_branch_id)
    .bind::<DieselUuid, _>(invoice_id)
    .bind::<Text, _>(format!("order_cancelled:{source_id}"))
    .get_result::<IdRow>(&mut conn)
    .optional();
    drop(conn);
    match result {
        Ok(Some(row)) => {
            let pool = pool.clone();
            tokio::task::spawn_blocking(move || {
                if drain_pending_events(&pool, row.id, 25).is_err() {
                    tracing::warn!("Seller cancellation projection deferred");
                }
            });
        }
        Ok(None) => tracing::debug!("Duplicate or unbound commercial cancellation event"),
        Err(_) => tracing::warn!("Seller cancellation event could not be queued"),
    }
}

/// Records the dated end of a subscription from a verified recurring row.
/// Unlike invoice-anchored events this does not require a prior paid invoice;
/// it still binds only through an active seller relationship and deduplicates
/// on the recurring id shared with the Stripe lifecycle webhook.
pub(crate) fn record_subscription_ended(
    pool: &DbPool,
    buyer_branch: Option<Uuid>,
    invoice_id: Option<Uuid>,
    source_id: Uuid,
    customer_name: &str,
    customer_email: &str,
) {
    let Some(buyer_branch) = buyer_branch else {
        return;
    };
    let Ok(mut conn) = pool.get() else {
        tracing::warn!("Seller subscription end outbox unavailable");
        return;
    };
    let result = (|| -> Result<(), String> {
        let mut event = bound_event(
            &mut conn,
            buyer_branch,
            None,
            CommercialEventKind::SubscriptionEnded,
            source_id,
        )?;
        event.source = "billing".to_string();
        event.invoice_id = invoice_id;
        event.customer_name = customer_name.to_string();
        event.customer_email = customer_email.to_string();
        event.payload = json!({ "cancelled_by": "customer" });
        publish(&mut conn, &event)
    })();
    if let Err(error) = result {
        tracing::warn!("Commercial subscription end event deferred: {error}");
    }
}

/// Records a dated seller-side event for a Private Cloud deployment. The
/// deployment is already bound to its buyer branch and active seller
/// relationship, so no identifier is guessed from the offer or seller label.
/// Projection failures never block or roll back provisioning.
pub(crate) fn record_provisioning_event(
    pool: &DbPool,
    deployment: &crate::private_cloud_deployment::PrivateCloudDeployment,
    kind: CommercialEventKind,
    source_id: Uuid,
) -> Result<(), String> {
    use diesel::OptionalExtension;
    if !matches!(
        kind,
        CommercialEventKind::ProvisioningStarted | CommercialEventKind::ProvisioningFailed
    ) {
        return Err("Only provisioning lifecycle events are accepted".to_string());
    }
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let mut event = bound_event(&mut conn, deployment.branch_id, None, kind, source_id)?;

    #[derive(QueryableByName)]
    struct ProfileRow {
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Nullable<Text>)]
        email: Option<String>,
    }
    let profile = diesel::sql_query(
        "SELECT COALESCE(q.contact_name, o.name, 'Customer')::text AS name, \
                q.contact_email::text AS email \
           FROM organizations o \
           LEFT JOIN private_cloud_quote_requests q ON q.id = $2 \
          WHERE o.org_id = $1 LIMIT 1",
    )
    .bind::<DieselUuid, _>(deployment.org_id)
    .bind::<Nullable<DieselUuid>, _>(deployment.quote_request_id)
    .get_result::<ProfileRow>(&mut conn)
    .optional()
    .ok()
    .flatten();

    event.source = "private_cloud".to_string();
    event.customer_name = profile
        .as_ref()
        .map(|row| row.name.clone())
        .unwrap_or_else(|| format!("Customer {}", deployment.org_id));
    event.customer_email = profile
        .and_then(|row| row.email)
        .unwrap_or_default();
    event.purchase_intent_key = deployment
        .quote_request_id
        .map(|id| format!("request:{id}"));
    event.amount = deployment
        .cost_cents
        .map(|cents| cents as f64 / 100.0);
    event.currency = Some(botbilling::commerce::normalize_currency(&deployment.currency));
    event.requirements = json!({
        "offer_id": deployment.offer_id,
        "sku": deployment.sku,
        "region": deployment.region,
        "deployment_mode": deployment.deployment_mode,
    });
    event.payload = json!({
        "deployment_id": deployment.id,
        "offer_id": deployment.offer_id,
        "status": deployment.status,
    });
    event.occurred_at = deployment.updated_at;
    publish(&mut conn, &event)
}
