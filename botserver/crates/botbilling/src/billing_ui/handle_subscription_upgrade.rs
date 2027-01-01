use super::*;
use crate::api_models::{bd, BillingRecurring};
use crate::plans::{
    canonical_plan_id, display_label_for_plan, load_durable_quote, load_upgrade_evidence,
    load_upgrade_receipt, mark_quote_consumed, plan_standard_upgrade, verify_quote_against_published_offer,
    insert_upgrade_receipt, ActivationBasis, StandardUpgradeDecision, StandardUpgradeRequest,
    SubscriptionSnapshot, UpgradeEvidence, UpgradeReceipt, UpgradeRejection,
};
use crate::BillingPeriod;
use diesel::OptionalExtension;

fn parse_term(value: Option<&str>, fallback: &str) -> BillingPeriod {
    match value
        .unwrap_or(fallback)
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "yearly" | "annual" | "annually" | "year" => BillingPeriod::Yearly,
        _ => BillingPeriod::Monthly,
    }
}

fn parse_utc(value: Option<&str>) -> Option<DateTime<Utc>> {
    value.and_then(|raw| {
        DateTime::parse_from_rfc3339(raw)
            .ok()
            .map(|parsed| parsed.with_timezone(&Utc))
    })
}

fn snapshot_from_recurring(subscription: &BillingRecurring) -> SubscriptionSnapshot {
    let amount_minor = bd_to_f64(&subscription.amount).max(0.0).round() as u64;
    let plan_id = match crate::entitlements::resolve_plan_key_for_contract(
        subscription.plan_key.as_deref(),
        None,
        0,
    ) {
        Ok(plan_id) => plan_id,
        // Missing/unknown plan keys fail closed and are rejected as unknown
        // by the upgrade flow instead of falling back to description text.
        Err(_) => String::new(),
    };
    let description = subscription.description.as_deref().unwrap_or("").to_ascii_lowercase();
    let trial_end = if subscription.status == "trialing" {
        subscription
            .next_invoice_date
            .and_hms_opt(0, 0, 0)
            .map(|naive| chrono::DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
    } else {
        None
    };
    let previous_trial_end = if subscription.status != "trialing" && description.contains("trial") {
        subscription
            .start_date
            .and_hms_opt(0, 0, 0)
            .map(|naive| chrono::DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
    } else {
        None
    };
    SubscriptionSnapshot {
        subscription_id: subscription.id,
        org_id: subscription.org_id,
        branch_id: subscription.branch_id,
        plan_id,
        status: subscription.status.clone(),
        revision: subscription.updated_at,
        amount_minor,
        currency: subscription.currency.clone(),
        term: parse_term(Some(&subscription.frequency), "monthly"),
        trial_end,
        previous_trial_end,
    }
}

fn load_subscription(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    subscription_id: Option<Uuid>,
) -> Result<Option<BillingRecurring>, diesel::result::Error> {
    if let Some(id) = subscription_id {
        return billing_recurring::table
            .filter(billing_recurring::id.eq(id))
            .filter(billing_recurring::branch_id.eq(branch_id))
            .first::<BillingRecurring>(conn)
            .optional();
    }
    let rows: Vec<BillingRecurring> = billing_recurring::table
        .filter(billing_recurring::branch_id.eq(branch_id))
        .load(conn)?;
    let mut candidates: Vec<BillingRecurring> = rows
        .into_iter()
        .filter(|row| !matches!(row.status.as_str(), "cancelled" | "canceled"))
        .collect();
    if candidates.len() == 1 {
        Ok(candidates.pop())
    } else {
        Ok(None)
    }
}

fn rejection_message(reason: &UpgradeRejection) -> &'static str {
    match reason {
        UpgradeRejection::UnknownPlan => "Unknown plan",
        UpgradeRejection::NotAnUpgrade { .. } => "This transition is not an upgrade to Standard",
        UpgradeRejection::SubscriptionOutsideAccount { .. } => {
            "Subscription does not belong to this account"
        }
        UpgradeRejection::SubscriptionIdMismatch => "Subscription id does not match",
        UpgradeRejection::RevisionConflict { .. } => {
            "Subscription changed; reload and review the new price"
        }
        UpgradeRejection::QuoteExpired { .. } => "Quote expired; refresh the quote",
        UpgradeRejection::PriceNotPublished { .. } => {
            "This term and currency are not published for this seller"
        }
        UpgradeRejection::PlanHasNoFixedPrice => "Plan has no published fixed price",
        UpgradeRejection::EmptyIdempotencyKey => "Idempotency key is required",
        UpgradeRejection::IdempotencyKeyReused { .. } => {
            "Idempotency key was already used for another subscription"
        }
        UpgradeRejection::PaymentDeclined => {
            "Payment was declined; the previous plan remains active"
        }
        UpgradeRejection::TrialDecisionRequired => "Trial eligibility decision is required",
        UpgradeRejection::TrialVoucherRequired => {
            "A recorded trial voucher is required before starting a Standard trial"
        }
        UpgradeRejection::SettlementRequired => {
            "Payment settlement confirmation is required before activating Standard"
        }
        UpgradeRejection::SettlementMismatch => {
            "Recorded settlement does not match this quote"
        }
        UpgradeRejection::QuoteMismatch => "Quote does not match the selected offer",
    }
}

fn rejection_status(reason: &UpgradeRejection) -> StatusCode {
    match reason {
        UpgradeRejection::RevisionConflict { .. }
        | UpgradeRejection::QuoteExpired { .. }
        | UpgradeRejection::IdempotencyKeyReused { .. }
        | UpgradeRejection::PaymentDeclined
        | UpgradeRejection::TrialVoucherRequired
        | UpgradeRejection::SettlementRequired
        | UpgradeRejection::SettlementMismatch
        | UpgradeRejection::QuoteMismatch => StatusCode::CONFLICT,
        UpgradeRejection::SubscriptionOutsideAccount { .. }
        | UpgradeRejection::SubscriptionIdMismatch => StatusCode::FORBIDDEN,
        _ => StatusCode::BAD_REQUEST,
    }
}

fn error_response(status: StatusCode, message: &str) -> (StatusCode, serde_json::Value) {
    (
        status,
        serde_json::json!({ "success": false, "error": message }),
    )
}

fn replayed_response(receipt: &UpgradeReceipt) -> serde_json::Value {
    let mut stored = receipt.response.clone();
    if let Some(object) = stored.as_object_mut() {
        object.insert("replayed".to_string(), serde_json::Value::Bool(true));
    }
    stored
}

fn reuse_response(existing_subscription_id: Uuid) -> (StatusCode, serde_json::Value) {
    error_response(
        StatusCode::CONFLICT,
        rejection_message(&UpgradeRejection::IdempotencyKeyReused {
            existing_subscription_id,
        }),
    )
}

fn store_already_standard_receipt(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    idempotency_key: &str,
    subscription_id: Uuid,
    quote_id: Option<Uuid>,
    response: &serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    match insert_upgrade_receipt(
        conn,
        branch_id,
        idempotency_key,
        subscription_id,
        quote_id,
        "already_standard",
        response,
    ) {
        Ok(true) => (StatusCode::OK, response.clone()),
        Ok(false) => match load_upgrade_receipt(conn, branch_id, idempotency_key) {
            Ok(Some(receipt)) => resolve_loaded_receipt(receipt, subscription_id),
            Ok(None) => error_response(
                StatusCode::CONFLICT,
                "Idempotency receipt conflict; reload and retry",
            ),
            Err(e) => {
                tracing::error!("Failed to load upgrade receipt after conflict: {e}");
                error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to load upgrade receipt",
                )
            }
        },
        Err(e) => {
            tracing::error!("Failed to store upgrade receipt: {e}");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to store upgrade receipt",
            )
        }
    }
}

