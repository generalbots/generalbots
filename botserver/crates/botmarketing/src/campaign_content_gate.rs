//! #3614 — the pinned campaign content must still be the approved content.
//!
//! A scheduled campaign keeps the content snapshot it was scheduled with
//! (`metrics.subject` / `metrics.body`). The approval record now carries the
//! fingerprint of that snapshot (`approval.content_version`), so the durable
//! worker can refuse to send when a later edit rewrites the snapshot without a
//! new decision. There is no revision table: the fingerprint proves equality,
//! not which revision or which reviewer a given change belongs to.

use serde_json::{json, Value};

/// The content fingerprint recorded with the approval decision (#3614).
/// Legacy approvals predate the field and carry none.
pub(crate) fn approved_content_version(metrics: Option<&Value>) -> Option<&str> {
    metrics
        .and_then(|value| value.get("approval"))
        .and_then(|approval| approval.get("content_version"))
        .and_then(Value::as_str)
}

/// #3614 — the durable worker may only send a pinned snapshot that is still
/// the content the reviewer approved. A template edit (or any path that
/// rewrites `metrics.subject`/`metrics.body` without a new decision) leaves the
/// old approval in place, so this returns the audit reason when the pinned
/// fingerprint no longer matches.
///
/// `None` means the gate has nothing to enforce: the campaign has no pinned
/// snapshot and resolves the live template on every send. An approved campaign
/// from before the fingerprint existed fails closed and asks for a new review,
/// as does a pinned campaign with no approval decision at all.
pub(crate) fn pinned_review_reason(
    metrics: Option<&Value>,
    pinned_version: Option<&str>,
) -> Option<String> {
    let pinned = pinned_version?;
    let Some(approval) = metrics.and_then(|value| value.get("approval")) else {
        return Some(format!("pinned content {pinned} has no approval decision"));
    };
    match approval.get("state").and_then(Value::as_str) {
        Some("approved") => match approved_content_version(metrics) {
            Some(approved) if approved == pinned => None,
            Some(approved) => Some(format!(
                "pinned content {pinned} is not the approved content {approved}"
            )),
            None => Some(format!(
                "approval has no content fingerprint; pinned content {pinned} needs a new review"
            )),
        },
        Some("pending") => Some("pinned content is waiting for a new approval".to_string()),
        Some("rejected") => Some("pinned content was rejected".to_string()),
        _ => Some(format!("pinned content {pinned} has no approval decision")),
    }
}

/// Rewrites the approval record into `pending` with the enforcement reason.
/// The original requester is preserved so a reviewer can decide again; no
/// content, audience or counters change here.
pub(crate) fn review_pending_metrics(metrics: Option<&Value>, reason: &str, now: &str) -> Value {
    let mut object = metrics
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let previous = object.get("approval").cloned().unwrap_or_else(|| json!({}));
    let requested_by = previous
        .get("requested_by")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("campaign worker")
        .to_string();
    let requested_at = previous
        .get("requested_at")
        .cloned()
        .unwrap_or_else(|| json!(now));
    object.insert(
        "approval".to_string(),
        json!({
            "state": "pending",
            "requested_by": requested_by,
            "requested_at": requested_at,
            "review_reason": reason,
            "review_requested_at": now,
        }),
    );
    Value::Object(object)
}

#[cfg(test)]
mod tests {
    use super::{approved_content_version, pinned_review_reason, review_pending_metrics};
    use crate::campaign_approval::approval_is_backed;
    use serde_json::json;

    #[test]
    fn an_approved_pin_matches_only_its_own_content_fingerprint() {
        let metrics = json!({
            "subject": "Hi",
            "body": "Body",
            "approval": {
                "state": "approved",
                "requested_by": "author@example.org",
                "decided_by": "reviewer@example.org",
                "decided_at": "2026-12-13T10:00:00Z",
                "content_version": "v-aaaa"
            }
        });
        assert_eq!(approved_content_version(Some(&metrics)), Some("v-aaaa"));
        assert!(pinned_review_reason(Some(&metrics), Some("v-aaaa")).is_none());
        let reason = pinned_review_reason(Some(&metrics), Some("v-bbbb")).unwrap_or_default();
        assert!(reason.contains("v-bbbb") && reason.contains("v-aaaa"), "{reason}");
    }

    #[test]
    fn an_approval_without_a_content_fingerprint_needs_a_new_review() {
        let metrics = json!({"approval": {
            "state": "approved",
            "requested_by": "author@example.org",
            "decided_by": "reviewer@example.org",
            "decided_at": "2026-12-13T10:00:00Z"
        }});
        assert!(approval_is_backed(Some(&metrics)));
        assert!(pinned_review_reason(Some(&metrics), Some("v-aaaa")).is_some());
    }

    #[test]
    fn a_campaign_without_a_pin_is_not_gated_by_the_fingerprint() {
        let metrics = json!({"approval": {
            "state": "approved",
            "content_version": "v-aaaa"
        }});
        assert!(pinned_review_reason(Some(&metrics), None).is_none());
        assert!(pinned_review_reason(None, None).is_none());
    }

    #[test]
    fn a_pinned_campaign_without_an_approval_decision_needs_review() {
        let metrics = json!({"subject": "Hi", "body": "Body"});
        let reason = pinned_review_reason(Some(&metrics), Some("v-aaaa")).unwrap_or_default();
        assert!(reason.contains("no approval decision"), "{reason}");
        let bare = json!({"approval": {"state": "none"}});
        assert!(pinned_review_reason(Some(&bare), Some("v-aaaa")).is_some());
        assert!(pinned_review_reason(None, Some("v-aaaa")).is_some());
    }

    #[test]
    fn pending_or_rejected_approvals_never_authorise_a_pinned_send() {
        for state in ["pending", "rejected"] {
            let metrics = json!({"approval": {
                "state": state,
                "content_version": "v-aaaa"
            }});
            assert!(
                pinned_review_reason(Some(&metrics), Some("v-aaaa")).is_some(),
                "{state}"
            );
        }
    }

    #[test]
    fn a_review_reset_preserves_the_requester_and_records_the_reason() {
        let metrics = json!({
            "subject": "Pinned",
            "body": "Body",
            "sent": 7,
            "approval": {
                "state": "approved",
                "requested_by": "author@example.org",
                "requested_at": "2026-12-12T09:00:00Z",
                "decided_by": "reviewer@example.org",
                "decided_at": "2026-12-13T10:00:00Z",
                "content_version": "v-aaaa"
            }
        });
        let reset = review_pending_metrics(
            Some(&metrics),
            "pinned content changed",
            "2026-12-14T10:00:00Z",
        );
        assert_eq!(reset["approval"]["state"], "pending");
        assert_eq!(reset["approval"]["requested_by"], "author@example.org");
        assert_eq!(reset["approval"]["requested_at"], "2026-12-12T09:00:00Z");
        assert_eq!(reset["approval"]["review_reason"], "pinned content changed");
        assert!(reset["approval"]["content_version"].is_null());
        assert_eq!(reset["subject"], "Pinned");
        assert_eq!(reset["sent"], 7);
        assert!(!approval_is_backed(Some(&reset)));
    }
}
