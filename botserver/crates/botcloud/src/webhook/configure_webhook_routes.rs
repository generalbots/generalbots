use super::*;
use super::processor_mapping::current_processor_identity;

pub fn configure_webhook_routes() -> Router<Arc<SaasService>> {
    Router::new()
        .route("/api/billing/webhook", post(handle_stripe_webhook))
}
/// `POST /api/billing/webhook`
///
/// Receives Stripe events, verifies HMAC signature and processes.
pub(super) async fn handle_stripe_webhook(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    body: String,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let signature = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "missing stripe-signature header".to_string()))?;

    // Verify HMAC signature
    let event = service
        .stripe
        .verify_webhook_signature(&body, signature)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid signature: {e}")))?;

    // Parse event type
    let event_type = service
        .stripe
        .parse_webhook_event(&event)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid event: {e}")))?;

    use super::processor_inbox::{claim, Claim};
    use super::reconciliation::InboxState;
    use botbilling::stripe_integration::WebhookEventType as Kind;
    let unavailable = || (StatusCode::SERVICE_UNAVAILABLE, "processor receipt unavailable".to_string());
    let tracked = matches!(&event_type, Kind::InvoicePaid(_) | Kind::InvoicePaymentFailed(_)
        | Kind::SubscriptionCreated(_) | Kind::SubscriptionUpdated(_) | Kind::SubscriptionCanceled(_))
        || matches!(&event_type, Kind::CheckoutCompleted(session) if session.mode == "subscription")
        || matches!(&event_type, Kind::Unknown(kind) if matches!(kind.as_str(), "charge.refunded" | "refund.created"));
    let attempt = if tracked {
        let mut db = service.pool().get().map_err(|_| unavailable())?;
        match claim(&mut db, current_processor_identity(), &event).map_err(|_| unavailable())? {
            Claim::Applied => return Ok(Json(serde_json::json!({"received":true}))),
            Claim::Busy => return Err(unavailable()),
            Claim::Conflict => return Err((StatusCode::BAD_REQUEST, "invalid processor receipt".to_string())),
            Claim::Process(attempt) => Some(attempt),
        }
    } else { None };
    // Release the receipt connection before dispatch, including with a one-slot pool.
    let result = dispatch_event(&service, &event, event_type).await;
    if let Some(attempt) = attempt {
        let state = result.as_ref().copied().unwrap_or(InboxState::Retryable);
        let mut db = service.pool().get().map_err(|_| unavailable())?;
        attempt.finish(&mut db, state).map_err(|_| unavailable())?;
    }
    result.map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "event processing failed".to_string()))?;
    Ok(Json(serde_json::json!({"received":true})))
}

