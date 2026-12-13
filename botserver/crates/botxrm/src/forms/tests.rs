//! Fixture-only tests for the XRM autopilot primitives. Optional integration
//! tests run only when `XRM_TEST_DATABASE_URL` points at a migrated test DB;
//! they never run against a production database.

use std::collections::HashMap;

use bigdecimal::ToPrimitive;
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{classify, gates, handoff, hunt, map, prompts, scan, tasks, tricks};

const FIXTURE: &str = r#"<!doctype html>
<html><body>
<form action="/apply" method="post">
  <label for="email">Company email</label>
  <input id="email" name="email" type="email" required>

  <label for="dob">Date of birth</label>
  <input id="dob" name="dob" type="date" required>

  <label for="tax">Tax ID (CNPJ)</label>
  <input id="tax" name="tax_id" required>

  <select id="country" name="country">
    <option value="BR">Brazil</option>
    <option value="US">United States</option>
  </select>

  <textarea id="about" name="about" placeholder="About the company"></textarea>
  <input type="hidden" name="csrf" value="do-not-store">
  <input type="submit" value="Apply now">
</form>
</body></html>"#;

fn field<'a>(fields: &'a [scan::Field], selector: &str) -> &'a scan::Field {
    fields
        .iter()
        .find(|field| field.selector == selector)
        .expect("fixture field")
}

#[test]
fn scan_reads_labels_required_and_options_without_hidden_inputs() {
    let fields = scan::scan_html(FIXTURE);
    assert_eq!(fields.len(), 5, "hidden + submit controls must be skipped");
    let email = field(&fields, "#email");
    assert_eq!(email.label, "Company email");
    assert!(email.required);
    assert_eq!(email.canonical.as_deref(), Some("email"));
    let dob = field(&fields, "#dob");
    assert_eq!(dob.gate.as_deref(), Some("date_of_birth"));
    let country = field(&fields, "#country");
    assert_eq!(country.field_type, "select");
    assert_eq!(country.options.len(), 2);
    assert_eq!(country.options[0].value, "BR");
    assert!(!fields.iter().any(|f| f.name == "csrf"));
    assert!(!fields.iter().any(|f| f.selector.contains("submit")));
}

#[test]
fn vendor_detection_covers_the_reference_vendors() {
    assert_eq!(
        classify::vendor("<iframe src=\"https://typeform.com/to/x\"></iframe>", ""),
        "typeform"
    );
    assert_eq!(
        classify::vendor("<script src=\"https://js.hsforms.net/x.js\"></script>", ""),
        "hubspot"
    );
    assert_eq!(
        classify::vendor("", "https://docs.google.com/forms/d/e/x"),
        "google-forms"
    );
    assert_eq!(
        classify::vendor("<form><input name=x></form>", "https://example.org/apply"),
        "native"
    );
}

#[test]
fn gates_block_only_required_missing_facts() {
    let fields = scan::scan_html(FIXTURE);
    let blockers = gates::missing_facts_for(&fields, &HashMap::new());
    assert!(blockers.iter().any(|b| b.contains("date_of_birth")));
    assert!(blockers.iter().any(|b| b.contains("tax_id")));

    let mut profile = HashMap::new();
    profile.insert("date_of_birth".to_string(), json!("1990-01-01"));
    profile.insert("tax_id".to_string(), json!("00.000.000/0001-00"));
    let blockers = gates::missing_facts_for(&fields, &profile);
    assert!(blockers.is_empty(), "present facts must clear the gate");

    profile.insert("tax_id".to_string(), json!("   "));
    let blockers = gates::missing_facts_for(&fields, &profile);
    assert_eq!(blockers.len(), 1);
    assert!(blockers[0].contains("tax_id"));
}