fn resolve_loaded_receipt(
    receipt: UpgradeReceipt,
    subscription_id: Uuid,
) -> (StatusCode, serde_json::Value) {
    if receipt.subscription_id != subscription_id {
        return reuse_response(receipt.subscription_id);
    }
    (StatusCode::OK, replayed_response(&receipt))
}

enum ApplyTxError {
    Diesel(diesel::result::Error),
    ReceiptConflict,
}

impl From<diesel::result::Error> for ApplyTxError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
    }
}

enum ApplyOutcome {
    Applied,
    Replay(serde_json::Value),
    Reused(Uuid),
    RevisionConflict,
}

pub(super) async fn handle_subscription_upgrade(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Json(req): Json<UpgradeRequest>,
) -> impl IntoResponse {
    let (status, body) = perform_subscription_upgrade(state, headers, req).await;
    (status, Json(body))
}

/// Single authenticated transition service for in-place Free -> Standard
/// upgrades (#4235). Both `/api/ui/billing/subscription/upgrade` and the legacy
/// admin endpoint call this function so routing, validation and durable
/// idempotency cannot drift.
pub(crate) async fn perform_subscription_upgrade(
    state: Arc<BillingApiState>,
    headers: HeaderMap,
    req: UpgradeRequest,
) -> (StatusCode, serde_json::Value) {
    let idempotency_key = match req
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        Some(key) if key.len() <= 255 => key.to_string(),
        Some(_) => {
            return error_response(StatusCode::BAD_REQUEST, "Idempotency key is too long")
        }
        None => {
            return error_response(
                StatusCode::BAD_REQUEST,
                rejection_message(&UpgradeRejection::EmptyIdempotencyKey),
            )
        }
    };
    let quote_id = req.quote_id.filter(|id| !id.is_nil());

    let Ok(mut conn) = state.pool.get() else {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable");
    };

    // Fail closed: a verified account branch is required. Never fall back to
    // a default bot branch on an upgrade write.
    let branch_id = match crate::scope::branch_from_jwt(&headers, &mut conn) {
        Some(branch_id) if !branch_id.is_nil() => branch_id,
        _ => {
            return error_response(
                StatusCode::UNAUTHORIZED,
                "A verified account session is required to change the plan",
            )
        }
    };

    let Some(canonical) = canonical_plan_id(&req.plan_id) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            rejection_message(&UpgradeRejection::UnknownPlan),
        );
    };
    if canonical != "shared" {
        return error_response(
            StatusCode::BAD_REQUEST,
            rejection_message(&UpgradeRejection::NotAnUpgrade {
                from: canonical.to_string(),
                to: canonical.to_string(),
            }),
        );
    }

    let subscription = match load_subscription(&mut conn, branch_id, req.subscription_id) {
        Ok(Some(subscription)) => subscription,
        Ok(None) => {
            let message = if req.subscription_id.is_some() {
                "Subscription not found for this account"
            } else {
                "An exact subscription_id is required for this account"
            };
            return error_response(StatusCode::NOT_FOUND, message);
        }
        Err(e) => {
            tracing::error!("Failed to load subscription for upgrade: {e}");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load subscription",
            );
        }
    };

    // Durable PostgreSQL receipt lookup, scoped by both branch and key.
    match load_upgrade_receipt(&mut conn, branch_id, &idempotency_key) {
        Ok(Some(receipt)) => return resolve_loaded_receipt(receipt, subscription.id),
        Ok(None) => {}
        Err(e) => {
            tracing::error!("Failed to load upgrade receipt: {e}");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load upgrade receipt",
            );
        }
    }

    let snapshot = snapshot_from_recurring(&subscription);
    if snapshot.is_on_standard() {
        let response = serde_json::json!({
            "success": true,
            "changed": false,
            "status": "already_standard",
            "plan_id": "shared",
            "plan_name": display_label_for_plan("shared"),
            "subscription_id": subscription.id,
            "amount_minor": snapshot.amount_minor,
            "currency": snapshot.currency,
            "message": "Subscription already uses Standard; no charge or trial was created"
        });
        return store_already_standard_receipt(
            &mut conn,
            branch_id,
            &idempotency_key,
            subscription.id,
            None,
            &response,
        );
    }
    let Some(quote_id) = quote_id else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "A server-priced quote_id is required",
        );
    };

    // Load the durable server quote by id; all pricing, term, currency and
    // expiry come from this row, never from client hints or default plans.
    let durable_quote = match load_durable_quote(&mut conn, quote_id) {
        Ok(Some(quote)) => quote,
        Ok(None) => {
            return error_response(StatusCode::NOT_FOUND, "Quote not found for this account")
        }
        Err(e) => {
            tracing::error!("Failed to load durable upgrade quote: {e}");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load quote",
            );
        }
    };
    if durable_quote.customer_account_branch_id != branch_id
        || (subscription.org_id != Uuid::nil()
            && durable_quote.customer_account_org_id != subscription.org_id)
    {
        return error_response(
            StatusCode::FORBIDDEN,
            rejection_message(&UpgradeRejection::QuoteMismatch),
        );
    }
    if Utc::now() >= durable_quote.valid_until {
        let reason = UpgradeRejection::QuoteExpired {
            expired_at: durable_quote.valid_until,
        };
        return error_response(rejection_status(&reason), rejection_message(&reason));
    }
    // Verify the quote against the seller's persisted published offer revision.
    match verify_quote_against_published_offer(&mut conn, &durable_quote) {
        Ok(Ok(())) => {}
        Ok(Err(reason)) => {
            return error_response(rejection_status(&reason), rejection_message(&reason))
        }
        Err(e) => {
            tracing::error!("Failed to verify published offer for upgrade quote: {e}");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to verify quote",
            );
        }
    }
    let server_quote = match durable_quote.to_server_quote() {
        Ok(quote) => quote,
        Err(reason) => return error_response(rejection_status(&reason), rejection_message(&reason)),
    };
    let evidence: UpgradeEvidence = match load_upgrade_evidence(&mut conn, quote_id, branch_id) {
        Ok(evidence) => evidence,
        Err(e) => {
            tracing::error!("Failed to load upgrade activation evidence: {e}");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load settlement evidence",
            );
        }
    };

    let expected_revision = match req.expected_revision.as_deref() {
        Some(raw) => match parse_utc(Some(raw)) {
            Some(value) => value,
            None => {
                return error_response(StatusCode::BAD_REQUEST, "Invalid expected_revision")
            }
        },
        None => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected_revision is required; reload the subscription before upgrading",
            )
        }
    };
    let term = match req.term.as_deref() {
        Some(raw) => parse_term(Some(raw), &subscription.frequency),
        None => server_quote.term,
    };
    let currency = req
        .currency
        .clone()
        .unwrap_or_else(|| server_quote.currency.clone());
    let upgrade_request = StandardUpgradeRequest {
        account_branch_id: branch_id,
        subscription_id: subscription.id,
        expected_revision: expected_revision.clone(),
        requested_plan_id: req.plan_id.clone(),
        term,
        currency,
        quote_id: Some(quote_id),
        idempotency_key: idempotency_key.clone(),
        now: Utc::now(),
    };

    match plan_standard_upgrade(&snapshot, &upgrade_request, &server_quote, &evidence) {
        StandardUpgradeDecision::AlreadyStandard(continuity) => {
            let response = serde_json::json!({
                "success": true,
                "changed": false,
                "status": "already_standard",
                "plan_id": "shared",
                "plan_name": display_label_for_plan("shared"),
                "subscription_id": continuity.subscription_id,
                "amount_minor": continuity.amount_minor,
                "currency": continuity.currency,
                "message": "Subscription already uses Standard; no charge or trial was created"
            });
            store_already_standard_receipt(
                &mut conn,
                branch_id,
                &idempotency_key,
                continuity.subscription_id,
                Some(quote_id),
                &response,
            )
        }
        StandardUpgradeDecision::Rejected(reason) => {
            error_response(rejection_status(&reason), rejection_message(&reason))
        }
        StandardUpgradeDecision::Apply(mutation) => {
            if matches!(
                &mutation.activation,
                ActivationBasis::SettlementConfirmed { .. }
            ) {
                return error_response(
                    StatusCode::PAYMENT_REQUIRED,
                    "Payment confirmation is required before activating Standard; complete checkout for this quote first",
                );
            }
            let frequency = match mutation.term {
                BillingPeriod::Yearly => "yearly",
                BillingPeriod::Monthly => "monthly",
            };
            let description = match &mutation.activation {
                ActivationBasis::EligibleTrial { trial_days, .. } => {
                    format!("shared - {trial_days} Day Trial")
                }
                _ => format!("Assinatura shared - {frequency}"),
            };
            let end_date = match &mutation.activation {
                ActivationBasis::EligibleTrial { .. } => mutation
                    .trial_end
                    .as_ref()
                    .map(|trial_end| trial_end.date_naive()),
                _ => subscription.end_date,
            };
            let response = serde_json::json!({
                "success": true,
                "changed": true,
                "status": "applied",
                "plan_id": "shared",
                "plan_name": display_label_for_plan("shared"),
                "subscription_id": mutation.subscription_id,
                "subscription_status": mutation.status,
                "amount_minor": mutation.amount_minor,
                "currency": mutation.currency,
                "next_invoice_at": mutation.next_invoice_at.to_rfc3339(),
                "revision": mutation.new_revision.to_rfc3339(),
                "message": "Subscription upgraded in place"
            });
            let tx_response = response.clone();
            let outcome = conn.transaction::<ApplyOutcome, ApplyTxError, _>(|tx| {
                let updated = diesel::update(
                    billing_recurring::table
                        .filter(billing_recurring::id.eq(mutation.subscription_id))
                        .filter(billing_recurring::branch_id.eq(branch_id))
                        .filter(billing_recurring::updated_at.eq(expected_revision)),
                )
                .set((
                    billing_recurring::amount.eq(bd(mutation.amount_minor as f64)),
                    billing_recurring::currency.eq(mutation.currency.clone()),
                    billing_recurring::frequency.eq(frequency),
                    billing_recurring::interval_count.eq(subscription.interval_count),
                    billing_recurring::status.eq(mutation.status.clone()),
                    billing_recurring::description.eq(Some(description.clone())),
                    billing_recurring::next_invoice_date.eq(mutation.next_invoice_at.date_naive()),
                    billing_recurring::end_date.eq(end_date),
                    billing_recurring::plan_key.eq(Some(mutation.to_plan_id.clone())),
                    billing_recurring::updated_at.eq(mutation.new_revision.clone()),
                ))
                .execute(tx)?;
                if updated > 0 {
                    if !insert_upgrade_receipt(
                        tx,
                        branch_id,
                        &idempotency_key,
                        mutation.subscription_id,
                        Some(quote_id),
                        "applied",
                        &tx_response,
                    )? {
                        return Err(ApplyTxError::ReceiptConflict);
                    }
                    mark_quote_consumed(tx, quote_id, mutation.new_revision.clone())?;
                    return Ok(ApplyOutcome::Applied);
                }
                // A racing writer may have committed the same idempotency key.
                if let Some(receipt) = load_upgrade_receipt(tx, branch_id, &idempotency_key)? {
                    if receipt.subscription_id == mutation.subscription_id {
                        return Ok(ApplyOutcome::Replay(replayed_response(&receipt)));
                    }
                    return Ok(ApplyOutcome::Reused(receipt.subscription_id));
                }
                Ok(ApplyOutcome::RevisionConflict)
            });

            match outcome {
                Ok(ApplyOutcome::Applied) => (StatusCode::OK, response),
                Ok(ApplyOutcome::Replay(stored)) => (StatusCode::OK, stored),
                Ok(ApplyOutcome::Reused(existing)) => reuse_response(existing),
                Ok(ApplyOutcome::RevisionConflict) => error_response(
                    StatusCode::CONFLICT,
                    "Subscription changed in another tab; reload and review the offer",
                ),
                Err(ApplyTxError::ReceiptConflict) => {
                    match load_upgrade_receipt(&mut conn, branch_id, &idempotency_key) {
                        Ok(Some(receipt)) => resolve_loaded_receipt(receipt, subscription.id),
                        Ok(None) => error_response(
                            StatusCode::CONFLICT,
                            "Subscription changed in another tab; reload and review the offer",
                        ),
                        Err(e) => {
                            tracing::error!("Failed to load upgrade receipt after conflict: {e}");
                            error_response(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                "Failed to load upgrade receipt",
                            )
                        }
                    }
                }
                Err(ApplyTxError::Diesel(e)) => {
                    tracing::error!("Failed to upgrade subscription: {e}");
                    error_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Failed to upgrade subscription",
                    )
                }
            }
        }
    }
}
