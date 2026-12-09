//! Offline acceptance tests for the clothing-retailer launch pack (#3229).
//!
//! No database is needed: the seed writes exactly what these tests inspect, the
//! idempotency rule is the `pending_*` helpers, and the template half is decoded
//! through the goals crate's own types — the same ones the template endpoints
//! read — so an invalid metric or scoring label fails the test.

use super::*;
use botanalytics::goals_types::{KeyResultTemplate, PeriodKind};
use chrono::NaiveDate;

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 8, 10).expect("2026-08-10 is a valid date")
}

fn objective(pack: &GoalPack, focus: Focus) -> &PackObjective {
    pack.objectives
        .iter()
        .find(|objective| objective.focus == focus)
        .expect("the pack ships one objective per focus")
}

#[test]
fn pack_covers_the_three_launch_focuses() {
    let pack = clothing_retailer_pack();
    assert_eq!(pack.objectives.len(), 3);
    for focus in Focus::all() {
        let count = pack
            .objectives
            .iter()
            .filter(|objective| objective.focus == focus)
            .count();
        assert_eq!(
            count,
            1,
            "focus {} must have exactly one objective",
            focus.label()
        );
    }
}

#[test]
fn the_pack_passes_the_full_contract() {
    let pack = clothing_retailer_pack();
    assert_eq!(validate_pack(&pack), Ok(()));
}

#[test]
fn sell_through_is_a_company_objective_without_a_unit() {
    let pack = clothing_retailer_pack();
    let sell_through = objective(&pack, Focus::SellThrough);

    assert_eq!(sell_through.level, "company");
    assert_eq!(sell_through.department, None);
    assert_eq!(sell_through.team, None);
    assert_eq!(sell_through.parent, None);
    assert_eq!(sell_through.visibility, "organization");
    assert!(sell_through.title.contains("80%"));
    assert_eq!(sell_through.key_results.len(), 3);
}

#[test]
fn restock_is_a_department_objective_that_aligns_to_the_company_goal() {
    let pack = clothing_retailer_pack();
    let restock = objective(&pack, Focus::Restock);
    let sell_through = objective(&pack, Focus::SellThrough);

    assert_eq!(restock.level, "department");
    assert_eq!(restock.department.as_deref(), Some("retail-operations"));
    assert_eq!(restock.team, None);
    assert_eq!(restock.parent.as_deref(), Some(sell_through.title.as_str()));
    assert_eq!(restock.visibility, "team");
}

#[test]
fn campaign_reach_is_a_team_objective_inside_marketing() {
    let pack = clothing_retailer_pack();
    let campaign = objective(&pack, Focus::CampaignReach);
    let team = pack
        .teams
        .iter()
        .find(|unit| unit.slug == "lifecycle-campaigns")
        .expect("campaign team");

    assert_eq!(campaign.level, "team");
    assert_eq!(campaign.department.as_deref(), Some("marketing"));
    assert_eq!(campaign.team.as_deref(), Some("lifecycle-campaigns"));
    assert_eq!(team.parent.as_deref(), Some("marketing"));
    assert_eq!(campaign.visibility, "team");
}

#[test]
fn the_unit_tree_is_a_company_departments_and_teams_chain() {
    let pack = clothing_retailer_pack();

    assert_eq!(pack.company.kind, "company");
    assert_eq!(pack.company.parent, None);
    assert_eq!(pack.departments.len(), 2);
    for department in &pack.departments {
        assert_eq!(department.kind, "department");
        assert_eq!(
            department.parent.as_deref(),
            Some(pack.company.slug.as_str())
        );
    }
    assert_eq!(pack.teams.len(), 2);
    let campaign_team = pack
        .teams
        .iter()
        .find(|unit| unit.slug == "lifecycle-campaigns")
        .expect("campaign team");
    assert_eq!(campaign_team.parent.as_deref(), Some("marketing"));
    let replenishment = pack
        .teams
        .iter()
        .find(|unit| unit.slug == "store-replenishment")
        .expect("replenishment team");
    assert_eq!(replenishment.parent.as_deref(), Some("retail-operations"));
}

