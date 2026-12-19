use super::*;
use crate::api_models::{bd, BillingRecurring};
use crate::plans::{
    canonical_plan_id, display_label_for_plan, infer_plan_id_from_recurring, plan_standard_upgrade,
    ActivationBasis, StandardUpgradeDecision, StandardUpgradeRequest, SubscriptionSnapshot,
    UpgradeRejection,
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
    let plan_id = infer_plan_id_from_recurring(subscription.description.as_deref(), amount_minor);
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
        UpgradeRejection::QuoteMismatch => "Quote does not match the selected offer",
    }
}

pub(super) async fn handle_subscription_upgrade(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Json(req): Json<UpgradeRequest>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Json(serde_json::json!({
            "success": false,
            "error": "Database unavailable"
        }));
    };

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));

    let subscription = match load_subscription(&mut conn, branch_id, req.subscription_id) {
        Ok(Some(subscription)) => subscription,
        Ok(None) => {
            return Json(serde_json::json!({
                "success": false,
                "error": if req.subscription_id.is_some() {
                    "Subscription not found for this account"
                } else {
                    "An exact subscription_id is required for this account"
                }
            }));
        }
        Err(e) => {
            tracing::error!("Failed to load subscription for upgrade: {e}");
            return Json(serde_json::json!({
                "success": false,
                "error": "Failed to load subscription"
            }));
        }
    };

    let Some(canonical) = canonical_plan_id(&req.plan_id) else {
        return Json(serde_json::json!({
            "success": false,
            "error": rejection_message(&UpgradeRejection::UnknownPlan)
        }));
    };
    if canonical != "shared" {
        return Json(serde_json::json!({
            "success": false,
            "error": rejection_message(&UpgradeRejection::NotAnUpgrade {
                from: subscription.description.clone().unwrap_or_default(),
                to: canonical.to_string(),
            })
        }));
    }

    let config = crate::default_product_config();
    let Some(plan) = config.plans.get(canonical) else {
        return Json(serde_json::json!({
            "success": false,
            "error": rejection_message(&UpgradeRejection::UnknownPlan)
        }));
    };

    let expected_revision = match req.expected_revision.as_deref() {
        Some(raw) => match parse_utc(Some(raw)) {
            Some(value) => value,
            None => {
                return Json(serde_json::json!({
                    "success": false,
                    "error": "Invalid expected_revision"
                }));
            }
        },
        None => subscription.updated_at,
    };
    let quote_expires_at = match req.quote_expires_at.as_deref() {
        Some(raw) => match parse_utc(Some(raw)) {
            Some(value) => Some(value),
            None => {
                return Json(serde_json::json!({
                    "success": false,
                    "error": "Invalid quote_expires_at"
                }));
            }
        },
        None => None,
    };

    let snapshot = snapshot_from_recurring(&subscription);
    let term = parse_term(req.term.as_deref(), &subscription.frequency);
    let currency = req
        .currency
        .clone()
        .unwrap_or_else(|| subscription.currency.clone());
    let idempotency_key = req.idempotency_key.clone().unwrap_or_else(|| {
        format!(
            "upgrade:{}:{}",
            subscription.id,
            expected_revision.timestamp()
        )
    });
    let upgrade_request = StandardUpgradeRequest {
        account_branch_id: branch_id,
        subscription_id: subscription.id,
        expected_revision: expected_revision.clone(),
        requested_plan_id: req.plan_id.clone(),
        term,
        currency,
        quote_id: req.quote_id,
        quote_expires_at,
        idempotency_key,
        now: Utc::now(),
    };

    match plan_standard_upgrade(plan, &snapshot, &upgrade_request) {
        StandardUpgradeDecision::AlreadyStandard(continuity) => Json(serde_json::json!({
            "success": true,
            "changed": false,
            "status": "already_standard",
            "plan_id": "shared",
            "plan_name": display_label_for_plan("shared"),
            "subscription_id": continuity.subscription_id,
            "amount_minor": continuity.amount_minor,
            "currency": continuity.currency,
            "message": "Subscription already uses Standard; no charge or trial was created"
        })),
        StandardUpgradeDecision::Rejected(reason) => Json(serde_json::json!({
            "success": false,
            "error": rejection_message(&reason),
        })),
        StandardUpgradeDecision::Apply(mutation) => {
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
                billing_recurring::description.eq(Some(description)),
                billing_recurring::next_invoice_date.eq(mutation.next_invoice_at.date_naive()),
                billing_recurring::end_date.eq(end_date),
                billing_recurring::updated_at.eq(mutation.new_revision.clone()),
            ))
            .execute(&mut conn);

            match updated {
                Ok(rows) if rows > 0 => Json(serde_json::json!({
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
                })),
                Ok(_) => Json(serde_json::json!({
                    "success": false,
                    "error": "Subscription changed in another tab; reload and review the offer"
                })),
                Err(e) => {
                    tracing::error!("Failed to upgrade subscription: {e}");
                    Json(serde_json::json!({
                        "success": false,
                        "error": "Failed to upgrade subscription"
                    }))
                }
            }
        }
    }
}