async fn dispatch_event(
    service: &SaasService,
    event: &botbilling::stripe_integration::StripeWebhookEvent,
    event_type: botbilling::stripe_integration::WebhookEventType,
) -> Result<super::reconciliation::InboxState, String> {
    use botbilling::stripe_integration::WebhookEventType;

    match event_type {
        WebhookEventType::CheckoutCompleted(session) => {
            // Setup-mode checkouts collect a saved card; subscription checkouts
            // pay an invoice. Dispatch accordingly.
            if session.mode == "setup" {
                crate::payment_cards::sync_checkout_setup(service, &session)
                    .await?;
            } else {
                return process_checkout_completed(service, &session).await;
            }
        }
        WebhookEventType::PaymentMethodAttached(pm) => {
            crate::payment_cards::sync_payment_method(service, &pm, false)
                .await?;
        }
        WebhookEventType::PaymentMethodUpdated(pm) => {
            crate::payment_cards::sync_payment_method(service, &pm, false)
                .await?;
        }
        WebhookEventType::PaymentMethodDetached(pm) => {
            crate::payment_cards::sync_payment_method(service, &pm, true)
                .await?;
        }
        WebhookEventType::InvoicePaid(invoice) => {
            return process_invoice_paid(service, &invoice).await;
        }
        WebhookEventType::InvoicePaymentFailed(invoice) => {
            return process_invoice_payment_failed(service, &invoice).await;
        }
        WebhookEventType::SubscriptionCreated(sub) => {
            return process_subscription_lifecycle(
                service,
                &sub.id,
                &sub.customer,
                &sub.metadata,
                "active",
            )
            .await;
        }
        WebhookEventType::SubscriptionUpdated(sub) => {
            let status = match sub.status {
                botbilling::stripe_integration::StripeSubscriptionStatus::Active
                | botbilling::stripe_integration::StripeSubscriptionStatus::Trialing => "active",
                botbilling::stripe_integration::StripeSubscriptionStatus::PastDue => "past_due",
                botbilling::stripe_integration::StripeSubscriptionStatus::Canceled
                | botbilling::stripe_integration::StripeSubscriptionStatus::IncompleteExpired
                | botbilling::stripe_integration::StripeSubscriptionStatus::Unpaid => "cancelled",
                botbilling::stripe_integration::StripeSubscriptionStatus::Paused => "paused",
                botbilling::stripe_integration::StripeSubscriptionStatus::Incomplete => {
                    "incomplete"
                }
            };
            return process_subscription_lifecycle(
                service,
                &sub.id,
                &sub.customer,
                &sub.metadata,
                status,
            )
            .await;
        }
        WebhookEventType::SubscriptionCanceled(sub) => {
            return process_subscription_lifecycle(
                service,
                &sub.id,
                &sub.customer,
                &sub.metadata,
                "cancelled",
            )
            .await;
        }
        WebhookEventType::Unknown(event_type) => {
            if event_type == "charge.refunded" || event_type == "refund.created" {
                return process_refund_event(service, &event.data.object)
                    .await;
            } else {
                tracing::info!("Ignoring unhandled Stripe event: {event_type}");
            }
        }
    }

    Ok(super::reconciliation::InboxState::Applied)
}