#[test]
fn every_key_result_is_measurable_with_a_sane_number() {
    let pack = clothing_retailer_pack();
    for objective in &pack.objectives {
        assert!(!objective.key_results.is_empty());
        for key_result in &objective.key_results {
            assert!(key_result.weight > 0.0);
            assert!(!key_result.unit.trim().is_empty());
            assert!(key_result.current_value >= 0.0);
            assert!(key_result.description.contains(key_result.cadence.human()));
            let reaches = match key_result.scoring_type.as_str() {
                "inverse" => key_result.current_value <= key_result.start_value,
                _ => key_result.current_value <= key_result.target_value,
            };
            assert!(
                reaches,
                "{}: the seed value must sit inside the scoring span",
                key_result.title
            );
        }
    }
    let totals: Vec<usize> = pack
        .objectives
        .iter()
        .map(|objective| objective.key_results.len())
        .collect();
    assert_eq!(totals, vec![3, 3, 3]);
}

#[test]
fn validation_refuses_a_company_objective_that_carries_a_unit() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[0].department = Some("marketing".to_string());

    let error = validate_pack(&pack).expect_err("a company objective may not own a unit");
    assert!(error.contains("unit_not_allowed"), "{error}");
}

#[test]
fn validation_refuses_a_team_objective_without_its_department() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[2].department = None;

    let error = validate_pack(&pack).expect_err("a team objective needs both units");
    assert!(error.contains("unit_required"), "{error}");
}

#[test]
fn validation_refuses_a_team_outside_the_named_department() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[2].team = Some("store-replenishment".to_string());

    let error = validate_pack(&pack).expect_err("the team must sit in the department");
    assert!(error.contains("unit_department"), "{error}");
}

#[test]
fn validation_refuses_an_alignment_across_departments() {
    let mut pack = clothing_retailer_pack();
    // Parent = restock (retail-operations), child = campaign (marketing).
    pack.objectives[2].parent = Some(pack.objectives[1].title.clone());

    let error = validate_pack(&pack).expect_err("a department only aligns within itself");
    assert!(error.contains("cross_department"), "{error}");
}

#[test]
fn validation_refuses_a_non_positive_weight() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[0].key_results[0].weight = 0.0;

    let error = validate_pack(&pack).expect_err("weight must be positive");
    assert!(error.contains("not_positive"), "{error}");
}

#[test]
fn validation_refuses_inverse_scoring_when_lower_is_numerically_higher() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[0].key_results[2].start_value = 10.0;
    pack.objectives[0].key_results[2].target_value = 30.0;

    let error = validate_pack(&pack).expect_err("inverse needs start above target");
    assert!(
        error.contains("inverse_needs_start_above_target"),
        "{error}"
    );
}

#[test]
fn validation_refuses_an_unknown_metric_type() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[0].key_results[0].metric_type = "percentage_points".to_string();

    let error = validate_pack(&pack).expect_err("only the four API metric types are accepted");
    assert!(error.contains("metric_type"), "{error}");
}

#[test]
fn validation_refuses_a_key_result_without_its_cadence_in_the_text() {
    let mut pack = clothing_retailer_pack();
    pack.objectives[1].key_results[0].description = "Hours without stock.".to_string();

    let error = validate_pack(&pack).expect_err("the cadence must be readable in the row");
    assert!(error.contains("cadence_missing"), "{error}");
}

#[test]
fn the_template_decodes_from_the_stored_shape_the_api_reads() {
    let pack = clothing_retailer_pack();
    let (objective_json, key_results_json) = template_skeleton_json(&pack);

    let stored: StoredObjective =
        serde_json::from_value(objective_json).expect("objective half decodes");
    assert_eq!(stored.title, pack.template.objective_title);
    assert_eq!(stored.description, pack.template.objective_description);
    assert_eq!(stored.period_kind, Some(PeriodKind::Quarter));
    assert_eq!(stored.tags, pack.template.tags);

    // `KeyResultTemplate` is the struct `decode_skeleton` deserializes, so this
    // line proves the labels, optionals and numbers the seed writes are the ones
    // the endpoint accepts — a local mirror with `String` fields would not.
    let key_results: Vec<KeyResultTemplate> =
        serde_json::from_value(key_results_json).expect("key result half decodes");
    assert_eq!(key_results.len(), pack.template.key_results.len());
    for (stored, shipped) in key_results.iter().zip(pack.template.key_results.iter()) {
        assert_eq!(stored.title, shipped.title);
        assert_eq!(
            serde_json::to_value(&stored.metric_type).expect("metric type serializes"),
            serde_json::json!(shipped.metric_type)
        );
        assert_eq!(
            serde_json::to_value(&stored.scoring_type).expect("scoring type serializes"),
            serde_json::json!(shipped.scoring_type)
        );
        assert_eq!(stored.unit.as_deref(), Some(shipped.unit.as_str()));
        assert_eq!(stored.suggested_target, Some(shipped.target_value));
        assert_eq!(stored.start_value, Some(shipped.start_value));
        assert_eq!(stored.weight, Some(shipped.weight as f32));
        let description = stored.description.as_deref().expect("description travels");
        assert!(description.contains(shipped.cadence.human()));
    }
}

