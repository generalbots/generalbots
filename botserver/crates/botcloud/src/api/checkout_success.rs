use super::*;
use botsecurity::error_sanitizer::{log_and_sanitize_str, SafeErrorResponse};
use diesel::Connection as _;

/// #2753 — sanitised envelope body with the concrete status beside it.
type SafeError = (StatusCode, Json<SafeErrorResponse>);

fn error(status: StatusCode, code: &str, message: &str) -> SafeError {
    (status, Json(SafeErrorResponse::new(code, message)))
}

fn db_error(context: &str, e: impl std::fmt::Display) -> SafeError {
    tracing::error!("checkout_success {context}: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(log_and_sanitize_str(&e.to_string(), "checkout_success", None)),
    )
}

/// `GET /api/cloud/checkout/success`
///
/// Confirms a Stripe checkout only when the session fetched server-side, the
/// authenticated JWT tenant and the local customer mapping all point at the
/// same invoice. #2665: the query `invoice` id alone never authorizes a
/// transition — an unrelated client-supplied id is refused with 403.
pub(crate) async fn checkout_success(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, SafeError> {
    fn forbidden() -> SafeError {
        error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "checkout session does not authorize this invoice",
        )
    }

    let session_id = params.get("session_id")
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "bad_request", "missing session_id"))?;
    let invoice_id = params.get("invoice")
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "bad_request", "missing invoice"))?;

    // Never trust client-supplied session data: retrieve it from Stripe with
    // our API key. metadata["invoice_id"] was set by handle_checkout.
    let session = service.stripe
        .retrieve_checkout_session(session_id)
        .await
        .map_err(|e| {
            tracing::error!("checkout session lookup failed for {session_id}: {e}");
            error(
                StatusCode::BAD_GATEWAY,
                "bad_gateway",
                "checkout session could not be verified",
            )
        })?;

    let (invoice, authenticated_branch, authenticated_org, mapped_customer) = {
        let mut conn = service.pool().get()
            .map_err(|e| db_error("pool", e))?;

        let authenticated_branch = get_branch_id_from_jwt(&headers, &mut conn)
            .map_err(|e| {
                tracing::warn!("checkout JWT scope rejected: {e}");
                error(StatusCode::UNAUTHORIZED, "unauthorized", "unable to resolve tenant")
            })?
            .ok_or_else(|| {
                error(
                    StatusCode::FORBIDDEN,
                    "forbidden",
                    "no billing scope for this account",
                )
            })?;

        let invoice = botbilling::schema::billing_invoices::table
            .filter(botbilling::schema::billing_invoices::id.eq(invoice_id))
            .first::<botbilling::api_models::BillingInvoice>(&mut conn)
            .optional()
            .map_err(|e| db_error("invoice lookup", e))?
            .ok_or_else(forbidden)?;

        #[derive(diesel::QueryableByName)]
        struct TenantOrg {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: Uuid,
        }
        let authenticated_org = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(authenticated_branch)
            .get_result::<TenantOrg>(&mut conn)
            .optional()
            .map_err(|e| db_error("tenant lookup", e))?
            .map(|row| row.org_id)
            .ok_or_else(forbidden)?;

        use crate::schema_ext::billing_customers::dsl::{
            billing_customers, branch_id as bc_branch, stripe_customer_id as bc_stripe,
        };
        let mapped_customer = billing_customers
            .filter(bc_branch.eq(authenticated_branch))
            .filter(bc_stripe.eq(session.customer.as_deref().ok_or_else(forbidden)?))
            .select(bc_stripe)
            .first::<String>(&mut conn)
            .optional()
            .map_err(|e| db_error("customer mapping", e))?;

        (invoice, authenticated_branch, authenticated_org, mapped_customer)
    };

    let quote = {
        let mut quote_conn = service
            .pool()
            .get()
            .map_err(|e| db_error("quote binding pool", e))?;
        verified_quote_with_conn(
            &mut quote_conn,
            &session,
            session_id,
            &invoice,
            authenticated_branch,
            authenticated_org,
            mapped_customer.as_deref(),
        )?
    };
    let quote_activation = if let Some(quote) = quote.as_ref() {
        match (service.pool().get(), session.metadata.as_ref()) {
            (Ok(mut conn), Some(metadata)) if metadata.contains_key("quote_id") => {
                match crate::partner_plan::resolve_quote_activation_context(
                    &mut conn,
                    metadata,
                    Some(quote.customer_account_branch_id),
                ) {
                    Ok(context) => context,
                    Err(error) => {
                        tracing::warn!(
                            invoice_id = %invoice_id,
                            "quote partner activation context rejected: {error:?}"
                        );
                        None
                    }
                }
            }
            _ => None,
        }
    } else {
        None
    };
    if quote.is_none() {
        // 6.5.16 branch-id isolation stores the seller branch in
        // billing_invoices.org_id. Keep the separate org comparison for older
        // organization-scoped rows, and compare branch scope for isolated rows.
        let authenticated_invoice_org_id = if invoice.org_id == invoice.branch_id {
            authenticated_branch
        } else {
            authenticated_org
        };
        let binding = super::checkout_binding::CheckoutBinding {
            requested_session_id: session_id,
            verified_session_id: session.id.as_str(),
            session_mode: session.mode.as_str(),
            metadata_invoice_id: session.metadata.as_ref()
                .and_then(|m| m.get("invoice_id"))
                .map(String::as_str),
            requested_invoice_id: invoice_id,
            session_customer: session.customer.as_deref(),
            mapped_customer: mapped_customer.as_deref(),
            authenticated_branch_id: Some(authenticated_branch),
            invoice_branch_id: invoice.branch_id,
            invoice_org_id: invoice.org_id,
            authenticated_org_id: authenticated_invoice_org_id,
        };
        if let Some(reason) = super::checkout_binding::binding_failure(&binding) {
            tracing::warn!(
                invoice_id = %invoice_id,
                session_id = %session_id,
                branch_id = %authenticated_branch,
                reason,
                "checkout_success rejected invoice transition"
            );
            return Err(forbidden());
        }

    }

    // A non-complete session is not a payment: audit and leave the invoice
    // untouched (the old code wrote paid_at on a "pending" invoice).
    if !super::checkout_settlement::matches_invoice(&session, &invoice, quote.as_ref()) {
        tracing::info!(invoice_id = %invoice_id, session_id = %session_id, "checkout not complete; no transition");
        return Ok(Json(serde_json::json!({
            "status": "pending",
            "customer": session.customer,
            "subscription": session.subscription,
        })));
    }

    let mut partner_plan_key: Option<String> = None;
    if let Some(context) = &quote_activation {
        if let Ok(mut conn) = service.pool().get() {
            match crate::partner_plan::quote_partner_plan_key(&mut conn, context) {
                Ok(key) => partner_plan_key = key,
                Err(error) => tracing::warn!(
                    invoice_id = %invoice_id,
                    "quote partner plan key skipped: {error:?}"
                ),
            }
        }
    }
    let subscription_branch_id = quote_activation
        .as_ref()
        .map(|context| context.customer_branch_id);
    let now = chrono::Utc::now();
    let (transitioned, local_subscription_id) = {
        let mut conn = service.pool().get()
            .map_err(|e| db_error("update pool", e))?;
        super::checkout_settlement::activate_with_partner(
            &mut conn,
            &invoice,
            &session,
            quote.as_ref(),
            now,
            subscription_branch_id,
            partner_plan_key.as_deref(),
        )
        .map_err(|e| db_error("invoice update", e))?
    };
    if invoice.status == "partial" || (transitioned == 1 && invoice.amount_due < invoice.total) {
        return Ok(Json(serde_json::json!({"status":"partial"})));
    }
    if transitioned == 0 && invoice.status != "paid" {
        return Err(error(StatusCode::CONFLICT, "invoice_changed", "Reload the invoice before continuing."));
    }

    // Audit every transition (and every no-op) with the verified identities.
    tracing::info!(
        invoice_id = %invoice_id,
        session_id = %session_id,
        branch_id = %invoice.branch_id,
        org_id = %invoice.org_id,
        stripe_customer = ?session.customer,
        from_status = %invoice.status,
        to_status = "paid",
        transitioned,
        "checkout_success audit"
    );
    if transitioned == 0 {
        return Ok(Json(serde_json::json!({
            "status": "completed",
            "customer": session.customer,
            "subscription": session.subscription,
        })));
    }

    if let (Some(context), Some(subscription_id)) = (&quote_activation, local_subscription_id) {
        if let Ok(mut conn) = service.pool().get() {
            match crate::partner_plan::activate_quote_contract(
                &mut conn,
                subscription_id,
                context,
            ) {
                Ok(Some(outcome)) => tracing::info!(
                    invoice_id = %invoice_id,
                    subscription_id = %subscription_id,
                    "partner quota pinned on browser checkout return: {outcome:?}"
                ),
                Ok(None) => {}
                Err(error) => tracing::warn!(
                    invoice_id = %invoice_id,
                    subscription_id = %subscription_id,
                    "partner quota pin failed: {error:?}"
                ),
            }
        }
    }

    // Integrations run only for the request that won the transition, so GL,
    // subscription and notifications fire exactly once for this invoice.
    let total = botbilling::api_models::bd_to_f64(&invoice.total);
    let plan_label = quote.as_ref().map(|q| q.entitlement_plan.as_str()).or_else(|| session.metadata.as_ref()
        .and_then(|m| m.get("plan"))
        .map(String::as_str))
        .unwrap_or("unknown");

    integration::record_paid_invoice(service.pool(), invoice_id);

    if let Err(e) = integration::create_gl_entry_for_invoice(
        service.pool(), invoice_id, total, invoice.customer_name.as_str(),
    ) {
        tracing::warn!("GL entry creation failed: {e}");
    }

    let mut vars = notifier::EmailVars::new(
        invoice.customer_name.as_str(),
        invoice.customer_email.as_deref().unwrap_or(""),
        plan_label,
        total,
        invoice.currency.as_str(),
    )
    .with_locale(notifier::recipient_locale(params.get("locale").map(String::as_str)));
    vars.invoice_id = invoice_id.to_string();
    notifier::notify_payment_success(&vars);
    notifier::notify_subscription_activated(&vars);

    Ok(Json(serde_json::json!({
        "status": "completed",
        "customer": session.customer,
        "subscription": session.subscription,
    })))
}