#[test]
fn captcha_login_and_payment_always_require_a_human() {
    assert!(classify::requires_human(
        "<div class=\"g-recaptcha\"></div>",
        "https://example.org/apply"
    ));
    assert!(classify::requires_human(
        "<input type=\"password\" name=\"password\">",
        "https://example.org/account"
    ));
    assert!(classify::requires_human(
        "<h1>Checkout</h1><p>Credit card</p>",
        "https://example.org/pay"
    ));
    assert!(!classify::requires_human(
        "<form><input name=\"email\"></form>",
        "https://example.org/apply"
    ));
}

#[test]
fn page_kind_and_fingerprint_are_deterministic() {
    assert_eq!(
        classify::page_kind("<form><input name=x></form>", "https://example.org/apply"),
        "has_form"
    );
    assert_eq!(
        classify::page_kind("", "https://linkedin.com/company/x"),
        "social_only"
    );
    assert_eq!(
        classify::page_kind("<p>Write to hello@example.org</p>", "https://example.org/"),
        "has_email"
    );
    let first = classify::page_fingerprint(FIXTURE);
    let second = classify::page_fingerprint(FIXTURE);
    assert_eq!(first, second);
    assert_eq!(first.len(), 64);
    assert_ne!(first, classify::page_fingerprint("<p>other</p>"));
}

#[test]
fn field_map_never_serializes_profile_values() {
    let fields = scan::scan_html(FIXTURE);
    let mut profile = HashMap::new();
    profile.insert("email".to_string(), json!("secret@example.org"));
    profile.insert("date_of_birth".to_string(), json!("1990-01-01"));
    profile.insert("tax_id".to_string(), json!("00.000.000/0001-00"));
    let mapped = map::build(&fields, &profile, &[]);
    let serialized = serde_json::to_string(&mapped).expect("map serializes");
    assert!(!serialized.contains("secret@example.org"));
    assert!(!serialized.contains("1990-01-01"));
    let email = mapped
        .fields
        .iter()
        .find(|field| field.selector == "#email")
        .expect("mapped email");
    assert!(email.value_present);
    assert_eq!(email.canonical_key.as_deref(), Some("email"));
    assert!(mapped.missing_facts.is_empty());
}

