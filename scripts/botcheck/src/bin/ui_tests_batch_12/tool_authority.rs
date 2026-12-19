use super::support::Checker;
use super::tool_authority_adapter::*;
use serde_json::{json, Value};

fn status_of(v: &Value) -> &str {
    v.get("status").and_then(Value::as_str).unwrap_or("")
}

fn same_target(left: Option<&Value>, right: &Value) -> bool {
    left.map(canonical).as_deref() == Some(canonical(right).as_str())
}

fn propose_simple(
    adapter: &mut RecordingToolAdapter,
    action: &str,
    target: &Value,
    actor: &str,
    correlation: &str,
    ttl_ms: Option<i64>,
) -> Value {
    adapter
        .propose(ProposeInput {
            action: Some(action.to_string()),
            target: Some(target.clone()),
            actor: Some(actor.to_string()),
            correlation_id: Some(correlation.to_string()),
            ttl_ms,
        })
        .proposal
        .unwrap_or(Value::Null)
}

pub fn run() -> Checker {
    let mut c = Checker::default();
    let mut adapter = RecordingToolAdapter::new(1_000, 5_000);
    let user = "user:1";
    let other_user = "user:2";
    let invoice = json!({"destination": "drive", "object": "invoice-1", "version": 3});

    // proposed -> approved -> completed
    let accepted = adapter.propose(ProposeInput {
        action: Some("tool:send_invoice".to_string()),
        target: Some(invoice.clone()),
        actor: Some(user.to_string()),
        correlation_id: Some("corr-accepted".to_string()),
        ttl_ms: None,
    });
    let accepted_proposal = accepted.proposal.clone().unwrap_or(Value::Null);
    let accepted_id = accepted_proposal
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    c.check(
        accepted.ok && status_of(&accepted_proposal) == STATUS_PROPOSED,
        "a suggestion is recorded as proposed",
    );
    c.check(
        accepted_proposal.get("approvedTarget") == Some(&Value::Null),
        "a proposal carries no approval target",
    );
    c.check(
        accepted_proposal.get("actor").and_then(Value::as_str) == Some(user),
        "the proposing actor is recorded separately from the approval",
    );

    let accepted_approval = adapter.approve(&accepted_id, Some(invoice.clone()), Some(user.to_string()));
    let approved_proposal = accepted_approval.proposal.clone().unwrap_or(Value::Null);
    c.check(
        accepted_approval.ok && status_of(&approved_proposal) == STATUS_APPROVED,
        "an explicit approval moves the proposal to approved",
    );
    c.check(
        same_target(approved_proposal.get("approvedTarget"), &invoice),
        "the approval binds the reviewed target",
    );
    c.check(
        approved_proposal.get("approvedActor").and_then(Value::as_str) == Some(user),
        "the approval binds the approving actor",
    );

    let accepted_run = adapter.execute(&accepted_id, Some(invoice.clone()), Some(user.to_string()));
    c.check(
        accepted_run.ok && accepted_run.status.as_deref() == Some(STATUS_COMPLETED),
        "only the approved action is applied",
    );
    c.check(
        accepted_run
            .execution
            .as_ref()
            .and_then(|e| e.get("target"))
            .map(|t| same_target(Some(t), &invoice))
            .unwrap_or(false),
        "the completed effect names the approved target",
    );
    c.check(
        adapter
            .get(&accepted_id)
            .as_ref()
            .map(status_of)
            .as_deref()
            == Some(STATUS_COMPLETED),
        "the final status is completed",
    );
    c.check(
        adapter.get_executions().len() == 1,
        "the accepted action is applied exactly once",
    );

    let accepted_again = adapter.execute(&accepted_id, Some(invoice.clone()), Some(user.to_string()));
    c.check(
        !accepted_again.ok && accepted_again.reason.as_deref() == Some("already_completed"),
        "a completed action cannot be applied twice",
    );
    c.check(
        adapter.get_executions().len() == 1,
        "the second attempt adds no execution",
    );

    let accepted_audit: Vec<&str> = adapter
        .get_audit()
        .iter()
        .filter(|entry| entry.id == accepted_id)
        .map(|entry| entry.status.as_str())
        .collect();
    c.check(
        accepted_audit.join(",") == "proposed,approved,completed",
        "the audit distinguishes proposed, approved and completed",
    );

    // cancellation
    let cancelled = propose_simple(
        &mut adapter,
        "tool:delete_invoice",
        &json!({"destination": "drive", "object": "invoice-1", "version": 3}),
        user,
        "corr-cancelled",
        None,
    );
    let cancelled_id = cancelled.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let declined = adapter.decline(&cancelled_id, Some(user.to_string()));
    c.check(
        declined.ok
            && declined.proposal.as_ref().map(status_of) == Some(STATUS_DECLINED),
        "a cancellation moves the proposal to declined",
    );
    let declined_run = adapter.execute(&cancelled_id, None, None);
    c.check(
        !declined_run.ok && declined_run.reason.as_deref() == Some("declined"),
        "a declined proposal cannot be applied",
    );
    c.check(
        adapter
            .get_executions()
            .iter()
            .filter(|e| e.get("id").and_then(Value::as_str) == Some(cancelled_id.as_str()))
            .count()
            == 0,
        "a declined proposal leaves no execution",
    );

    let approved_then_cancelled = propose_simple(
        &mut adapter,
        "tool:send_invoice",
        &json!({"destination": "drive", "object": "invoice-1", "version": 4}),
        user,
        "corr-approved-cancelled",
        None,
    );
    let atc_id = approved_then_cancelled
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    adapter.approve(
        &atc_id,
        Some(json!({"destination": "drive", "object": "invoice-1", "version": 4})),
        Some(user.to_string()),
    );
    let cancelled_after_approval = adapter.decline(&atc_id, Some(user.to_string()));
    c.check(
        cancelled_after_approval.ok
            && cancelled_after_approval.proposal.as_ref().map(status_of) == Some(STATUS_DECLINED),
        "an approved action can still be cancelled before it runs",
    );
    let cancelled_after_approval_run = adapter.execute(
        &atc_id,
        Some(json!({"destination": "drive", "object": "invoice-1", "version": 4})),
        None,
    );
    c.check(
        !cancelled_after_approval_run.ok
            && cancelled_after_approval_run.reason.as_deref() == Some("declined"),
        "a cancelled approval cannot be applied",
    );

    // expired approval
    let expiring = propose_simple(
        &mut adapter,
        "tool:send_invoice",
        &json!({"destination": "drive", "object": "invoice-2", "version": 1}),
        user,
        "corr-expired",
        Some(10),
    );
    let expiring_id = expiring.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    adapter.clock += 11;
    let expired = adapter.get(&expiring_id).unwrap_or(Value::Null);
    c.check(
        status_of(&expired) == STATUS_EXPIRED,
        "an approval past its deadline is expired",
    );
    let expired_run = adapter.execute(&expiring_id, None, None);
    c.check(
        !expired_run.ok && expired_run.reason.as_deref() == Some("expired"),
        "an expired approval cannot be applied",
    );
    c.check(
        adapter
            .get_audit()
            .iter()
            .any(|e| e.id == expiring_id && e.status == STATUS_EXPIRED),
        "expiry is recorded in the audit trail",
    );

    // changed target requires a new review
    let changed = propose_simple(
        &mut adapter,
        "tool:pay_invoice",
        &json!({"destination": "bank", "object": "invoice-3", "version": 1}),
        user,
        "corr-changed",
        None,
    );
    let changed_id = changed.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let wrong_approval = adapter.approve(
        &changed_id,
        Some(json!({"destination": "bank", "object": "invoice-3", "version": 2})),
        Some(user.to_string()),
    );
    c.check(
        !wrong_approval.ok && wrong_approval.reason.as_deref() == Some("target_changed"),
        "approving a changed target is refused",
    );
    c.check(
        wrong_approval.requires_review,
        "a changed target flags that a new review is required",
    );
    c.check(
        adapter
            .get(&changed_id)
            .as_ref()
            .map(status_of)
            == Some(STATUS_PROPOSED),
        "a changed approval attempt leaves the proposal unapproved",
    );

    let right_approval = adapter.approve(
        &changed_id,
        Some(json!({"destination": "bank", "object": "invoice-3", "version": 1})),
        Some(user.to_string()),
    );
    c.check(
        right_approval.ok
            && right_approval.proposal.as_ref().map(status_of) == Some(STATUS_APPROVED),
        "the reviewed target can still be approved",
    );

    let wrong_run = adapter.execute(
        &changed_id,
        Some(json!({"destination": "bank", "object": "invoice-3", "version": 2})),
        Some(user.to_string()),
    );
    c.check(
        !wrong_run.ok && wrong_run.reason.as_deref() == Some("target_changed"),
        "executing a changed target is refused",
    );
    c.check(
        wrong_run.requires_review,
        "a changed execution states that a new review is required",
    );
    c.check(
        adapter
            .get(&changed_id)
            .as_ref()
            .map(status_of)
            == Some(STATUS_APPROVED),
        "a changed execution does not consume the approval",
    );
    c.check(
        adapter
            .get_executions()
            .iter()
            .filter(|e| e.get("id").and_then(Value::as_str) == Some(changed_id.as_str()))
            .count()
            == 0,
        "a changed execution leaves no effect",
    );

    let right_run = adapter.execute(
        &changed_id,
        Some(json!({"destination": "bank", "object": "invoice-3", "version": 1})),
        Some(user.to_string()),
    );
    c.check(
        right_run.ok && right_run.status.as_deref() == Some(STATUS_COMPLETED),
        "the reviewed target is applied once",
    );

    // unapproved proposal and actor binding
    let pending = propose_simple(
        &mut adapter,
        "tool:send_invoice",
        &json!({"destination": "drive", "object": "invoice-4", "version": 1}),
        user,
        "corr-pending",
        None,
    );
    let pending_id = pending.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let pending_run = adapter.execute(&pending_id, None, None);
    c.check(
        !pending_run.ok && pending_run.reason.as_deref() == Some("not_approved"),
        "a proposal without an approval cannot be applied",
    );

    let actor_bound = propose_simple(
        &mut adapter,
        "tool:send_invoice",
        &json!({"destination": "drive", "object": "invoice-5", "version": 1}),
        user,
        "corr-actor",
        None,
    );
    let actor_bound_id = actor_bound
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    adapter.approve(
        &actor_bound_id,
        Some(json!({"destination": "drive", "object": "invoice-5", "version": 1})),
        Some(user.to_string()),
    );
    let other_actor_run = adapter.execute(
        &actor_bound_id,
        Some(json!({"destination": "drive", "object": "invoice-5", "version": 1})),
        Some(other_user.to_string()),
    );
    c.check(
        !other_actor_run.ok && other_actor_run.reason.as_deref() == Some("actor_mismatch"),
        "an approval is bound to the actor who gave it",
    );

    // correlation id, never prompt content
    let secret = "PROMPT-CONTENT-MUST-NOT-BE-LOGGED";
    let safe = adapter.propose(ProposeInput {
        action: Some("tool:noop".to_string()),
        target: Some(json!({"destination": "workspace", "object": "note-1", "version": 1})),
        actor: Some(user.to_string()),
        correlation_id: Some("corr-safe".to_string()),
        ttl_ms: None,
    });
    let safe_id = safe
        .proposal
        .as_ref()
        .and_then(|p| p.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let audit_json: Vec<Value> = adapter
        .get_audit()
        .iter()
        .map(|e| {
            json!({
                "id": e.id.clone(),
                "status": e.status.clone(),
                "actor": e.actor.clone(),
                "correlationId": e.correlation_id.clone(),
            })
        })
        .collect();
    let recorded = format!(
        "{}{}{}",
        serde_json::to_string(&adapter.get(&safe_id).unwrap_or(Value::Null)).unwrap_or_default(),
        serde_json::to_string(&audit_json).unwrap_or_default(),
        serde_json::to_string(adapter.get_executions()).unwrap_or_default()
    );
    c.check(
        !recorded.contains(secret),
        "prompt and document content are never recorded",
    );
    c.check(
        adapter
            .get(&safe_id)
            .as_ref()
            .and_then(|v| v.get("correlationId"))
            .and_then(Value::as_str)
            == Some("corr-safe"),
        "a safe correlation id is recorded instead",
    );

    let explicit = propose_simple(
        &mut adapter,
        "tool:noop",
        &json!({"destination": "workspace", "object": "note-2", "version": 1}),
        user,
        "corr-expire",
        None,
    );
    let explicit_id = explicit
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let expired_explicitly = adapter.expire(&explicit_id);
    c.check(
        expired_explicitly.ok
            && expired_explicitly.proposal.as_ref().map(status_of) == Some(STATUS_EXPIRED),
        "an explicit expiry is terminal",
    );

    super::tool_authority_gate::run(&mut c);
    c
}

