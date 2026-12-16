//! XRM value helpers shared by every handler and HTMX fragment: stage
//! weighting (used by the pipeline forecast), HTML escaping for user data and
//! the compact currency format shown in grids.
use super::*;

#[test]
fn every_pipeline_stage_has_its_weight() {
    let cases = [
        ("new", 10),
        ("qualified", 25),
        ("qualification", 25),
        ("proposal", 50),
        ("negotiation", 75),
        ("won", 100),
        ("converted", 100),
        ("lost", 0),
    ];

    for (stage, expected) in cases {
        assert_eq!(stage_probability(stage), expected, "stage {stage}");
    }
}

#[test]
fn an_unknown_stage_is_treated_as_a_quarter_chance() {
    assert_eq!(stage_probability(""), 25);
    assert_eq!(stage_probability("WON"), 25);
}

#[test]
fn html_escape_covers_every_dangerous_character() {
    assert_eq!(
        html_escape("a & b <script> \"x\" 'y'"),
        "a &amp; b &lt;script&gt; &quot;x&quot; &#x27;y&#x27;"
    );
}

#[test]
fn html_escape_leaves_plain_text_alone() {
    assert_eq!(html_escape("Ana Silva"), "Ana Silva");
}

#[test]
fn currency_switches_to_thousands_and_millions() {
    assert_eq!(format_currency(0.0), "$0");
    assert_eq!(format_currency(999.0), "$999");
    assert_eq!(format_currency(1_000.0), "$1.0K");
    assert_eq!(format_currency(1_500.0), "$1.5K");
    assert_eq!(format_currency(1_000_000.0), "$1.0M");
    assert_eq!(format_currency(2_500_000.0), "$2.5M");
}

#[test]
fn an_amount_just_below_a_million_still_reads_in_thousands() {
    assert_eq!(format_currency(999_999.0), "$1000.0K");
}

#[test]
fn lead_and_opportunity_stages_partition_the_open_pipeline() {
    // #3081 — the stats endpoint must never report the same open deal as both
    // a lead and an opportunity, so the two classifiers are disjoint.
    let cases = [
        (Some("new"), true, false),
        (Some("lead"), true, false),
        (Some("contacted"), true, false),
        (Some("qualification"), false, true),
        (Some("qualified"), false, true),
        (Some("proposal"), false, true),
        (Some("negotiation"), false, true),
        (None, true, false),
    ];

    for (stage, lead, opportunity) in cases {
        assert_eq!(is_lead_stage(stage), lead, "stage {stage:?}");
        assert_eq!(is_opportunity_stage(stage), opportunity, "stage {stage:?}");
    }
}

#[test]
fn terminal_stages_belong_to_neither_open_bucket() {
    assert!(!is_lead_stage(Some("won")));
    assert!(!is_opportunity_stage(Some("won")));
    assert!(!is_lead_stage(Some("lost")));
    assert!(!is_opportunity_stage(Some("lost")));
    assert!(!is_lead_stage(Some("converted")));
    assert!(!is_opportunity_stage(Some("converted")));
}

#[test]
fn stage_classification_ignores_case() {
    assert!(is_lead_stage(Some("NEW")));
    assert!(is_opportunity_stage(Some("Negotiation")));
}

#[test]
fn xrm_contact_never_serializes_pass_hash() {
    let contact = XrmContact {
        id: Uuid::new_v4(),
        org_id: Uuid::new_v4(),
        bot_id: Uuid::new_v4(),
        first_name: Some("Ada".to_string()),
        last_name: Some("Lovelace".to_string()),
        email: Some("ada@example.org".to_string()),
        phone: None,
        mobile: None,
        company: None,
        job_title: None,
        source: None,
        status: "active".to_string(),
        tags: None,
        custom_fields: None,
        address_line1: None,
        address_line2: None,
        city: None,
        state: None,
        postal_code: None,
        country: None,
        notes: None,
        owner_id: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        branch_id: Uuid::new_v4(),
        pass_hash: Some("secret".to_string()),
        category_slug: None,
    };

    let value = serde_json::to_value(&contact).expect("contact must serialize");
    let object = value
        .as_object()
        .expect("contact must serialize to an object");
    assert!(!object.contains_key("pass_hash"));
    assert!(!serde_json::to_string(&contact)
        .expect("contact must serialize")
        .contains("secret"));
}
