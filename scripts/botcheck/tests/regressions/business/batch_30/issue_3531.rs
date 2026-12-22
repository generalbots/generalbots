use super::common::{assert_locale_keys, find_pos, read_repo};
use regex::RegexBuilder;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "kyc_model.rs"]
mod kyc_model;
#[path = "kyc_review_model.rs"]
mod kyc_review_model;

use self::kyc_model::{age_bucket, checks_for, evidence_for, group_case, status_key, CaseRow};
use self::kyc_review_model::Review;

const CASE_ID: &str = "11111111-1111-1111-1111-111111111111";

fn now_ms() -> Result<i64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .map_err(|error| format!("clock: {error}"))
}

fn base_row(now: i64) -> CaseRow {
    CaseRow {
        id: CASE_ID.into(),
        kind: "Identity check".into(),
        status: "pending".into(),
        created_at_ms: now,
        documents: vec!["Passport scan.pdf".into(), "Utility bill.pdf".into()],
        reasons: vec!["missing-tax-id".into(), "pending-documents".into()],
        risk_score: Some(65.0),
        risk_level: Some("high".into()),
    }
}

fn show(review: &mut Review, rows: Vec<CaseRow>) {
    let first = rows.first().map(|row| row.id.clone());
    review.set_rows(rows);
    review.select(first.as_deref());
}

#[test]
fn issue_3531_kyc_model_contract() -> Result<(), String> {
    let model_src = read_repo("botui/ui/suite/kyc/kyc-review-model.js")?;
    assert!(model_src.contains("window.GBKycReviewModel ="));
    assert!(model_src.contains("function checksFor(caseRow, showEvidence)"));
    assert!(model_src.contains("restricted://kyc/case/"));
    let review_src = read_repo("botui/ui/suite/kyc/kyc-review.js")?;
    assert!(review_src.contains("var DECIDE_ROLES ="));
    assert!(review_src.contains("data-kyc-detail-action=\"approve\""));
    assert!(review_src.contains("data-kyc-evidence=\"restricted\""));

    let now = now_ms()?;
    let reviewer = Review::new("reviewer");
    assert_eq!(status_key("rejected"), "failed");
    assert_eq!(status_key("approved"), "verified");
    assert_eq!(age_bucket(now, now), "new");
    assert_eq!(age_bucket(now - 48 * 3_600_000, now), "day");
    assert_eq!(age_bucket(now - 120 * 3_600_000, now), "week");
    assert_eq!(age_bucket(now - 240 * 3_600_000, now), "old");
    assert_eq!(group_case(&base_row(now), now), "pending:new");

    let mut liveness_row = base_row(now);
    liveness_row.status = "liveness_required".into();
    let items = checks_for(&liveness_row, true);
    let live = items
        .iter()
        .find(|item| item.key == "liveness")
        .ok_or_else(|| "liveness step missing".to_string())?;
    assert_eq!(live.state, "attention", "an outstanding challenge needs attention");
    assert!(
        live.hint.to_lowercase().contains("liveness challenge"),
        "the required action is explained"
    );

    let base = base_row(now);
    let items = checks_for(&base, true);
    assert_eq!(items.len(), 6, "identity + 2 documents + 2 risks + decision");
    assert_eq!(items[0].key, "identity");
    assert_eq!(items[0].state, "attention", "a missing tax id needs attention");
    assert!(
        items[0].hint.to_lowercase().contains("legal name and tax id"),
        "identity guidance is explicit"
    );
    assert_eq!(items[1].key, "document-1");
    assert_eq!(items[1].label, "Passport scan.pdf");
    assert_eq!(items[1].state, "pending");
    assert!(
        items[1].hint.to_lowercase().contains("belongs to this customer"),
        "document guidance is explicit"
    );
    assert_eq!(items[3].state, "attention");
    assert!(
        items[3].hint.to_lowercase().contains("risk signal"),
        "risk guidance is explicit"
    );
    assert_eq!(items[5].key, "decision");
    assert_eq!(items[5].state, "pending");

    let viewer = Review::new("viewer");
    let restricted = checks_for(&base, viewer.can_view_evidence());
    assert_eq!(restricted[1].label, "Evidence item 1", "the label is neutral");
    let joined = restricted
        .iter()
        .map(|item| format!("{} {} {}", item.key, item.label, item.hint))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        !joined.contains("Passport scan.pdf"),
        "the document name is not in the restricted checklist"
    );
    assert!(
        restricted[1].hint.to_lowercase().contains("restricted"),
        "the restriction is explained"
    );

    let evidence = evidence_for(&base, reviewer.can_view_evidence());
    assert!(evidence.allowed);
    assert_eq!(evidence.count, 2);
    assert_eq!(
        evidence.items[0].reference,
        format!("restricted://kyc/case/{CASE_ID}/1")
    );
    assert_eq!(
        evidence.items[1].reference,
        format!("restricted://kyc/case/{CASE_ID}/2")
    );
    Ok(())
}