/// Both processor callbacks resolve the stored order, buyer, seller and session.
/// Legacy checkout has no order and must use its own branch binding.
pub(crate) fn verified_quote(
    session: &botbilling::stripe_integration::StripeCheckoutSession,
    session_id: &str,
    invoice: &botbilling::api_models::BillingInvoice,
    authenticated_branch: Uuid,
    authenticated_org: Uuid,
    mapped_customer: Option<&str>,
) -> Result<Option<botbilling::commerce::QuoteSnapshot>, SafeError> {
    verified_quote_inner(
        None,
        session,
        session_id,
        invoice,
        authenticated_branch,
        authenticated_org,
        mapped_customer,
    )
}

/// Durable variant used by browser checkout return with an existing pooled
/// connection: quote history and order binding are read from PostgreSQL when
/// the process cache was cleared by a restart.
pub(crate) fn verified_quote_with_conn(
    conn: &mut diesel::PgConnection,
    session: &botbilling::stripe_integration::StripeCheckoutSession,
    session_id: &str,
    invoice: &botbilling::api_models::BillingInvoice,
    authenticated_branch: Uuid,
    authenticated_org: Uuid,
    mapped_customer: Option<&str>,
) -> Result<Option<botbilling::commerce::QuoteSnapshot>, SafeError> {
    verified_quote_inner(
        Some(conn),
        session,
        session_id,
        invoice,
        authenticated_branch,
        authenticated_org,
        mapped_customer,
    )
}

