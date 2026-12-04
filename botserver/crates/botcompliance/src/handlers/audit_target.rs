//! #3199 — one audit target, two request spellings.
//!
//! `compliance_audit_log` stores a single `resource_type`/`resource_id` pair,
//! while `CreateAuditLogRequest` names it twice: the canonical `resource_*`
//! fields and the `target_*` aliases the audit form sends. Resolving both here
//! keeps the insert from silently overwriting one with the other and from
//! dropping `target_id`.

use uuid::Uuid;

/// Columns written from a create request.
///
/// The canonical `resource_*` value wins; the legacy `target_*` alias fills in
/// only when the canonical field is blank, so a client that sends just
/// `target_id` still persists an identifier. The handler mirrors any alias the
/// columns discard into `metadata`, so no supplied field is lost.
pub(crate) fn audit_target(
    resource_type: String,
    resource_id: String,
    target_type: String,
    target_id: Option<Uuid>,
) -> (String, String) {
    let resource_type = if resource_type.trim().is_empty() {
        target_type
    } else {
        resource_type
    };
    let resource_id = if resource_id.trim().is_empty() {
        target_id.map(|id| id.to_string()).unwrap_or_default()
    } else {
        resource_id
    };
    (resource_type, resource_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canonical_pair_is_stored_when_present() {
        let (kind, id) = audit_target(
            "invoice".to_string(),
            "42".to_string(),
            "legacy".to_string(),
            Some(Uuid::new_v4()),
        );
        assert_eq!((kind.as_str(), id.as_str()), ("invoice", "42"));
    }

    #[test]
    fn a_target_id_fills_a_blank_resource_id() {
        let target = Uuid::new_v4();
        let (kind, id) = audit_target(
            String::new(),
            String::new(),
            "invoice".to_string(),
            Some(target),
        );
        assert_eq!(kind, "invoice");
        assert_eq!(id, target.to_string());
    }
}
