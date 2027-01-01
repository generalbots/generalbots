//! Reviewer correction and idempotent retry actions with append-only audit.

use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::json;
use uuid::Uuid;

use super::model::{
    decimal_to_minor, minor_to_decimal, normalize_currency, same_currency, status_is_void,
    ReconError, ReconEvent, RetryOutcome, TargetInvoiceState,
};
use super::rules::decide_retry;
use super::store::{
    ensure_schema, insert_audit, load_audit, load_event, load_event_for_update, load_postings,
    load_target_invoice, target_invoice_state, PostingRow,
};

pub(crate) struct ActionPayload {
    pub event: ReconEvent,
    pub audit: Vec<super::records::AuditRow>,
    pub postings: Vec<PostingRow>,
    pub outcome: String,
}

pub(crate) struct ReviewParams<'a> {
    pub branch_id: Uuid,
    pub event_id: Uuid,
    pub actor: &'a str,
    pub action: &'a str,
    pub target_invoice_id: Option<Uuid>,
    pub target_subscription_id: Option<Uuid>,
    pub reason: &'a str,
    pub idempotency_key: Option<&'a str>,
}

fn clean_reason(raw: &str) -> Result<String, ReconError> {
    let reason = raw.trim();
    if reason.is_empty() {
        return Err(ReconError::bad_request(
            "an audit reason is required for corrective reconciliation actions",
        ));
    }
    Ok(reason.chars().take(500).collect())
}

fn payload(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Uuid,
    outcome: &str,
) -> Result<ActionPayload, ReconError> {
    let event = load_event(conn, branch_id, event_id)?
        .ok_or_else(|| ReconError::not_found("reconciliation event not found"))?;
    let audit = load_audit(conn, branch_id, event_id)?;
    let postings = load_postings(conn, branch_id, event_id)?;
    Ok(ActionPayload {
        event,
        audit,
        postings,
        outcome: outcome.to_string(),
    })
}