fn hydrate_quote_binding(
    conn: &mut diesel::PgConnection,
    quote_id: Uuid,
    order_id: Uuid,
) -> Result<(), String> {
    let revisions =
        crate::quote_service::load_quote_history(conn, quote_id).map_err(|e| e.to_string())?;
    let order =
        crate::quote_service::load_order(conn, order_id).map_err(|e| e.to_string())?;
    let mut quotes = crate::quote_service::global_quote_service()
        .lock()
        .map_err(|_| "quote service lock poisoned".to_string())?;
    for revision in revisions {
        quotes.restore_quote(revision);
    }
    if let Some(order) = order {
        quotes.restore_order(order);
    }
    Ok(())
}

fn verified_quote_inner(
    mut conn: Option<&mut diesel::PgConnection>,
    session: &botbilling::stripe_integration::StripeCheckoutSession,
    session_id: &str,
    invoice: &botbilling::api_models::BillingInvoice,
    authenticated_branch: Uuid,
    authenticated_org: Uuid,
    mapped_customer: Option<&str>,
) -> Result<Option<botbilling::commerce::QuoteSnapshot>, SafeError> {
    let invoice_id = invoice.id;
    fn forbidden() -> SafeError {
        error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "checkout session does not authorize this invoice",
        )
    }

    // Quote checkouts carry a complete immutable purchase binding. Resolve
    // those records from server state and require every session marker to
    // agree before the invoice can be transitioned.
    let has_quote_metadata = session
        .metadata
        .as_ref()
        .is_some_and(|m| m.contains_key("quote_id"));
    let verified = if let Some(metadata) = session.metadata.as_ref().filter(|m| m.contains_key("quote_id")) {
        let quote_id = metadata.get("quote_id").and_then(|v| Uuid::parse_str(v).ok())
            .ok_or_else(forbidden)?;
        let quote_revision = metadata.get("quote_revision").and_then(|v| v.parse::<u32>().ok())
            .ok_or_else(forbidden)?;
        let order_id = metadata.get("order_id").and_then(|v| Uuid::parse_str(v).ok())
            .ok_or_else(forbidden)?;
        let in_memory = {
            let quotes = crate::quote_service::global_quote_service().lock()
                .map_err(|_| db_error("quote service", "lock poisoned"))?;
            quotes.get_quote_revision(quote_id, quote_revision).cloned()
                .zip(quotes.get_order(order_id).cloned())
        };
        if in_memory.is_none() {
            // Read the durable authority on a cache miss (process restart).
            if let Some(conn) = conn.as_deref_mut() {
                hydrate_quote_binding(conn, quote_id, order_id)
                    .map_err(|e| db_error("quote binding", e))?;
            } else if let Ok(url) = std::env::var("DATABASE_URL") {
                // Webhook callers keep the legacy signature; establish a
                // one-shot connection only on miss so durable orders still bind.
                if let Ok(mut env_conn) = diesel::PgConnection::establish(&url) {
                    hydrate_quote_binding(&mut env_conn, quote_id, order_id)
                        .map_err(|e| db_error("quote binding", e))?;
                }
            }
        }
        let (quote, order) = {
            let quotes = crate::quote_service::global_quote_service().lock()
                .map_err(|_| db_error("quote service", "lock poisoned"))?;
            let quote = quotes.get_quote_revision(quote_id, quote_revision).cloned()
                .ok_or_else(forbidden)?;
            let order = quotes.get_order(order_id).cloned().ok_or_else(forbidden)?;
            (quote, order)
        };
        let profile = crate::settlement::global_settlement_registry().lock()
            .map_err(|_| db_error("settlement registry", "lock poisoned"))?
            .profile_for(quote.seller_branch_id).cloned().ok_or_else(forbidden)?;
        let mapped_price = crate::settlement::global_settlement_registry().lock()
            .map_err(|_| db_error("settlement registry", "lock poisoned"))?
            .processor_price_for(quote.seller_branch_id, &profile.account_reference,
                profile.environment, quote.offer_id, quote.offer_revision,
                &quote.currency, quote.period.as_str()).cloned().ok_or_else(forbidden)?;
        if order.invoice_id != Some(invoice.id)
            || order.processor_session_id.as_deref() != Some(session_id)
            || order.settlement_environment != Some(profile.environment)
            || invoice.customer_id != Some(order.customer_account_branch_id)
            || invoice.org_id != invoice.branch_id
            || !quote.period.is_recurring()
        {
            return Err(forbidden());
        }
        let mapped_customer_branch_id = mapped_customer.map(|_| authenticated_branch);
        let mapped_customer_environment = match profile.environment {
            crate::settlement::SettlementEnvironment::Test => "test",
            crate::settlement::SettlementEnvironment::Production => "production",
        };
        let invoice_minor = botbilling::commerce::to_minor_units(
            &invoice.total, &quote.currency,
        ).map_err(|_| forbidden())?;
        let due_minor = botbilling::commerce::to_minor_units(
            if invoice.status == "paid" || invoice.status == "partial" { &invoice.amount_paid } else { &invoice.amount_due }, &quote.currency,
        ).map_err(|_| forbidden())?;
        let binding = super::checkout_order_binding::OrderCheckoutBinding {
            requested_session_id: session_id,
            verified_session_id: session.id.as_str(),
            session_mode: session.mode.as_str(),
            metadata,
            requested_invoice_id: invoice_id,
            requested_quote_id: quote_id,
            requested_quote_revision: quote_revision,
            session_customer: session.customer.as_deref(),
            mapped_customer,
            mapped_customer_branch_id,
            mapped_customer_environment,
            authenticated_branch_id: Some(authenticated_branch),
            authenticated_org_id: authenticated_org,
            quote_customer_account_branch_id: quote.customer_account_branch_id,
            quote_customer_account_org_id: quote.customer_account_org_id,
            quote_seller_branch_id: quote.seller_branch_id,
            quote_offer_id: quote.offer_id,
            quote_offer_revision: quote.offer_revision,
            quote_revision: quote.quote_revision,
            quote_status: quote.status,
            quote_valid_until: quote.valid_until,
            quote_currency: &quote.currency,
            quote_total_minor: quote.total_minor,
            quote_due_now_minor: quote.due_now_minor,
            quote_terms_version: &quote.terms_version,
            current_terms_version: crate::quote_service::CURRENT_TERMS_VERSION,
            order_id: order.order_id,
            order_quote_id: order.quote_id,
            order_quote_revision: order.quote_revision,
            order_offer_id: order.offer_id,
            order_offer_revision: order.offer_revision,
            order_seller_branch_id: order.seller_branch_id,
            order_currency: &order.currency,
            order_total_minor: order.total_minor,
            order_due_now_minor: order.due_now_minor,
            invoice_id: invoice.id,
            invoice_order_id: order.order_id,
            invoice_issuer_branch_id: invoice.branch_id,
            invoice_customer_branch_id: order.customer_account_branch_id,
            invoice_customer_org_id: order.customer_account_org_id,
            invoice_offer_id: order.offer_id,
            invoice_offer_revision: order.offer_revision,
            invoice_currency: &invoice.currency,
            invoice_total_minor: invoice_minor,
            invoice_amount_due_minor: due_minor,
            payment_account_provider_branch_id: profile.provider_branch_id,
            payment_account_reference: &profile.account_reference,
            payment_account_environment: mapped_customer_environment,
            expected_environment: mapped_customer_environment,
            settlement_account_reference: order.settlement_account_reference.as_deref().unwrap_or(""),
            processor_amount_minor: session.amount_total.ok_or_else(forbidden)?,
            processor_currency: session.currency.as_deref().ok_or_else(forbidden)?,
            processor_price_id: Some(&mapped_price.processor_price_id),
            mapped_processor_price_id: Some(&mapped_price.processor_price_id),
            mapped_processor_price_provider_branch_id: Some(mapped_price.provider_branch_id),
            mapped_processor_price_account_reference: Some(&mapped_price.account_reference),
            mapped_processor_price_environment: Some(mapped_customer_environment),
            mapped_processor_price_offer_revision: Some(mapped_price.offer_revision),
            now: chrono::Utc::now(),
        };
        if super::checkout_order_binding::verify_order_checkout(&binding).is_err() {
            tracing::warn!(invoice_id = %invoice_id, session_id = %session_id,
                "checkout_success rejected quote/order binding");
            return Err(forbidden());
        }
        Some(quote)
    } else {
        None
    };

    // Seller settlement scope (#4234): legacy sessions may only settle through
    // the configured processor environment/settlement account. Quote sessions
    // were already bound to their seller's own settlement profile above, so
    // one installation-wide account must not reject another seller's account.
    if super::checkout_binding::legacy_processor_scope_required(has_quote_metadata) {
        let configured_environment = std::env::var("GB_BILLING_ENVIRONMENT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "production".to_string());
        let configured_settlement = std::env::var("GB_STRIPE_SETTLEMENT_ACCOUNT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "default".to_string());
        let session_environment = session
            .metadata
            .as_ref()
            .and_then(|m| m.get("environment"))
            .map(String::as_str);
        let session_settlement = session
            .metadata
            .as_ref()
            .and_then(|m| m.get("settlement_account"))
            .map(String::as_str);
        if let Some(reason) = super::checkout_binding::processor_scope_failure(
            &configured_environment,
            &configured_settlement,
            session_environment,
            session_settlement,
        ) {
            tracing::warn!(
                invoice_id = %invoice_id,
                session_id = %session_id,
                reason,
                "checkout_success rejected settlement scope"
            );
            return Err(forbidden());
        }
    }

    Ok(verified)
}
