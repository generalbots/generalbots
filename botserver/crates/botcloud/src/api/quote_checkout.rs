//! Opaque-quote checkout (#4233): confirms the accepted offer revision,
//! creates one draft invoice under the seller/issuer, binds it to the order
//! and opens one processor session through the seller's settlement account.

use super::*;
use crate::quote_service::{
    global_quote_service, ConfirmQuoteRequest, InvoiceAttach, CURRENT_TERMS_VERSION,
};
use crate::settlement::global_settlement_registry;
use botbilling::commerce::{currency_exponent, from_minor_units, normalize_currency};
use chrono::{Duration, Utc};
use diesel::Connection as _;
use std::collections::HashMap;

#[derive(Debug, Deserialize, Default)]
pub(crate) struct OpaqueQuotePayload {
    #[serde(default)]
    pub quote_id: Option<Uuid>,
    #[serde(default)]
    pub quote_revision: Option<u32>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub expected_offer_revision: Option<u64>,
    #[serde(default)]
    pub voucher_remaining_uses: Option<u32>,
}

#[derive(QueryableByName)]
struct AccountOrgRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
}

fn account_org(conn: &mut diesel::PgConnection, branch: Uuid) -> Result<Uuid, (StatusCode, String)> {
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<AccountOrgRow>(conn)
        .map(|row| row.org_id)
        .map_err(|_| (StatusCode::FORBIDDEN, "no verified tenant organization".to_string()))
}

fn refusal(status: StatusCode, message: &str) -> (StatusCode, String) {
    (status, message.to_string())
}

/// Serialize the synchronous order/invoice commit. The guard is dropped before
/// any processor call so a double click or concurrent retry observes the
/// already-created order/invoice instead of issuing a second one.
fn checkout_commit_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

