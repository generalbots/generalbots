//! Offline tests for the template library (#3253).
//!
//! Every rule that does not need a database lives in `templates.rs`, so the
//! whole contract is asserted here: the CRUD round-trip through the two JSONB
//! halves, the creator/admin permission, the tenant scope, the complete apply
//! tree, the duplicate refusal, the typed 422 of a malformed skeleton and the
//! structural guarantee that deleting a template cannot touch an applied goal.
//!
//! A live apply is exercised by the UAT pass in the issue; these tests pin the
//! rules and the refusal payloads it depends on.

use super::*;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde_json::json;

fn key_result(title: &str, target: f64, weight: f32, scoring: ScoringType) -> KeyResultTemplate {
    KeyResultTemplate {
        title: title.to_string(),
        metric_type: MetricType::Number,
        suggested_target: Some(target),
        description: None,
        start_value: Some(0.0),
        unit: Some("%".to_string()),
        weight: Some(weight),
        scoring_type: Some(scoring),
    }
}

fn request(name: &str) -> SaveTemplateRequest {
    SaveTemplateRequest {
        name: name.to_string(),
        description: Some("Quarterly support commitments".to_string()),
        category: Some("customer-success".to_string()),
        period_kind: Some(PeriodKind::Quarter),
        tags: vec!["support".to_string(), "sla".to_string()],
        objective: Some(ObjectiveTemplate {
            title: "Meet the support SLA".to_string(),
            description: "Keep response and resolution inside the agreed levels.".to_string(),
        }),
        key_results: vec![
            key_result("First response", 95.0, 2.0, ScoringType::Linear),
            key_result("Resolution", 90.0, 1.0, ScoringType::Percentage),
            key_result("Escaped defects", 5.0, 1.0, ScoringType::Inverse),
        ],
    }
}

fn validate_ok(request: &SaveTemplateRequest) -> Option<TemplateSkeleton> {
    match validate_save(request) {
        Ok(skeleton) => Some(skeleton),
        Err(error) => {
            assert!(false, "skeleton must validate, got {error:?}");
            None
        }
    }
}

fn refusal<T>(result: Result<T, TemplateError>) -> Option<TemplateError> {
    match result {
        Ok(_) => {
            assert!(false, "the value must be refused");
            None
        }
        Err(error) => Some(error),
    }
}

#[test]
fn crud_round_trip_preserves_the_whole_skeleton() {
    let Some(skeleton) = validate_ok(&request("Support SLA")) else {
        return;
    };
    let (objective, key_results) = encode_skeleton(&skeleton);

    // Storage keeps the cadence and tags next to the objective and the full key
    // result array in its own column.
    assert_eq!(objective["period_kind"], json!("quarter"));
    assert_eq!(objective["tags"], json!(["support", "sla"]));

    let decoded = decode_skeleton(
        &skeleton.name,
        skeleton.description.clone(),
        skeleton.category.clone(),
        &objective,
        &key_results,
    );
    let Some(decoded) = decoded.ok() else {
        assert!(false, "a stored skeleton must decode");
        return;
    };
    assert_eq!(decoded, skeleton);
    assert_eq!(decoded.key_results.len(), 3);
    assert_eq!(decoded.key_results[0].weight, Some(2.0));
    assert_eq!(
        decoded.key_results[2].scoring_type,
        Some(ScoringType::Inverse)
    );

    // A partial edit keeps every field it does not name.
    let patched = merge_update(
        &decoded,
        &UpdateTemplateRequest {
            name: Some("Support SLA v2".to_string()),
            ..UpdateTemplateRequest::default()
        },
    );
    let Some(patched) = patched.ok() else {
        assert!(false, "a partial edit must validate");
        return;
    };
    assert_eq!(patched.name, "Support SLA v2");
    assert_eq!(patched.key_results, decoded.key_results);
    assert_eq!(patched.tags, decoded.tags);
}