/// Processes `checkout.session.completed`.
///
/// 1. Updates invoice to "paid"
/// 2. Marks XRM deal as "won"
/// 3. Creates general ledger entry in GL
/// 4. Creates recurring subscription in billing_recurring
pub(super) async fn process_checkout_completed(
    service: &SaasService,
    session: &botbilling::stripe_integration::StripeCheckoutSession,
) -> Result<super::reconciliation::InboxState, String> {
    use super::reconciliation::InboxState;
    use crate::api::checkout_settlement;
    use botbilling::schema::billing_invoices as inv;
    use diesel::OptionalExtension;
    let Some(metadata) = session.metadata.as_ref() else {
        return Ok(InboxState::NeedsReview);
    };
    let Some(invoice_id) = metadata.get("invoice_id").and_then(|value| Uuid::parse_str(value).ok()) else {
        return Ok(InboxState::NeedsReview);
    };
    let Some(customer) = session.customer.as_deref().filter(|value| !value.trim().is_empty()) else {
        return Ok(InboxState::NeedsReview);
    };
    let (invoice, plan_label) = {
        let mut conn = service.pool().get().map_err(|e| format!("DB pool: {e}"))?;
        let Some(branch) = super::invoice_repository::load_branch_for_customer(&mut conn, customer)? else {
            return Ok(InboxState::NeedsReview);
        };
        let Some(invoice) = inv::table.filter(inv::id.eq(invoice_id))

            .first::<botbilling::api_models::BillingInvoice>(&mut conn)
            .optional().map_err(|e| format!("checkout invoice: {e}"))? else {
            return Ok(InboxState::NeedsReview);
        };
        #[derive(diesel::QueryableByName)]
        struct Buyer { #[diesel(sql_type = diesel::sql_types::Uuid)] org_id: Uuid }
        let buyer = diesel::sql_query("SELECT org_id FROM branches WHERE id=$1")
            .bind::<diesel::sql_types::Uuid,_>(branch)
            .get_result::<Buyer>(&mut conn).map_err(|_| "checkout buyer lookup failed")?;
        let Ok(quote) = crate::api::verified_quote(session, &session.id, &invoice,
            branch, buyer.org_id, Some(customer)) else {
            return Ok(InboxState::NeedsReview);
        };
        if quote.is_none() && invoice.branch_id != branch {
            return Ok(InboxState::NeedsReview);
        }
        if !checkout_settlement::matches_invoice(session, &invoice, quote.as_ref()) {
            return Ok(InboxState::NeedsReview);
        }
        if matches!(invoice.status.as_str(), "paid" | "partial") {
            return Ok(InboxState::Applied);
        }
        let quote_activation = if let Some(q) = quote.as_ref() {
            match crate::partner_plan::resolve_quote_activation_context(
                &mut conn,
                metadata,
                Some(q.customer_account_branch_id),
            ) {
                Ok(context) => context,
                Err(error) => {
                    tracing::warn!(
                        invoice_id = %invoice_id,
                        "webhook partner activation context rejected: {error:?}"
                    );
                    None
                }
            }
        } else {
            None
        };
        let partner_plan_key = if let Some(context) = &quote_activation {
            match crate::partner_plan::quote_partner_plan_key(&mut conn, context) {
                Ok(key) => key,
                Err(error) => {
                    tracing::warn!(
                        invoice_id = %invoice_id,
                        "webhook partner plan key skipped: {error:?}"
                    );
                    None
                }
            }
        } else {
            None
        };
        let subscription_branch_id = quote_activation
            .as_ref()
            .map(|context| context.customer_branch_id);
        let (updated, local_subscription_id) = checkout_settlement::activate_with_partner(
            &mut conn,
            &invoice,
            session,
            quote.as_ref(),
            chrono::Utc::now(),
            subscription_branch_id,
            partner_plan_key.as_deref(),
        )
        .map_err(|e| format!("update invoice: {e}"))?;
        if updated == 0 {
            return Ok(InboxState::NeedsReview);
        }
        if invoice.amount_due < invoice.total {
            return Ok(InboxState::Applied);
        }
        if let (Some(context), Some(subscription_id)) = (&quote_activation, local_subscription_id) {
            match crate::partner_plan::activate_quote_contract(
                &mut conn,
                subscription_id,
                context,
            ) {
                Ok(Some(outcome)) => tracing::info!(
                    invoice_id = %invoice_id,
                    subscription_id = %subscription_id,
                    "partner quota pinned on webhook settlement: {outcome:?}"
                ),
                Ok(None) => {}
                Err(error) => tracing::warn!(
                    invoice_id = %invoice_id,
                    subscription_id = %subscription_id,
                    "webhook partner quota pin failed: {error:?}"
                ),
            }
        }
        let plan = quote.map(|q| q.entitlement_plan).or_else(|| metadata.get("plan").cloned())
            .ok_or("missing plan")?;
        (invoice, plan)
    };
    let total = botbilling::api_models::bd_to_f64(&invoice.total);


    integration::record_paid_invoice(service.pool(), invoice_id);

    // 3. ERP (GL): posts accounting entry
    if let Err(e) = integration::create_gl_entry_for_invoice(
        service.pool(),
        invoice_id,
        total,
        invoice.customer_name.as_str(),
    ) {
        tracing::warn!("GL entry failed: {e}");
    }

    // --- Notifications ---
    let mut vars = notifier::EmailVars::new(
        invoice.customer_name.as_str(),
        invoice.customer_email.as_deref().unwrap_or(""),
        &plan_label,
        total,
        invoice.currency.as_str(),
    );
    vars.invoice_id = invoice_id.to_string();
    notifier::notify_payment_success(&vars);
    notifier::notify_subscription_activated(&vars);

    tracing::info!(
        "checkout.session.completed: invoice={invoice_id}, plan={plan_label}, total={total}"
    );

    Ok(InboxState::Applied)
}