#[test]
fn trick_hint_is_reused_when_the_label_is_unknown() {
    let fields = scan::scan_html(r#"<form><input id="favorite" name="favorite_color"></form>"#);
    let hints = vec![map::TrickHint {
        field_selector: "#favorite".to_string(),
        canonical_key: Some("city".to_string()),
        action: "fill".to_string(),
        confidence: 0.8,
        source: "human".to_string(),
    }];
    let mapped = map::build(&fields, &HashMap::new(), &hints);
    let field = mapped.fields.first().expect("mapped field");
    assert_eq!(field.source, "trick");
    assert_eq!(field.canonical_key.as_deref(), Some("city"));
    assert_eq!(field.confidence, 0.8);
}

#[test]
fn llm_response_only_updates_existing_selectors() {
    let fields = scan::scan_html("<form><input id=\"a\" name=\"custom\"></form>");
    let mut mapped = map::build(&fields, &HashMap::new(), &[]);
    map::apply_llm_response(
        &mut mapped,
        &json!({"fields": [
            {"selector": "#a", "canonical_key": "legal_name", "action": "fill", "confidence": 0.7},
            {"selector": "#missing", "canonical_key": "email"}
        ]}),
    );
    assert_eq!(
        mapped.fields[0].canonical_key.as_deref(),
        Some("legal_name")
    );
    assert_eq!(mapped.fields[0].source, "llm");
    assert_eq!(mapped.fields.len(), 1);
}

#[test]
fn confidence_rises_on_success_and_falls_on_failure() {
    assert!(tricks::next_confidence(0.6, true) > 0.6);
    assert!(tricks::next_confidence(0.6, false) < 0.6);
    assert_eq!(tricks::next_confidence(1.0, true), 1.0);
    assert_eq!(tricks::next_confidence(0.0, false), 0.0);
    assert!(tricks::url_matches(
        "example.org",
        "https://example.org/apply"
    ));
    assert!(tricks::url_matches(
        "https://example.org/*",
        "https://example.org/apply"
    ));
    assert!(tricks::fingerprint_matches("", "abc"));
    assert!(!tricks::fingerprint_matches("abc", "def"));
}

#[test]
fn submit_selector_only_matches_explicit_submit_controls() {
    assert_eq!(
        scan::submit_selector(
            r#"<form><input id="email" name="email"><button id="send" type="submit">Send</button></form>"#
        )
        .as_deref(),
        Some("#send")
    );
    assert_eq!(
        scan::submit_selector(
            r#"<form><input id="email" name="email"><input id="go" type="submit" value="Go"></form>"#
        )
        .as_deref(),
        Some("#go")
    );
    assert_eq!(
        scan::submit_selector(r#"<form><button type="button">Cancel</button></form>"#),
        None
    );
}

#[test]
fn autopilot_submit_policy_never_submits_on_its_own() {
    use super::policy::{
        auto_submit_disabled, auto_submit_enabled, submit_decision, SubmitMode, AUTO_SUBMIT,
    };

    assert_eq!(AUTO_SUBMIT, SubmitMode::Never);
    assert!(auto_submit_disabled());
    assert!(!auto_submit_enabled());
    let clean = submit_decision("handoff", &[], false);
    assert!(clean.allowed);
    assert!(clean.requires_confirmation);
    let blocked = submit_decision(
        "blocked",
        &["missing required fact: tax_id".to_string()],
        true,
    );
    assert!(!blocked.allowed);
    assert!(blocked.summary().contains("tax_id"));
}

#[test]
fn task_types_and_run_statuses_are_the_documented_sets() {
    for task_type in tasks::TASK_TYPES {
        assert!(tasks::is_valid_task_type(task_type));
    }
    assert!(!tasks::is_valid_task_type("outreach"));
    assert!(super::is_valid_run_status("handoff"));
    assert!(!super::is_valid_run_status("sent"));
    assert!(handoff::browser_link(None, "https://example.org/a b").contains("url="));
    assert!(handoff::browser_link(Some("s1"), "https://example.org").contains("session_id=s1"));
    assert_eq!(handoff::status_for(&[], true), "blocked");
    assert_eq!(
        handoff::status_for(&["missing required fact: tax_id".to_string()], false),
        "blocked"
    );
    assert_eq!(handoff::status_for(&[], false), "handoff");
}

#[test]
fn hunt_analysis_proposes_a_form_task_and_public_contact() {
    let html = r#"<html><head><title>Acme Foundation Grant</title></head><body>
        <form action="/apply"><input name="email" type="email"></form>
        <a href="mailto:grants@example.org">Grants team</a>
    </body></html>"#;
    let proposal = hunt::analyze("https://example.org/grants", html);
    assert_eq!(proposal.kind, "has_form");
    assert_eq!(proposal.lane, "grant");
    assert_eq!(proposal.task.task_type, "form");
    assert_eq!(proposal.programme_form.status, "qualified");
    assert_eq!(proposal.emails.len(), 1);
    assert_eq!(proposal.emails[0].role, "grants");
    assert_eq!(proposal.task.priority, 20);
}

fn test_connection() -> Option<PgConnection> {
    let url = std::env::var("XRM_TEST_DATABASE_URL").ok()?;
    PgConnection::establish(&url).ok()
}

#[test]
fn task_creation_is_idempotent_with_a_test_database() {
    let Some(mut conn) = test_connection() else {
        return;
    };
    let key = format!("test:{}", Uuid::new_v4());
    let first = tasks::create(
        &mut conn,
        Uuid::nil(),
        Uuid::nil(),
        tasks::TaskInput::new(key.as_str(), "human_review", "Test task"),
    )
    .expect("first create");
    let second = tasks::create(
        &mut conn,
        Uuid::nil(),
        Uuid::nil(),
        tasks::TaskInput::new(key.as_str(), "human_review", "Test task"),
    )
    .expect("second create");
    assert_eq!(first.id, second.id);
    diesel::delete(
        crate::schema::xrm_tasks::table.filter(crate::schema::xrm_tasks::id.eq(first.id)),
    )
    .execute(&mut conn)
    .expect("cleanup");
}

#[test]
fn trick_lookup_reuses_a_confirmed_mapping_with_a_test_database() {
    let Some(mut conn) = test_connection() else {
        return;
    };
    let fingerprint = format!("{:064x}", Uuid::new_v4().as_u128());
    let input = tricks::TrickInput {
        vendor: "test-vendor",
        url: "https://example.org/apply",
        page_fingerprint: &fingerprint,
        field_selector: "#email",
        field_label: Some("Company email"),
        canonical_key: Some("email"),
        action: "fill",
        source: "human",
    };
    tricks::record_success(&mut conn, Uuid::nil(), Uuid::nil(), &input).expect("record success");
    let rows = tricks::lookup(
        &mut conn,
        Uuid::nil(),
        Uuid::nil(),
        "test-vendor",
        "https://example.org/apply",
        &fingerprint,
    )
    .expect("lookup");
    assert_eq!(rows.len(), 1);
    let first_confidence = rows[0].confidence.to_f64().unwrap_or(0.0);
    tricks::record_success(&mut conn, Uuid::nil(), Uuid::nil(), &input).expect("raise");
    let raised = tricks::lookup(
        &mut conn,
        Uuid::nil(),
        Uuid::nil(),
        "test-vendor",
        "https://example.org/apply",
        &fingerprint,
    )
    .expect("lookup raised");
    let raised_confidence = raised[0].confidence.to_f64().unwrap_or(0.0);
    assert!(raised_confidence > first_confidence);
    tricks::record_failure(&mut conn, Uuid::nil(), Uuid::nil(), &input).expect("lower");
    for row in raised {
        diesel::delete(
            crate::schema::xrm_form_tricks::table
                .filter(crate::schema::xrm_form_tricks::id.eq(row.id)),
        )
        .execute(&mut conn)
        .expect("cleanup");
    }
}

#[test]
fn active_prompt_is_loaded_from_the_database() {
    let Some(mut conn) = test_connection() else {
        return;
    };
    if let Some(prompt) = prompts::load_active(&mut conn, "form").expect("load prompt") {
        assert!(prompt.is_active);
        assert!(!prompt.body.trim().is_empty());
    }
}

#[test]
fn missing_fact_questions_are_the_reference_questions() {
    assert_eq!(
        gates::question_for("tax_id"),
        Some("tax identifier (CPF/CNPJ/EIN/VAT) of the entity or founder")
    );
    assert_eq!(gates::REQUIRED_FACT_KEYS.len(), 7);
    assert!(gates::REQUIRED_FACT_KEYS.contains(&"video_url"));
}

#[test]
fn map_json_contains_keys_but_no_value_fields() {
    let fields = scan::scan_html(FIXTURE);
    let mapped = map::build(&fields, &HashMap::new(), &[]);
    let value: Value = serde_json::to_value(&mapped).expect("json value");
    let objects = value
        .get("fields")
        .and_then(Value::as_array)
        .expect("fields array");
    assert!(objects.iter().all(|field| field.get("value").is_none()));
}

#[test]
fn privacy_checkbox_is_consent_not_city() {
    let fields = scan::scan_html(
        r#"<form><input type="checkbox" id="privacy" name="acceptance" required>
        <label for="privacy">Aceito a política de privacidade</label></form>"#,
    );
    let mapped = map::build(&fields, &HashMap::new(), &[]);
    assert_eq!(mapped.fields.len(), 1);
    assert_eq!(mapped.fields[0].canonical_key.as_deref(), Some("consent"));
    assert_eq!(mapped.fields[0].action, "check");
    assert!(mapped.requires_human);
}