#[test]
fn issue_3531_kyc_rendering_roles() -> Result<(), String> {
    let now = now_ms()?;
    let base = base_row(now);
    let mut review = Review::new("reviewer");
    show(&mut review, vec![base.clone()]);
    assert!(review.grid_html.contains(&format!("data-kyc-select=\"{CASE_ID}\"")));
    assert!(review.detail_html.contains("data-kyc-evidence=\"available\""));
    assert!(review
        .detail_html
        .contains(&format!("restricted://kyc/case/{CASE_ID}/1")));
    assert!(review.detail_html.contains("Passport scan.pdf"));
    assert!(review.detail_html.contains("data-kyc-check=\"identity\""));
    assert!(review
        .detail_html
        .contains("data-kyc-detail-action=\"approve\" disabled"));
    assert!(review.detail_html.contains("0 of 6 checks confirmed"));
    assert!(!review.is_ready(&base));
    for item in checks_for(&base, true) {
        review.set_check(CASE_ID, &item.key, true);
    }
    assert!(review.is_ready(&base));
    show(&mut review, vec![base.clone()]);
    assert!(review.detail_html.contains("data-kyc-detail-action=\"approve\">"));
    assert!(review.detail_html.contains("6 of 6 checks confirmed"));
    assert!(!review.detail_html.contains("kyc-checklist-required"));

    let mut viewer = Review::new("viewer");
    show(&mut viewer, vec![base.clone()]);
    let detail = &viewer.detail_html;
    assert!(detail.contains("data-kyc-evidence=\"restricted\""));
    assert!(detail.contains("Evidence previews and decision actions are hidden"));
    assert!(!detail.contains("Passport scan.pdf"), "no document label leaks");
    assert!(!detail.contains("data-kyc-detail-action=\"approve\""), "no decision action");
    assert!(!detail.contains("data-kyc-check=\""), "the checklist is not interactive");
    assert!(detail.contains("cannot record a decision"), "the read-only rule is explained");

    let mut auditor = Review::new("auditor");
    show(&mut auditor, vec![base.clone()]);
    let detail = &auditor.detail_html;
    assert!(detail.contains("data-kyc-evidence=\"available\""));
    assert!(detail.contains("Passport scan.pdf"));
    assert!(!detail.contains("data-kyc-detail-action=\"approve\""));
    assert!(!auditor.can_decide());

    let mut reviewer = Review::new("reviewer");
    let mut closed = base.clone();
    closed.status = "approved".into();
    show(&mut reviewer, vec![closed]);
    let detail = &reviewer.detail_html;
    assert!(!detail.contains("data-kyc-check=\""), "a closed case has no confirmations");
    assert!(!detail.contains("data-kyc-detail-action=\"approve\""), "no reopen action");
    assert!(!detail.contains("data-kyc-detail-action=\"reject\""), "no second decision");
    assert!(detail.contains("data-step-state=\"verified\""), "the documents are verified");
    Ok(())
}

#[test]
fn issue_3531_kyc_sources_css_locales() -> Result<(), String> {
    let html = read_repo("botui/ui/suite/kyc/kyc.html")?;
    let model = find_pos(&html, "/suite/kyc/kyc-review-model.js")?;
    let review = find_pos(&html, "/suite/kyc/kyc-review.js")?;
    let app = find_pos(&html, "/suite/kyc/kyc.js")?;
    assert!(model < review && review < app, "load order is model, review, app");
    assert!(html.contains("/suite/kyc/kyc.css?v=6"), "the stylesheet is versioned");

    let css = read_repo("botui/ui/suite/kyc/kyc.css")?;
    for selector in [
        ".kyc-checklist-step[data-step-state=\"attention\"]",
        ".kyc-review-required",
        ".kyc-review-readonly",
        ".kyc-checklist-check",
        ".kyc-evidence-reference",
        "[data-kyc-evidence=\"restricted\"]",
    ] {
        assert!(css.contains(selector), "CSS owns {selector}");
    }
    assert!(css.contains(".kyc-checklist-state{\n    display:block;"),
        "mobile checklist keeps localized state text visible");
    assert!(css.contains("flex:0 1 100%"),
        "mobile checklist state can flow below long step text");

    assert_locale_keys(
        "botlib/locales/{locale}/ui-app-workflows.ftl",
        &[
            "kyc-review-guide",
            "kyc-review-guide-hint",
            "kyc-review-progress",
            "kyc-check-identity",
            "kyc-check-identity-hint",
            "kyc-check-identity-ok",
            "kyc-check-documents",
            "kyc-check-documents-hint",
            "kyc-check-documents-missing",
            "kyc-check-document-restricted",
            "kyc-check-risk",
            "kyc-check-risk-hint",
            "kyc-check-risk-none",
            "kyc-check-decision",
            "kyc-check-decision-done",
            "kyc-check-decision-hint",
            "kyc-check-liveness",
            "kyc-check-liveness-hint",
            "kyc-check-liveness-done",
            "kyc-checklist-required",
            "kyc-checklist-readonly",
            "kyc-evidence-title",
            "kyc-evidence-item",
            "kyc-step-attention",
            "kyc-step-failed",
        ],
    )?;

    let guide = read_repo("botbook/src/07-user-interface/apps/kyc.md")?;
    let guided = RegexBuilder::new("Guided review")
        .case_insensitive(true)
        .build()
        .map_err(|error| error.to_string())?;
    let restricted = RegexBuilder::new("restricted evidence")
        .case_insensitive(true)
        .build()
        .map_err(|error| error.to_string())?;
    assert!(guided.is_match(&guide), "the guide names the review checklist");
    assert!(restricted.is_match(&guide), "the guide names the restriction");
    Ok(())
}