pub(crate) async fn handle_quote_checkout(
    service: Arc<SaasService>,
    headers: HeaderMap,
    body: CheckoutBody,
    opaque: OpaqueQuotePayload,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let quote_id = opaque
        .quote_id
        .ok_or_else(|| refusal(StatusCode::BAD_REQUEST, "missing quote_id"))?;
    let idempotency_key = opaque
        .idempotency_key
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| refusal(StatusCode::BAD_REQUEST, "missing idempotency_key"))?;
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    let account_branch = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::UNAUTHORIZED, e))?
        .ok_or_else(|| refusal(StatusCode::FORBIDDEN, "no verified tenant scope"))?;
    let account_org = account_org(&mut conn, account_branch)?;
    let commit_guard = checkout_commit_lock()
        .lock()
        .map_err(|_| refusal(StatusCode::INTERNAL_SERVER_ERROR, "checkout lock unavailable"))?;

    // Durable quote/order authority: a restarted server rehydrates the full
    // revision history and any order already bound to this idempotency key
    // before deciding whether this request is new or a retry.
    let (revisions, idempotency_order) = (
        crate::quote_service::load_quote_history(&mut conn, quote_id).map_err(|error| {
            refusal(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("quote lookup: {error}"),
            )
        })?,
        crate::quote_service::load_order_by_idempotency_key(&mut conn, idempotency_key.trim())
            .map_err(|error| {
                refusal(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("order lookup: {error}"),
                )
            })?,
    );
    let snapshot = {
        let mut quotes = global_quote_service().lock().map_err(|_| {
            refusal(StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable")
        })?;
        for revision in revisions {
            quotes.restore_quote(revision);
        }
        if let Some(order) = idempotency_order {
            quotes.restore_order(order);
        }
        quotes
            .get_quote(quote_id)
            .cloned()
            .ok_or_else(|| refusal(StatusCode::NOT_FOUND, "quote not found"))?
    };
    if snapshot.customer_account_branch_id != account_branch
        || snapshot.customer_account_org_id != account_org
    {
        return Err(refusal(
            StatusCode::FORBIDDEN,
            "quote belongs to another account",
        ));
    }
    if currency_exponent(&snapshot.currency).is_none() {
        return Err(refusal(
            StatusCode::BAD_REQUEST,
            "quote currency is not supported",
        ));
    }

    // A trial defers the recurring component. Only the remaining one-time
    // amount is charged at checkout, once regardless of the seat quantity.
    let initial_charge = initial_charge_for_quote(&snapshot)?;
    let (profile, processor_price) = {
        let registry = global_settlement_registry()
            .lock()
            .map_err(|_| refusal(StatusCode::INTERNAL_SERVER_ERROR, "settlement registry unavailable"))?;
        let profile = registry.profile_for(snapshot.seller_branch_id).cloned();
        let price = profile.as_ref().and_then(|profile| {
            registry
                .processor_price_for(
                    snapshot.seller_branch_id,
                    &profile.account_reference,
                    profile.environment,
                    snapshot.offer_id,
                    snapshot.offer_revision,
                    &snapshot.currency,
                    snapshot.period.as_str(),
                )
                .cloned()
        });
        (profile, price)
    };

    let quote_revision = opaque
        .quote_revision
        .unwrap_or(snapshot.quote_revision);
    let confirmation = {
        let mut quotes = global_quote_service()
            .lock()
            .map_err(|_| refusal(StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable"))?;
        let mut staged = quotes.clone();
        let confirmation = staged
            .confirm_quote(ConfirmQuoteRequest {
                quote_id,
                quote_revision,
                expected_offer_revision: opaque.expected_offer_revision,
                account_branch_id: account_branch,
                account_org_id: account_org,
                idempotency_key: &idempotency_key,
                current_terms_version: CURRENT_TERMS_VERSION,
                voucher_remaining_uses: opaque.voucher_remaining_uses,
                settlement_profile: profile.as_ref(),
                processor_price: processor_price.as_ref(),
                now: Utc::now(),
            })
            .map_err(|error| {
                refusal(
                    StatusCode::CONFLICT,
                    &format!("checkout refused: {error:?}"),
                )
            })?;
        if !confirmation.existing {
            // Accepted quote revision + draft order commit atomically; memory
            // only adopts the transition after PostgreSQL commits.
            conn.transaction::<(), diesel::result::Error, _>(|conn| {
                crate::quote_service::persist_quote_revision(conn, &confirmation.quote)?;
                crate::quote_service::persist_order(conn, &confirmation.order)?;
                botbilling::plans::persist_quote_snapshot(conn, &confirmation.quote)
            })
            .map_err(|error| {
                refusal(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("quote persistence: {error}"),
                )
            })?;
        }
        *quotes = staged;
        confirmation
    };
    if confirmation.existing && confirmation.order.invoice_id.is_some() {
        let existing_quote = confirmation.quote;
        let existing_order = confirmation.order;
        return Ok(Json(serde_json::json!({
            "status": "existing",
            "quote": existing_quote,
            "order": existing_order,
        })));
    }
    let quote = confirmation.quote;
    let mut order = confirmation.order;
    let now = Utc::now();

    // One draft invoice under the seller/issuer identity, reconciled directly
    // to the immutable quote revision and its minor-unit breakdown.
    let invoice_id = Uuid::new_v4();
    let invoice_number =
        botbilling::api_models::generate_invoice_number(&mut conn, quote.seller_branch_id);
    let (_issuer_org_id, issuer_bot_id) =
        botbilling::scope_for_branch(&mut conn, quote.seller_branch_id);
    let subtotal = from_minor_units(quote.subtotal_minor, &quote.currency)
        .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("subtotal: {e}")))?;
    let tax_amount = from_minor_units(quote.tax_minor, &quote.currency)
        .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("tax: {e}")))?;
    let discount_amount = from_minor_units(quote.discount_minor, &quote.currency)
        .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("discount: {e}")))?;
    let total = from_minor_units(quote.total_minor, &quote.currency)
        .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("total: {e}")))?;
    let amount_due = from_minor_units(quote.due_now_minor, &quote.currency)
        .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("amount_due: {e}")))?;
    let customer_name = body
        .organization_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| body.email.clone());
    let zero = botbilling::api_models::bd(0.0);
    let invoice = botbilling::api_models::BillingInvoice {
        id: invoice_id,
        // 6.5.16 branch-id isolation maps billing_invoices.org_id onto the
        // issuing branch; the seller branch owns both org_id and branch_id.
        org_id: quote.seller_branch_id,
        bot_id: issuer_bot_id,
        invoice_number,
        customer_id: Some(quote.customer_account_branch_id),
        customer_name: customer_name.clone(),
        customer_email: Some(body.email.clone()),
        customer_address: None,
        status: "draft".to_string(),
        issue_date: now.date_naive(),
        due_date: (now + Duration::days(30)).date_naive(),
        subtotal,
        tax_rate: zero.clone(),
        tax_amount,
        discount_percent: zero.clone(),
        discount_amount,
        total,
        amount_paid: zero.clone(),
        amount_due,
        currency: quote.currency.clone(),
        notes: Some(format!(
            "Quote {} rev {}; offer {} rev {}; seller {}",
            quote.quote_id,
            quote.quote_revision,
            quote.offer_code,
            quote.offer_revision,
            quote.seller_branch_id
        )),
        terms: Some(quote.terms_version.clone()),
        footer: None,
        paid_at: None,
        sent_at: None,
        voided_at: None,
        created_at: now,
        updated_at: now,
        branch_id: quote.seller_branch_id,
    };
    diesel::insert_into(botbilling::schema::billing_invoices::table)
        .values(&invoice)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert invoice: {e}")))?;
    for (index, line) in quote.lines.iter().enumerate() {
        let quantity = botbilling::api_models::bd(line.quantity as f64);
        let unit_price = from_minor_units(line.unit_amount_minor, &quote.currency)
            .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("line unit: {e}")))?;
        let amount = from_minor_units(line.amount_minor, &quote.currency)
            .map_err(|e| refusal(StatusCode::BAD_REQUEST, &format!("line amount: {e}")))?;
        let item = botbilling::api_models::BillingInvoiceItem {
            id: Uuid::new_v4(),
            invoice_id,
            product_id: line.source_product_id,
            description: line.description.clone(),
            quantity,
            unit_price,
            discount_percent: zero.clone(),
            tax_rate: zero.clone(),
            amount,
            sort_order: index as i32,
            created_at: now,
        };
        diesel::insert_into(botbilling::schema::billing_invoice_items::table)
            .values(&item)
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert item: {e}")))?;
    }

    order = {
        let mut quotes = global_quote_service()
            .lock()
            .map_err(|_| refusal(StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable"))?;
        let mut staged = quotes.clone();
        let updated = staged
            .attach_invoice(InvoiceAttach {
                order_id: order.order_id,
                invoice_id,
                issuer_branch_id: quote.seller_branch_id,
                customer_branch_id: quote.customer_account_branch_id,
                customer_org_id: quote.customer_account_org_id,
                offer_id: quote.offer_id,
                offer_revision: quote.offer_revision,
                currency: &quote.currency,
                total_minor: quote.total_minor,
                amount_due_minor: quote.due_now_minor,
            })
            .map_err(|error| {
                refusal(
                    StatusCode::CONFLICT,
                    &format!("invoice binding refused: {error:?}"),
                )
            })?;
        crate::quote_service::persist_order(&mut conn, &updated).map_err(|error| {
            refusal(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("order persistence: {error}"),
            )
        })?;
        *quotes = staged;
        updated
    };
    if let Err(error) = crate::integration::record_quote(&mut conn, &quote, Some(&order)) {
        tracing::warn!("Commercial order projection deferred: {error}");
    }
    // #4233 — release the pooled DB connection and commit lock before any
    // remote processor calls so Stripe latency never occupies the database.
    drop(commit_guard);
    drop(conn);

    // A trial/free transition has no processor session and needs no paid
    // settlement profile; only paid transitions open a session.
    let mut checkout_url: Option<String> = None;
    let mut session_id: Option<String> = None;
    if quote.due_now_minor > 0 {
        let profile = profile.ok_or_else(|| {
            refusal(
                StatusCode::CONFLICT,
                "checkout refused: settlement profile missing",
            )
        })?;
        let processor_price = processor_price.ok_or_else(|| {
            refusal(
                StatusCode::CONFLICT,
                "checkout refused: processor price missing",
            )
        })?;
        let stripe_customer = service
            .stripe
            .create_customer(botbilling::stripe_integration::CreateCustomerParams {
                email: body.email.clone(),
                name: Some(customer_name.clone()),
                organization_id: quote.customer_account_org_id,
                metadata: HashMap::new(),
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Stripe customer: {e}")))?;
        if let Err(error) = crate::payment_cards::persist_customer_mapping(
            &service,
            quote.customer_account_branch_id,
            &stripe_customer.id,
            &body.email,
        ) {
            tracing::warn!("Stripe customer mapping skipped for quote checkout: {error}");
        }
        let metadata = HashMap::from([
            ("invoice_id".to_string(), invoice_id.to_string()),
            ("quote_id".to_string(), quote.quote_id.to_string()),
            ("quote_revision".to_string(), quote.quote_revision.to_string()),
            ("offer_id".to_string(), quote.offer_id.to_string()),
            ("offer_revision".to_string(), quote.offer_revision.to_string()),
            ("plan".to_string(), quote.entitlement_plan.clone()),
            ("seller_branch_id".to_string(), quote.seller_branch_id.to_string()),
            ("settlement_account".to_string(), profile.account_reference.clone()),
            ("environment".to_string(), format!("{:?}", profile.environment).to_lowercase()),
            ("order_id".to_string(), order.order_id.to_string()),
            ("account_email".to_string(), body.email.clone()),
        ]);
        let session = service
            .stripe
            .create_checkout_session(botbilling::stripe_integration::CreateCheckoutSessionParams {
                customer_id: stripe_customer.id,
                quantity: quote.quantity,
                initial_charge,
                price_id: processor_price.processor_price_id.clone(),
                success_url: format!(
                    "{}/cloud/checkout/success?session_id={{CHECKOUT_SESSION_ID}}&invoice={}&quote={}",
                    service.config.base_url, invoice_id, quote.quote_id
                ),
                cancel_url: format!("{}/cloud/checkout/cancel", service.config.base_url),
                trial_days: if quote.trial_days > 0 {
                    Some(quote.trial_days)
                } else {
                    None
                },
                metadata,
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Stripe session: {e}")))?;
        let mut persist_conn = service
            .pool()
            .get()
            .map_err(|error| refusal(StatusCode::INTERNAL_SERVER_ERROR, &format!("DB: {error}")))?;
        order = {
            let mut quotes = global_quote_service()
                .lock()
                .map_err(|_| refusal(StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable"))?;
            let mut staged = quotes.clone();
            let updated = staged
                .bind_payment_session(
                    order.order_id,
                    quote.seller_branch_id,
                    &profile.account_reference,
                    profile.environment,
                    &session.id,
                )
                .map_err(|error| {
                    refusal(
                        StatusCode::CONFLICT,
                        &format!("payment session binding refused: {error:?}"),
                    )
                })?;
            crate::quote_service::persist_order(&mut persist_conn, &updated).map_err(|error| {
                refusal(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("order persistence: {error}"),
                )
            })?;
            *quotes = staged;
            updated
        };
        checkout_url = session.url;
        session_id = Some(session.id);
    }

    let currency = normalize_currency(&quote.currency);
    Ok(Json(serde_json::json!({
        "checkout_url": checkout_url,
        "session_id": session_id,
        "invoice_id": invoice_id,
        "order_id": order.order_id,
        "status": if checkout_url.is_some() { "redirecting" } else { "invoice_issued" },
        "invoice": {
            "id": invoice_id,
            "currency": currency,
            "subtotal_minor": quote.subtotal_minor,
            "tax_minor": quote.tax_minor,
            "discount_minor": quote.discount_minor,
            "total_minor": quote.total_minor,
            "amount_due_minor": quote.due_now_minor,
            "offer_code": quote.offer_code.clone(),
            "offer_revision": quote.offer_revision,
            "quantity": quote.quantity,
            "seller_branch_id": quote.seller_branch_id,
            "legal_issuer": quote.legal_issuer.clone(),
        },
        "quote": &quote,
        "order": &order,
    })))
}

pub(crate) fn initial_charge_for_quote(
    quote: &botbilling::commerce::QuoteSnapshot,
) -> Result<Option<(String, i64)>, (StatusCode, String)> {
    let invalid = || refusal(StatusCode::CONFLICT, "inconsistent checkout amounts");
    if quote.quantity <= 0 || quote.recurring_amount_minor < 0 || quote.due_now_minor < 0 {
        return Err(invalid());
    }
    if !quote.period.is_recurring() {
        return Ok(None);
    }
    let initial = quote.total_minor.checked_sub(quote.recurring_amount_minor).ok_or_else(invalid)?;
    let due = if quote.trial_days > 0 { initial } else { quote.total_minor };
    if initial < 0 || due != quote.due_now_minor {
        return Err(invalid());
    }
    Ok((initial > 0).then(|| (quote.currency.clone(), initial)))
}