pub(crate) fn review_event(
    conn: &mut PgConnection,
    params: &ReviewParams<'_>,
) -> Result<ActionPayload, ReconError> {
    ensure_schema(conn)?;
    let action = params.action.trim().to_ascii_lowercase();
    let reason = clean_reason(params.reason)?;
    let idempotency_key = params
        .idempotency_key
        .map(str::trim)
        .filter(|value| !value.is_empty());

    conn.transaction::<ActionPayload, ReconError, _>(|tx| {
        if let Some(key) = idempotency_key {
            if let Some(existing) = super::store::audit_by_idempotency(tx, params.branch_id, key)?
            {
                if existing.event_id != Some(params.event_id) {
                    return Err(ReconError::conflict(
                        "idempotency key was already used for a different reconciliation event",
                    ));
                }
                return payload(tx, params.branch_id, params.event_id, "idempotent_replay");
            }
        }
        let event = load_event_for_update(tx, params.branch_id, params.event_id)?
            .ok_or_else(|| ReconError::not_found("reconciliation event not found"))?;
        if event.state.eq_ignore_ascii_case("applied") {
            return Err(ReconError::conflict(
                "an applied reconciliation event cannot be reviewed again",
            ));
        }
        let (audit_action, next_state) = match action.as_str() {
            "correct" | "approve_mapping" | "assign" => {
                if params.target_invoice_id.is_none() && params.target_subscription_id.is_none() {
                    return Err(ReconError::bad_request(
                        "a target invoice or subscription is required to correct the mapping",
                    ));
                }
                if let Some(invoice_id) = params.target_invoice_id {
                    let invoice = load_target_invoice(tx, params.branch_id, invoice_id)?
                        .ok_or_else(|| {
                            ReconError::not_found("target invoice not found in this seller scope")
                        })?;
                    if invoice.org_id != event.org_id {
                        return Err(ReconError::not_found("target invoice not found in this seller scope"));
                    }
                    if !same_currency(&invoice.currency, &event.currency) {
                        return Err(ReconError::bad_request(
                            "target invoice currency does not match the provider event",
                        ));
                    }
                    if status_is_void(&invoice.status) {
                        return Err(ReconError::bad_request(
                            "a void invoice cannot be selected as reconciliation target",
                        ));
                    }
                }
                if let Some(subscription_id) = params.target_subscription_id {
                    #[derive(diesel::QueryableByName)]
                    struct SubRow {
                        #[diesel(sql_type = diesel::sql_types::Varchar)]
                        currency: String,
                    }
                    let subscription = diesel::sql_query(
                        "SELECT currency FROM billing_recurring \
                         WHERE id = $1 AND branch_id = $2 LIMIT 1",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(subscription_id)
                    .bind::<diesel::sql_types::Uuid, _>(params.branch_id)
                    .get_result::<SubRow>(tx)
                    .optional()?;
                    let Some(subscription) = subscription else {
                        return Err(ReconError::not_found(
                            "target subscription not found in this seller scope",
                        ));
                    };
                    if !same_currency(&subscription.currency, &event.currency) {
                        return Err(ReconError::bad_request(
                            "target subscription currency does not match the provider event",
                        ));
                    }
                }
                diesel::sql_query(
                    "UPDATE billing_reconciliation_events \
                     SET state = 'retryable', reason_code = 'corrected_pending_retry', \
                         reason = $3, correction_invoice_id = $4, \
                         correction_subscription_id = $5, corrected_by = $6, \
                         corrected_at = NOW(), correction_reason = $3, updated_at = NOW() \
                     WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(params.event_id)
                .bind::<diesel::sql_types::Uuid, _>(params.branch_id)
                .bind::<diesel::sql_types::Text, _>(&reason)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(
                    params.target_invoice_id,
                )
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(
                    params.target_subscription_id,
                )
                .bind::<diesel::sql_types::Text, _>(params.actor)
                .execute(tx)?;
                ("review.corrected", "retryable")
            }
            "dismiss" | "reject" | "needs_review" => {
                diesel::sql_query(
                    "UPDATE billing_reconciliation_events \
                     SET state = 'needs_review', reason_code = 'reviewer_held', \
                         reason = $3, updated_at = NOW() \
                     WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(params.event_id)
                .bind::<diesel::sql_types::Uuid, _>(params.branch_id)
                .bind::<diesel::sql_types::Text, _>(&reason)
                .execute(tx)?;
                ("review.needs_review", "needs_review")
            }
            _ => {
                return Err(ReconError::bad_request(
                    "action must be correct, dismiss or needs_review",
                ));
            }
        };
        insert_audit(
            tx,
            params.branch_id,
            Some(params.event_id),
            None,
            audit_action,
            params.actor,
            &reason,
            Some(event.state.as_str()),
            Some(next_state),
            &json!({
                "target_invoice_id": params.target_invoice_id,
                "target_subscription_id": params.target_subscription_id,
                "correction_reason": reason,
            }),
            idempotency_key,
        )?;
        payload(tx, params.branch_id, params.event_id, next_state)
    })
}

pub(crate) fn retry_event(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Uuid,
    actor: &str,
    reason_raw: &str,
    idempotency_key: Option<&str>,
) -> Result<ActionPayload, ReconError> {
    ensure_schema(conn)?;
    let reason = clean_reason(reason_raw)?;
    let request_key = idempotency_key
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    conn.transaction::<ActionPayload, ReconError, _>(|tx| {
        let event = load_event_for_update(tx, branch_id, event_id)?
            .ok_or_else(|| ReconError::not_found("reconciliation event not found"))?;
        if event.state.eq_ignore_ascii_case("applied") {
            let outcome = if load_postings(tx, branch_id, event_id)?.is_empty() {
                "already_applied_no_posting"
            } else {
                "already_applied"
            };
            return payload(tx, branch_id, event_id, outcome);
        }
        if !event.state.eq_ignore_ascii_case("retryable") {
            return Err(ReconError::conflict(
                "correct the event mapping before retrying; only retryable events can post",
            ));
        }
        if event.correction_invoice_id.is_none() && event.correction_subscription_id.is_none() {
            return Err(ReconError::conflict(
                "a reviewer correction is required before retry",
            ));
        }

        let invoice_state: Option<TargetInvoiceState> = match event.correction_invoice_id {
            Some(invoice_id) => {
                let row = load_target_invoice(tx, branch_id, invoice_id)?.ok_or_else(|| {
                    ReconError::not_found("corrected target invoice no longer exists in this scope")
                })?;
                Some(target_invoice_state(&row))
            }
            None => None,
        };

        let decision = decide_retry(&event, invoice_state.as_ref());
        match decision {
            RetryOutcome::NeedsReview(code) => {
                return Err(ReconError::conflict(format!(
                    "retry is not safe without further review: {code}"
                )));
            }
            RetryOutcome::AlreadyApplied => {
                diesel::sql_query(
                    "UPDATE billing_reconciliation_events SET state = 'applied', reason = $3, \
                     updated_at = NOW() WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(event_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Text, _>(&reason)
                .execute(tx)?;
                insert_audit(
                    tx,
                    branch_id,
                    Some(event_id),
                    None,
                    "retry.already_applied",
                    actor,
                    &reason,
                    Some(event.state.as_str()),
                    Some("applied"),
                    &json!({"outcome": "already_applied"}),
                    request_key.as_deref(),
                )?;
                return payload(tx, branch_id, event_id, "already_applied");
            }
            RetryOutcome::IgnoredStale => {
                diesel::sql_query(
                    "UPDATE billing_reconciliation_events SET state = 'applied', reason = $3, \
                     reason_code = 'ignored_stale', updated_at = NOW() \
                     WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(event_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Text, _>(&reason)
                .execute(tx)?;
                insert_audit(
                    tx,
                    branch_id,
                    Some(event_id),
                    None,
                    "retry.stale_ignored",
                    actor,
                    &reason,
                    Some(event.state.as_str()),
                    Some("applied"),
                    &json!({
                        "outcome": "ignored_stale",
                        "settled_invoice_unchanged": true,
                    }),
                    request_key.as_deref(),
                )?;
                return payload(tx, branch_id, event_id, "ignored_stale");
            }
            RetryOutcome::Applied {
                posting_kind,
                amount_minor,
                effect_key,
            } => {
                let posting_id = Uuid::new_v4();
                let posting_key = format!("retry:{}", event.id);
                let currency_code = normalize_currency(&event.currency);
                let amount_bd = crate::payment_posting::bd_from_minor(amount_minor);
                let inserted = diesel::sql_query(
                    "INSERT INTO billing_reconciliation_postings \
                     (id, branch_id, event_id, idempotency_key, effect_key, posting_kind, amount, \
                      currency, invoice_id, subscription_id, actor, reason, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NOW()) \
                     ON CONFLICT DO NOTHING",
                )
                .bind::<diesel::sql_types::Uuid, _>(posting_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Uuid, _>(event_id)
                .bind::<diesel::sql_types::Text, _>(&posting_key)
                .bind::<diesel::sql_types::Text, _>(&effect_key)
                .bind::<diesel::sql_types::Varchar, _>(posting_kind)
                .bind::<diesel::sql_types::Numeric, _>(&amount_bd)
                .bind::<diesel::sql_types::Varchar, _>(currency_code.as_str())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(
                    event.correction_invoice_id,
                )
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(
                    event.correction_subscription_id,
                )
                .bind::<diesel::sql_types::Text, _>(actor)
                .bind::<diesel::sql_types::Text, _>(&reason)
                .execute(tx)?;
                let posting = load_posting_by_keys(tx, branch_id, &effect_key, &posting_key)?
                    .ok_or_else(|| {
                        ReconError::api(
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            "posting missing after retry insert",
                        )
                    })?;
                let (audit_action, outcome) = if inserted > 0 {
                    ("retry.posted", "applied")
                } else if posting.event_id == event.id {
                    ("retry.idempotent_replay", "already_applied")
                } else {
                    ("retry.duplicate_effect_ignored", "already_applied")
                };
                diesel::sql_query(
                    "UPDATE billing_reconciliation_events SET state = 'applied', \
                     reason = $3, reason_code = $4, updated_at = NOW() \
                     WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(event_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Text, _>(&reason)
                .bind::<diesel::sql_types::Varchar, _>(
                    if inserted > 0 { "applied" } else { "duplicate_effect" },
                )
                .execute(tx)?;
                insert_audit(
                    tx,
                    branch_id,
                    Some(event_id),
                    Some(posting.id),
                    audit_action,
                    actor,
                    &reason,
                    Some(event.state.as_str()),
                    Some("applied"),
                    &json!({
                        "posting_id": posting.id,
                        "posting_kind": posting.posting_kind,
                        "effect_key": effect_key,
                        "amount": minor_to_decimal(decimal_to_minor(&posting.amount)),
                        "currency": posting.currency,
                        "invoice_id": posting.invoice_id,
                        "subscription_id": posting.subscription_id,
                        "duplicate_of_event": if posting.event_id == event.id { None } else { Some(posting.event_id) },
                    }),
                    request_key.as_deref(),
                )?;
                payload(tx, branch_id, event_id, outcome)
            }
        }
    })
}

fn load_posting_by_keys(
    conn: &mut PgConnection,
    branch_id: Uuid,
    effect_key: &str,
    idempotency_key: &str,
) -> Result<Option<PostingRow>, ReconError> {
    let row = diesel::sql_query(
        "SELECT id, branch_id, event_id, idempotency_key, effect_key, posting_kind, amount, \
                currency, invoice_id, subscription_id, actor, reason, created_at \
         FROM billing_reconciliation_postings \
         WHERE branch_id = $1 AND (effect_key = $2 OR idempotency_key = $3) \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(effect_key)
    .bind::<diesel::sql_types::Text, _>(idempotency_key)
    .get_result::<PostingRow>(conn)
    .optional()?;
    Ok(row)
}