#[test]
fn the_template_applies_into_the_quarter_of_today() {
    let pack = clothing_retailer_pack();
    let plan = template_plan(&pack, today()).expect("the shipped template applies");

    assert_eq!(plan.period, "q3-2026");
    assert_eq!(plan.objective_title, "Sell through the summer collection");
    assert_eq!(plan.key_results.len(), 3);
    assert!(plan.tags.contains(&"retail".to_string()));
    // The template objective is distinct from the seeded company objective, so
    // the duplicate rule of the apply endpoint cannot fire on a fresh branch.
    assert!(pack
        .objectives
        .iter()
        .all(|objective| objective.title != plan.objective_title));
}

#[test]
fn a_second_seed_run_finds_nothing_pending() {
    let pack = clothing_retailer_pack();
    let stored_titles: Vec<String> = pack
        .objectives
        .iter()
        .map(|objective| objective.title.clone())
        .collect();
    let stored_names = vec![pack.template.name.clone()];

    assert!(pending_objectives(&pack, &stored_titles).is_empty());
    for objective in &pack.objectives {
        let stored_key_results: Vec<String> = objective
            .key_results
            .iter()
            .map(|key_result| key_result.title.clone())
            .collect();
        assert!(pending_key_results(objective, &stored_key_results).is_empty());
    }
    assert!(!pending_template(&pack, &stored_names));
}

#[test]
fn the_first_seed_run_finds_every_objective_and_key_result_pending() {
    let pack = clothing_retailer_pack();
    let pending = pending_objectives(&pack, &[]);
    assert_eq!(pending.len(), 3);
    for objective in &pack.objectives {
        assert_eq!(pending_key_results(objective, &[]).len(), 3);
    }
    assert!(pending_template(&pack, &[]));
}

#[test]
fn a_partially_seeded_branch_only_gets_the_missing_rows() {
    let pack = clothing_retailer_pack();
    let stored = vec![pack.objectives[0].title.clone()];

    let pending = pending_objectives(&pack, &stored);
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].focus, Focus::Restock);
    assert_eq!(pending[1].focus, Focus::CampaignReach);

    let stored_key_results = vec![pack.objectives[1].key_results[0].title.clone()];
    let pending_key_results = pending_key_results(&pack.objectives[1], &stored_key_results);
    assert_eq!(pending_key_results.len(), 2);
    assert_eq!(pending_key_results[0].title, "Replenishment lead time");
}

#[test]
fn the_season_window_straddles_today_and_uses_a_valid_period_key() {
    let season = season_window(today());

    assert_eq!(season.key, "season-2026");
    assert_eq!(season.label, "Season 2026");
    assert_eq!(
        season.start,
        NaiveDate::from_ymd_opt(2026, 6, 29).expect("start")
    );
    assert_eq!(
        season.end,
        NaiveDate::from_ymd_opt(2026, 9, 29).expect("end")
    );
    assert!(season.start < season.end);
    assert!(season.start <= today() && today() <= season.end);
    // Mirrors `period_custom::validate_key`: lowercase, alnum plus - _ . and
    // at most 50 characters.
    assert!(season.key.len() <= 50);
    assert!(season
        .key
        .chars()
        .all(|character| character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '-'
            || character == '_'
            || character == '.'));
}

/// The objective half exactly as `templates_plan::StoredObjective` decodes it.
#[derive(serde::Deserialize)]
struct StoredObjective {
    title: String,
    description: String,
    period_kind: Option<PeriodKind>,
    tags: Vec<String>,
}
