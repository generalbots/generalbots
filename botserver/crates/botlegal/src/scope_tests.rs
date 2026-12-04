//! Tenant-scope tests for the legal crate (#3201).
//!
//! The branch predicate is the security boundary of this crate, so the cases
//! here are pure: no database, no server. They pin the two rules the handlers
//! rely on — a row from another branch is never returned, and the fields the
//! `/suite/legal` pages read are derived from the document metadata.

use super::*;

use crate::handle_legal_documents::{render_print_view, LookupKey};
use crate::{DbCookieConsent, DbLegalDocument, LegalDocument, LegalDocumentType};

fn document(branch_id: Uuid, slug: &str) -> DbLegalDocument {
    let now = Utc::now();
    DbLegalDocument {
        id: Uuid::new_v4(),
        org_id: Uuid::new_v4(),
        bot_id: Uuid::new_v4(),
        slug: slug.to_string(),
        title: slug.to_string(),
        content: "<p>body</p>".to_string(),
        document_type: "privacy_policy".to_string(),
        version: "1.0.0".to_string(),
        effective_date: now,
        is_active: true,
        requires_acceptance: false,
        metadata: serde_json::json!({}),
        created_by: None,
        created_at: now,
        updated_at: now,
        branch_id,
    }
}

fn consent(branch_id: Uuid, session_id: &str) -> DbCookieConsent {
    let now = Utc::now();
    DbCookieConsent {
        id: Uuid::new_v4(),
        org_id: Uuid::new_v4(),
        bot_id: Uuid::new_v4(),
        user_id: None,
        session_id: Some(session_id.to_string()),
        ip_address: None,
        user_agent: None,
        country_code: None,
        consent_necessary: true,
        consent_analytics: false,
        consent_marketing: false,
        consent_preferences: false,
        consent_functional: false,
        consent_version: "1.0.0".to_string(),
        consent_given_at: now,
        consent_updated_at: now,
        consent_withdrawn_at: None,
        created_at: now,
        branch_id,
    }
}

#[test]
fn two_branches_cannot_see_each_others_documents() {
    let branch_a = Uuid::new_v4();
    let branch_b = Uuid::new_v4();
    let rows = vec![
        document(branch_a, "privacy-a"),
        document(branch_b, "privacy-b"),
    ];

    let visible_to_a = documents_in_branch(rows.clone(), branch_a);
    let visible_to_b = documents_in_branch(rows, branch_b);

    assert_eq!(visible_to_a.len(), 1);
    assert_eq!(visible_to_b.len(), 1);
    assert_eq!(visible_to_a[0].slug, "privacy-a");
    assert_eq!(visible_to_b[0].slug, "privacy-b");
    assert!(document_in_scope(&visible_to_a[0], branch_a));
    assert!(!document_in_scope(&visible_to_a[0], branch_b));
}

#[test]
fn a_branch_with_no_documents_never_sees_another_branchs_rows() {
    let populated = documents_in_branch(vec![document(Uuid::new_v4(), "other")], Uuid::new_v4());

    assert!(populated.is_empty());
}

#[test]
fn consent_rows_are_scoped_to_the_caller_branch() {
    let branch = Uuid::new_v4();
    let mine = consent(branch, "session-1");
    let theirs = consent(Uuid::new_v4(), "session-2");

    assert!(consent_in_scope(&mine, branch));
    assert!(!consent_in_scope(&theirs, branch));
}

#[test]
fn a_document_without_status_metadata_falls_back_to_is_active() {
    assert_eq!(document_status(&serde_json::json!({}), true), "active");
    assert_eq!(document_status(&serde_json::json!({}), false), "draft");
    assert_eq!(
        document_status(&serde_json::json!({"status": "review"}), true),
        "review"
    );
}

#[test]
fn metadata_merge_stores_and_clears_the_page_fields() {
    let expiry = parse_instant("2027-01-31").expect("date");
    let stored = merge_document_metadata(
        &serde_json::json!({"other": 1}),
        Some("review"),
        Some("Launch copy"),
        Some(Some(expiry)),
    );

    assert_eq!(stored["status"], "review");
    assert_eq!(stored["description"], "Launch copy");
    assert_eq!(stored["other"], 1);
    assert!(document_expiry(&stored).is_some());
    assert_eq!(document_description(&stored).as_deref(), Some("Launch copy"));

    let cleared = merge_document_metadata(&stored, None, Some(""), Some(None));
    assert_eq!(cleared["status"], "review");
    assert!(cleared.get("description").is_none());
    assert!(cleared.get("expiry_date").is_none());
    assert!(document_expiry(&cleared).is_none());
}

#[test]
fn slug_from_title_normalizes_and_falls_back() {
    assert_eq!(slug_from_title("Privacy Policy 2026"), "privacy-policy-2026");
    assert_eq!(slug_from_title("  Terms & Conditions  "), "terms-conditions");
    assert_eq!(slug_from_title("!!!"), "document");
    assert_eq!(slug_from_title(""), "document");
}

#[test]
fn a_uuid_segment_is_an_id_and_a_name_is_a_slug() {
    let id = Uuid::new_v4();
    assert_eq!(LookupKey::parse(&id.to_string()), LookupKey::Id(id));
    assert_eq!(
        LookupKey::parse("privacy-policy"),
        LookupKey::Slug("privacy-policy".to_string())
    );
}

#[test]
fn parse_instant_accepts_a_day_and_an_rfc3339_instant() {
    let day = parse_instant("2026-12-04").expect("day");
    assert_eq!(day.to_rfc3339(), "2026-12-04T00:00:00+00:00");

    let instant = parse_instant("2026-12-04T10:30:00Z").expect("instant");
    assert_eq!(instant.to_rfc3339(), "2026-12-04T10:30:00+00:00");

    assert!(parse_instant("").is_none());
    assert!(parse_instant("not-a-date").is_none());
}

#[test]
fn unknown_status_is_rejected_before_it_is_stored() {
    assert!(validate_status("draft").is_ok());
    assert!(validate_status("review").is_ok());
    assert!(validate_status("active").is_ok());
    assert!(validate_status("expired").is_ok());
    assert!(validate_status("published").is_err());
}

#[test]
fn the_print_view_escapes_the_title_but_keeps_the_body() {
    let mut row = document(Uuid::new_v4(), "privacy");
    row.title = "Privacy <script>".to_string();
    row.content = "<p>Body</p>".to_string();
    let printable = LegalDocument {
        id: row.id.to_string(),
        title: row.title,
        slug: row.slug,
        content: row.content,
        version: row.version,
        effective_date: row.effective_date,
        updated_at: row.updated_at,
        document_type: LegalDocumentType::PrivacyPolicy,
        status: "active".to_string(),
        description: None,
        expiry_date: None,
    };

    let html = render_print_view(&printable);

    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("Privacy &lt;script&gt;"));
    assert!(!html.contains("Privacy <script>"));
    assert!(html.contains("<p>Body</p>"));
    assert!(html.contains("window.print()"));
}