#[test]
fn rename_keeps_key_result_baseline_unit_and_description() {
    let mut save = request("P95 latency");
    save.key_results = vec![KeyResultTemplate {
        title: "P95".to_string(),
        metric_type: MetricType::Number,
        suggested_target: Some(200.0),
        description: Some("Results from canary".to_string()),
        start_value: Some(500.0),
        unit: Some("ms".to_string()),
        weight: Some(3.0),
        scoring_type: Some(ScoringType::Inverse),
    }];
    let Some(stored) = validate_ok(&save) else {
        return;
    };
    let renamed = merge_update(
        &stored,
        &UpdateTemplateRequest {
            name: Some("P95 latency renamed".to_string()),
            ..UpdateTemplateRequest::default()
        },
    );
    let Some(renamed) = renamed.ok() else {
        assert!(false, "a name-only edit must validate");
        return;
    };
    assert_eq!(renamed.key_results, stored.key_results);

    let Some(today) = NaiveDate::from_ymd_opt(2026, 12, 5) else {
        assert!(false, "test date must be valid");
        return;
    };
    let plan = build_apply_plan(&renamed, &ApplyTemplateRequest::default(), today);
    let Some(plan) = plan.ok() else {
        assert!(false, "the plan must be built");
        return;
    };
    let kr = &plan.key_results[0];
    assert_eq!(kr.start_value, 500.0);
    assert_eq!(kr.target_value, 200.0);
    assert_eq!(kr.unit.as_deref(), Some("ms"));
    assert_eq!(kr.description.as_deref(), Some("Results from canary"));
    assert_eq!(kr.weight, 3.0);
    assert_eq!(kr.scoring_type, ScoringType::Inverse);

    let apply = include_str!("templates_apply.rs");
    assert!(apply.contains("description: draft.description.clone()"));
    assert!(apply.contains("current_value: decimal(draft.start_value)"));
    assert!(apply.contains("unit: draft.unit.clone()"));
}

#[test]
fn only_the_creator_or_an_admin_may_edit_an_org_template() {
    let creator = Uuid::from_u128(1);
    let other = Uuid::from_u128(2);

    assert!(can_edit(Some(creator), creator, false, false));
    assert!(can_edit(Some(creator), other, true, false));
    assert!(!can_edit(Some(creator), other, false, false));
    // Seeded rows are immutable even for an admin.
    assert!(!can_edit(None, other, true, true));

    let error = TemplateError::not_owner(Uuid::from_u128(9));
    assert_eq!(error.status(), StatusCode::FORBIDDEN);
    assert_eq!(error.body()["code"], "template_not_owner");

    let seeded = TemplateError::system_read_only(Uuid::from_u128(9));
    assert_eq!(seeded.status(), StatusCode::CONFLICT);
    assert_eq!(seeded.body()["code"], "template_system_read_only");
}

#[test]
fn a_foreign_template_is_out_of_scope_and_answers_404() {
    let org = Uuid::from_u128(10);
    let branch = Uuid::from_u128(11);
    let other_org = Uuid::from_u128(12);
    let other_branch = Uuid::from_u128(13);

    assert!(in_scope(false, org, branch, org, branch));
    // A tenant's own row in another branch of the same org is still foreign.
    assert!(!in_scope(false, org, other_branch, org, branch));
    assert!(!in_scope(false, other_org, branch, org, branch));
    // The seeded library is global.
    assert!(in_scope(true, other_org, other_branch, org, branch));

    let error = TemplateError::not_found(Uuid::from_u128(14));
    assert_eq!(error.status(), StatusCode::NOT_FOUND);
    assert_eq!(error.body()["code"], "template_not_found");
}

#[test]
fn apply_creates_the_complete_tree() {
    let Some(skeleton) = validate_ok(&request("Support SLA")) else {
        return;
    };
    let today = NaiveDate::from_ymd_opt(2026, 12, 5);
    let Some(today) = today else {
        assert!(false, "test date must be valid");
        return;
    };
    let plan = build_apply_plan(&skeleton, &ApplyTemplateRequest::default(), today);
    let Some(plan) = plan.ok() else {
        assert!(false, "the plan must be built");
        return;
    };

    assert_eq!(plan.period, "q4-2026");
    assert_eq!(plan.objective.title, "Meet the support SLA");
    assert_eq!(plan.objective.tags, skeleton.tags);
    assert_eq!(plan.key_results.len(), 3);
    // Weights and scoring types travel with the apply: the created tree is not
    // a title-only skeleton.
    assert_eq!(plan.key_results[0].weight, 2.0);
    assert_eq!(plan.key_results[0].target_value, 95.0);
    assert_eq!(plan.key_results[2].scoring_type, ScoringType::Inverse);
    assert!(plan.key_results.iter().all(|draft| draft.weight > 0.0));
}

#[test]
fn an_explicit_period_overrides_the_skeleton_cadence() {
    let Some(skeleton) = validate_ok(&request("Support SLA")) else {
        return;
    };
    let Some(today) = NaiveDate::from_ymd_opt(2026, 12, 5) else {
        assert!(false, "test date must be valid");
        return;
    };
    let plan = build_apply_plan(
        &skeleton,
        &ApplyTemplateRequest {
            period: Some("Q1 2027".to_string()),
            ..ApplyTemplateRequest::default()
        },
        today,
    );
    let Some(plan) = plan.ok() else {
        assert!(false, "the plan must be built");
        return;
    };
    assert_eq!(plan.period, "Q1 2027");

    let blank = build_apply_plan(
        &skeleton,
        &ApplyTemplateRequest {
            period: Some("   ".to_string()),
            ..ApplyTemplateRequest::default()
        },
        today,
    );
    let Some(error) = refusal(blank) else {
        return;
    };
    assert_eq!(error.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error.body()["field"], "period");
}

#[test]
fn the_default_period_follows_the_cadence() {
    let Some(today) = NaiveDate::from_ymd_opt(2026, 12, 5) else {
        assert!(false, "test date must be valid");
        return;
    };
    assert_eq!(default_period(PeriodKind::Month, today), "m12-2026");
    assert_eq!(default_period(PeriodKind::Quarter, today), "q4-2026");
    assert_eq!(default_period(PeriodKind::Half, today), "h2-2026");
    assert_eq!(default_period(PeriodKind::Annual, today), "annual-2026");
}

#[test]
fn a_duplicate_apply_is_refused_unless_a_copy_is_requested() {
    let existing = Uuid::from_u128(20);
    assert_eq!(
        decide_apply(Some(existing), false),
        ApplyDecision::Duplicate(existing)
    );
    assert_eq!(decide_apply(Some(existing), true), ApplyDecision::Create);
    assert_eq!(decide_apply(None, false), ApplyDecision::Create);

    let error = TemplateError::already_applied(Uuid::from_u128(21), existing, "q4-2026");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(error.body()["code"], "template_already_applied");
    assert_eq!(error.body()["objective_id"], existing.to_string());
    assert_eq!(error.body()["period"], "q4-2026");
}

#[test]
fn a_malformed_skeleton_is_a_typed_422_and_never_a_partial_write() {
    let mut missing_objective = request("No objective");
    missing_objective.objective = None;
    let Some(error) = refusal(validate_save(&missing_objective)) else {
        return;
    };
    assert_eq!(error.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error.body()["code"], "template_invalid");
    assert_eq!(error.body()["field"], "objective");

    let mut blank_name = request("   ");
    blank_name.name = "   ".to_string();
    let Some(error) = refusal(validate_save(&blank_name)) else {
        return;
    };
    assert_eq!(error.body()["field"], "name");
    assert_eq!(error.body()["reason"], "required");

    let mut no_key_results = request("No KRs");
    no_key_results.key_results = Vec::new();
    let Some(error) = refusal(validate_save(&no_key_results)) else {
        return;
    };
    assert_eq!(error.body()["field"], "key_results");

    let mut zero_weight = request("Zero weight");
    zero_weight.key_results[0].weight = Some(0.0);
    let Some(error) = refusal(validate_save(&zero_weight)) else {
        return;
    };
    assert_eq!(error.body()["field"], "key_results[0].weight");
    assert_eq!(error.body()["reason"], "not_positive");

    let mut long_tag = request("Long tag");
    long_tag.tags = vec!["x".repeat(MAX_TAG + 1)];
    let Some(error) = refusal(validate_save(&long_tag)) else {
        return;
    };
    assert_eq!(error.body()["field"], "tags");
    assert_eq!(error.body()["reason"], "too_long");
}

#[test]
fn an_unreadable_stored_skeleton_is_a_typed_422() {
    let decoded = decode_skeleton(
        "Broken",
        None,
        None,
        &json!({ "title": 42 }),
        &json!([{ "title": "x" }]),
    );
    let Some(error) = refusal(decoded) else {
        return;
    };
    assert_eq!(error.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error.body()["code"], "template_invalid_skeleton");

    let decoded = decode_skeleton("Broken", None, None, &json!({}), &json!([]));
    let Some(error) = refusal(decoded) else {
        return;
    };
    assert_eq!(error.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[test]
fn request_bodies_are_validated_before_any_write() {
    let result: Result<SaveTemplateRequest, TemplateError> =
        parse_body(br#"{"name":"No skeleton"}"#, "body");
    let Some(request) = result.ok() else {
        assert!(false, "the body is readable JSON");
        return;
    };
    let Some(error) = refusal(validate_save(&request)) else {
        return;
    };
    assert_eq!(error.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let empty: Result<SaveTemplateRequest, TemplateError> = parse_body(b"", "body");
    let Some(error) = refusal(empty) else {
        return;
    };
    assert_eq!(error.body()["reason"], "required");

    let apply: Result<ApplyTemplateRequest, TemplateError> = parse_optional_body(b"  ", "body");
    assert!(apply.is_ok());
    let copy: Result<ApplyTemplateRequest, TemplateError> =
        parse_optional_body(br#"{"copy":true}"#, "body");
    assert!(matches!(copy, Ok(request) if request.copy));
}

#[test]
fn the_system_library_is_five_valid_distinct_templates() {
    let seeds = system_templates();
    assert_eq!(seeds.len(), 5);
    let mut names = Vec::new();
    for seed in &seeds {
        let Some(skeleton) = validate_ok(seed) else {
            return;
        };
        assert!(
            skeleton.name != "Retail sell-through" || skeleton.period_kind == PeriodKind::Month
        );
        names.push(skeleton.name);
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 5);
}

#[test]
fn deleting_a_template_cannot_reach_an_applied_objective() {
    // An apply copies the skeleton into `okr_objectives`/`okr_key_results`, so
    // the delete path must never mention either table. This is the structural
    // half of "delete leaves applied objectives intact".
    let store = include_str!("templates_store.rs");
    for forbidden in ["okr_objectives::", "okr_key_results::", "okr_checkins::"] {
        assert!(
            !store.contains(forbidden),
            "the template store must not touch {forbidden}"
        );
    }
    assert!(store.contains("diesel::delete("));
    assert!(store.contains("okr_templates::table"));

    // The apply path writes the whole tree in one transaction.
    let apply = include_str!("templates_apply.rs");
    assert!(apply.contains("conn.transaction"));
    assert!(apply.contains("insert_into(okr_objectives::table)"));
    assert!(apply.contains("insert_into(okr_key_results::table)"));
    assert!(apply.contains("pg_advisory_xact_lock"));
    assert!(apply.contains("usage_count.eq(okr_templates::usage_count + 1)"));
}
