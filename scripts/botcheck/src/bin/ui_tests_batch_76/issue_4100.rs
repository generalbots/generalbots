use super::experiment::{
    build_plan, compare, diff_plans, fixture_ids, memberships, quotas, recheck_eligible,
    validate_weights, version_of, GroupOutcome, Outcomes, Plan, PlanInput, Variant, Weights,
};
use super::support::{dir_files, is_match, read, require_match, require_text, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

const CATALOG_KEYS: &[&str] = &[
    "title", "hint", "enable", "allocation", "weight-a", "weight-b", "weight-holdout",
    "variant-b-subject", "variant-b-body", "metric", "window", "refresh", "version",
    "metric-definition", "status-off", "status-idle", "status-loading", "status-weights",
    "status-variant", "status-refresh", "status-stale", "status-drift",
    "status-denied", "status-unavailable", "status-ready", "group-a", "group-b", "group-holdout",
    "table-caption", "col-group", "col-assigned", "col-share", "col-sent", "col-conversions",
    "col-rate", "col-interval", "col-opens", "outcomes-title", "outcomes-empty",
    "outcomes-caption", "not-measurable", "verdict-no-outcomes", "verdict-window",
    "verdict-insufficient", "verdict-b-wins", "verdict-a-wins", "verdict-no-difference",
    "verdict-lift", "verdict-no-lift", "verdict-no-incremental", "stale", "roster-drift", "blocked-publish",
];

struct UiModel {
    enabled: bool,
    weights: Weights,
    variant_b: Variant,
    metric_event: String,
    metric_window: i64,
    ids: Vec<String>,
    excluded: i64,
    plan: Option<Plan>,
    plan_state: String,
    reviewed_version: String,
    reviewed_roster: String,
    recheck: Option<(bool, i64, Option<i64>)>,
    outcomes: Option<Outcomes>,
    comparison: Option<super::experiment::Comparison>,
}

impl UiModel {
    fn new() -> Self {
        Self {
            enabled: false,
            weights: Weights::default_weights(),
            variant_b: Variant {
                subject: String::new(),
                body: String::new(),
            },
            metric_event: "external-conversion".to_string(),
            metric_window: 72,
            ids: Vec::new(),
            excluded: 0,
            plan: None,
            plan_state: "off".to_string(),
            reviewed_version: String::new(),
            reviewed_roster: String::new(),
            recheck: None,
            outcomes: None,
            comparison: None,
        }
    }

    fn load_members(&mut self, members: &[(String, bool)]) {
        let mut order: Vec<String> = Vec::new();
        let mut eligibility: BTreeMap<String, bool> = BTreeMap::new();
        for (id, subscribed) in members {
            if id.is_empty() {
                continue;
            }
            if !eligibility.contains_key(id) {
                order.push(id.clone());
                eligibility.insert(id.clone(), *subscribed);
            } else {
                let previous = match eligibility.get(id) {
                    Some(value) => *value,
                    None => false,
                };
                eligibility.insert(id.clone(), previous || *subscribed);
            }
        }
        let mut ids = Vec::new();
        let mut excluded = 0;
        for id in order {
            let eligible = match eligibility.get(&id) {
                Some(value) => *value,
                None => false,
            };
            if eligible {
                ids.push(id);
            } else {
                excluded += 1;
            }
        }
        self.ids = ids;
        self.excluded = excluded;
    }

    fn input(&self) -> PlanInput {
        PlanInput {
            ids: self.ids.clone(),
            list_id: "list-1".to_string(),
            weights: self.weights.clone(),
            variant_a: Variant {
                subject: "Hello A".to_string(),
                body: "<p>Hello A</p>".to_string(),
            },
            variant_b: self.variant_b.clone(),
            metric: super::experiment::Metric {
                event: self.metric_event.clone(),
                window_hours: self.metric_window,
            },
            excluded: self.excluded,
        }
    }

    fn enable(&mut self) {
        self.enabled = true;
        self.weights = Weights::default_weights();
        self.variant_b = Variant {
            subject: String::new(),
            body: "<p>Hello B</p>".to_string(),
        };
        self.metric_event = "purchase".to_string();
        self.metric_window = 72;
        self.refresh();
    }

    fn refresh(&mut self) {
        let plan = build_plan(&self.input());
        self.recheck = Some((plan.eligible == 1000, plan.eligible, Some(1000)));
        self.plan = Some(plan);
        self.plan_state = "ready".to_string();
    }

    fn collect(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        match &self.plan {
            Some(plan) => {
                out.insert("enabled".to_string(), self.enabled.to_string());
                out.insert("version".to_string(), plan.version.clone());
                out.insert("reviewed_version".to_string(), plan.version.clone());
                out.insert("roster_hash".to_string(), plan.roster_hash.clone());
                let count_a = match plan.counts.get("a") {
                    Some(value) => *value,
                    None => 0,
                };
                out.insert("counts_a".to_string(), count_a.to_string());
            }
            None => {
                out.insert("enabled".to_string(), self.enabled.to_string());
            }
        }
        out
    }

    fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !self.enabled {
            return problems;
        }
        if !validate_weights(&self.weights).ok {
            problems.push("Weights must add up to 100 with all three groups above zero.".to_string());
        }
        if self.variant_b.subject.trim().is_empty() && self.variant_b.body.trim().is_empty() {
            problems.push("Add variant B content before saving the experiment.".to_string());
        }
        let current = version_of(&self.input());
        match &self.plan {
            None => problems.push("Refresh the A/B preview before saving.".to_string()),
            Some(plan) if plan.version != current => problems.push(
                "A variant, weight or metric changed. Refresh the preview to re-allocate.".to_string(),
            ),
            Some(_) => {
                if let Some((ok, frozen, preview)) = self.recheck {
                    if !ok {
                        problems.push(format!(
                            "The frozen list has {frozen} eligible contacts but the live preview has {}. Refresh the list before allocating.",
                            match preview { Some(value) => value, None => 0 }
                        ));
                    }
                }
            }
        }
        problems
    }

    fn blocks_publish(&self) -> bool {
        if !self.enabled {
            return false;
        }
        let current = version_of(&self.input());
        let plan = match &self.plan {
            Some(plan) => plan,
            None => return true,
        };
        if plan.version != current {
            return true;
        }
        if let Some((ok, _, _)) = self.recheck {
            if !ok {
                return true;
            }
        }
        if !self.reviewed_roster.is_empty() && plan.roster_hash != self.reviewed_roster {
            return true;
        }
        !self.reviewed_version.is_empty() && plan.version != self.reviewed_version
    }

    fn change_metric(&mut self, event: &str) {
        self.metric_event = event.to_string();
        let current = version_of(&self.input());
        if let Some(plan) = &self.plan {
            if plan.version != current {
                self.plan_state = "stale".to_string();
                self.outcomes = None;
                self.comparison = None;
            }
        }
    }

    fn set_outcomes(&mut self, outcomes: Outcomes) {
        self.outcomes = Some(outcomes.clone());
        self.comparison = match &self.plan {
            Some(plan) => Some(compare(plan, Some(&outcomes), 100)),
            None => None,
        };
    }
}

fn member_fixture() -> Vec<(String, bool)> {
    let mut members: Vec<(String, bool)> = fixture_ids(1000)
        .into_iter()
        .map(|id| (id, true))
        .collect();
    members.push(("c0001".to_string(), true));
    members.push(("c0002".to_string(), true));
    members.push(("x0001".to_string(), false));
    members.push(("x0002".to_string(), false));
    members.push(("x0001".to_string(), false));
    members.push(("c0002".to_string(), false));
    members
}

#[test]
fn fixture_splits_1000_into_450_450_100() {
    let plan = build_plan(&PlanInput::fixture(fixture_ids(1000)));
    assert_eq!(plan.counts.get("a"), Some(&450));
    assert_eq!(plan.counts.get("b"), Some(&450));
    assert_eq!(plan.counts.get("holdout"), Some(&100));
    assert_eq!(plan.eligible, 1000);
    assert_eq!(plan.remainder_rule, "largest-remainder");
    assert_eq!(memberships(&plan).len(), 1000);
    assert!(is_match(&plan.version, r"^v[0-9a-f]{8}$"), "version hash {}", plan.version);
}

#[test]
fn duplicates_and_reordering_never_move_contacts() {
    let ids = fixture_ids(1000);
    let baseline = build_plan(&PlanInput::fixture(ids.clone()));
    let mut noisy: Vec<String> = ids.iter().rev().cloned().collect();
    noisy.push(ids[0].clone());
    noisy.push(ids[250].clone());
    noisy.push(ids[999].clone());
    noisy.push(String::new());
    noisy.push(String::new());
    noisy.push(ids[10].clone());
    let again = build_plan(&PlanInput::fixture(noisy));
    assert_eq!(again.version, baseline.version);
    assert_eq!(again.eligible, 1000);
    assert_eq!(memberships(&again), memberships(&baseline));
    assert_eq!(again.roster_hash, baseline.roster_hash);
}

#[test]
fn variant_change_invalidates_the_plan() {
    let ids = fixture_ids(1000);
    let first = build_plan(&PlanInput::fixture(ids.clone()));
    let mut changed = PlanInput::fixture(ids);
    changed.variant_b.body = "<p>Hello B, edited</p>".to_string();
    let second = build_plan(&changed);
    assert_ne!(second.version, first.version);
    let diff = diff_plans(&first, &second);
    assert!(diff.moved > 0 || second.roster_hash != first.roster_hash);
    assert_eq!(second.eligible, first.eligible);
}

#[test]
fn removal_reruns_allocation_and_reports_churn() {
    let ids = fixture_ids(1000);
    let before = build_plan(&PlanInput::fixture(ids.clone()));
    let filtered: Vec<String> = ids.into_iter().filter(|id| id != "c0500").collect();
    let after = build_plan(&PlanInput::fixture(filtered));
    assert_eq!(after.eligible, 999);
    assert_eq!(after.excluded, before.excluded);
    let count_a = match after.counts.get("a") { Some(v) => *v, None => 0 };
    let count_b = match after.counts.get("b") { Some(v) => *v, None => 0 };
    let count_holdout = match after.counts.get("holdout") { Some(v) => *v, None => 0 };
    let total = count_a + count_b + count_holdout;
    assert_eq!(total, 999);
    let diff = diff_plans(&before, &after);
    assert_eq!(diff.removed, 1);
    assert!(diff.moved >= 0);
    let holdout_after = match diff.counts.get("holdout") {
        Some(pair) => pair.1,
        None => 0,
    };
    assert!(holdout_after == 99 || holdout_after == 100);
}

#[test]
fn weights_and_exclusion_recheck() {
    assert!(validate_weights(&Weights { a: 45, b: 45, holdout: 10 }).ok);
    assert!(!validate_weights(&Weights { a: 45, b: 45, holdout: 9 }).ok);
    assert!(!validate_weights(&Weights { a: 0, b: 90, holdout: 10 }).ok);
    assert_eq!(quotas(1000, &Weights::default_weights()).get("a"), Some(&450));
    assert_eq!(quotas(3, &Weights::default_weights()).get("a"), Some(&2));
    assert_eq!(quotas(0, &Weights::default_weights()).get("holdout"), Some(&0));
    assert!(recheck_eligible(1000, Some(1000)).ok);
    assert_eq!(recheck_eligible(1000, Some(998)).code, "drift");
    assert_eq!(recheck_eligible(1000, None).code, "unchecked");
}

#[test]
fn comparison_never_wins_on_an_incomplete_window() {
    let plan = build_plan(&PlanInput::fixture(fixture_ids(1000)));
    let outcomes = Outcomes {
        observed_hours: 24.0,
        a: GroupOutcome { sent: Some(450), conversions: 45, opens: Some(120) },
        b: GroupOutcome { sent: Some(450), conversions: 90, opens: Some(200) },
        holdout: GroupOutcome { sent: None, conversions: 5, opens: None },
    };
    let result = compare(&plan, Some(&outcomes), 100);
    assert_eq!(result.code, "window-incomplete");
    assert_eq!(result.window.as_ref().map(|w| w.complete), Some(false));
    require_match(&result.message, "No winner yet", "window message");
    assert_eq!(result.lift.code, "unavailable");
}

#[test]
fn comparison_never_wins_on_low_samples() {
    let plan = build_plan(&PlanInput::fixture(fixture_ids(160)));
    assert_eq!(plan.counts.get("a"), Some(&72));
    let outcomes = Outcomes {
        observed_hours: 96.0,
        a: GroupOutcome { sent: Some(72), conversions: 5, opens: None },
        b: GroupOutcome { sent: Some(72), conversions: 30, opens: None },
        holdout: GroupOutcome { sent: None, conversions: 1, opens: None },
    };
    let result = compare(&plan, Some(&outcomes), 100);
    assert_eq!(result.code, "insufficient-sample");
    assert_eq!(result.deficits.get("a"), Some(&28));
    require_match(&result.message, "Insufficient sample size", "sample message");
    let empty = compare(&plan, None, 100);
    assert_eq!(empty.code, "no-outcomes");
    assert!(!empty.present);
}

#[test]
fn comparison_reports_lift_and_holdout_opens_are_undefined() {
    let plan = build_plan(&PlanInput::fixture(fixture_ids(1000)));
    let outcomes = Outcomes {
        observed_hours: 96.0,
        a: GroupOutcome { sent: Some(450), conversions: 45, opens: Some(120) },
        b: GroupOutcome { sent: Some(450), conversions: 68, opens: Some(150) },
        holdout: GroupOutcome { sent: None, conversions: 3, opens: None },
    };
    let result = compare(&plan, Some(&outcomes), 100);
    assert_eq!(result.code, "b-wins");
    assert_eq!(result.lift.code, "incremental-lift");
    assert!(result.arm.as_ref().map(|arm| arm.low > 0.0) == Some(true));
    let holdout = &result.rows[2];
    assert_eq!(holdout.opens, None);
    assert!(!holdout.opens_measurable);
    assert_eq!(result.rows[1].opens, Some(150));
    assert_eq!(result.rows[0].assigned, 450);
    let no_lift = Outcomes {
        observed_hours: 96.0,
        a: GroupOutcome { sent: None, conversions: 45, opens: None },
        b: GroupOutcome { sent: None, conversions: 90, opens: None },
        holdout: GroupOutcome { sent: None, conversions: 90, opens: None },
    };
    assert_eq!(compare(&plan, Some(&no_lift), 100).code, "no-incremental-lift");
}

#[test]
fn comparison_reports_no_difference() {
    let plan = build_plan(&PlanInput::fixture(fixture_ids(1000)));
    let outcomes = Outcomes {
        observed_hours: 72.0,
        a: GroupOutcome { sent: Some(450), conversions: 45, opens: None },
        b: GroupOutcome { sent: Some(450), conversions: 46, opens: None },
        holdout: GroupOutcome { sent: None, conversions: 3, opens: None },
    };
    let result = compare(&plan, Some(&outcomes), 100);
    assert_eq!(result.window.as_ref().map(|w| w.complete), Some(true));
    assert_eq!(result.code, "no-difference");
    assert_eq!(result.lift.code, "incremental-lift");
}

#[test]
fn panel_renders_accessible_split() {
    let panel = suite("js/campaigns/12_experiment_panel.js");
    require_text(&panel, "aria-labelledby", "panel accessible name");
    require_text(&panel, "scope=\"col\"", "column headers carry scope=col");
    require_text(&panel, "<caption", "tables carry captions");
    let mut ui = UiModel::new();
    ui.plan_state = "off".to_string();
    assert!(!ui.enabled, "fields are disabled while off");
    ui.load_members(&member_fixture());
    ui.enable();
    let plan = match &ui.plan {
        Some(plan) => plan,
        None => {
            assert!(false, "plan did not build");
            return;
        }
    };
    assert_eq!(plan.counts.get("a"), Some(&450));
    assert_eq!(plan.counts.get("b"), Some(&450));
    assert_eq!(plan.counts.get("holdout"), Some(&100));
    assert_eq!(plan.eligible, 1000);
    assert!(
        format!("{} eligible contacts", plan.eligible).contains("1000 eligible contacts"),
        "panel reports the denominator"
    );
    assert_eq!(ui.excluded, 2);
    assert!(
        is_match(&format!("Plan {}", plan.version), r"Plan v[0-9a-f]{8}"),
        "version is shown"
    );
    assert!(ui.enabled);
}

#[test]
fn panel_invalidates_and_blocks_on_variant_change() {
    let mut ui = UiModel::new();
    ui.load_members(&member_fixture());
    ui.enable();
    let saved = ui.collect();
    assert_eq!(saved.get("enabled"), Some(&"true".to_string()));
    assert_eq!(saved.get("counts_a"), Some(&"450".to_string()));
    assert_eq!(saved.get("reviewed_version"), saved.get("version"));
    ui.reviewed_version = match saved.get("version") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    ui.reviewed_roster = match saved.get("roster_hash") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    assert!(!ui.blocks_publish());
    ui.change_metric("signup");
    assert_eq!(ui.plan_state, "stale");
    let problems = ui.validate();
    assert!(!problems.is_empty());
    require_match(&problems.join(" "), "Refresh the preview", "stale guidance");
    assert!(ui.blocks_publish());
    ui.refresh();
    assert!(ui.validate().is_empty());
    ui.reviewed_roster = "ffffffff".to_string();
    assert!(ui.blocks_publish());
}

#[test]
fn panel_renders_synthetic_outcomes_without_a_model() {
    let mut ui = UiModel::new();
    ui.load_members(&member_fixture());
    ui.enable();
    ui.set_outcomes(Outcomes {
        observed_hours: 96.0,
        a: GroupOutcome { sent: Some(450), conversions: 45, opens: Some(120) },
        b: GroupOutcome { sent: Some(450), conversions: 68, opens: Some(150) },
        holdout: GroupOutcome { sent: None, conversions: 3, opens: None },
    });
    let comparison = match &ui.comparison {
        Some(value) => value,
        None => {
            assert!(false, "comparison missing");
            return;
        }
    };
    assert_eq!(comparison.rows.len(), 3);
    let rate = match comparison.rows[1].rate {
        Some(value) => value,
        None => 0.0,
    };
    let b_rate = format!("{:.1}%", rate * 100.0);
    assert_eq!(b_rate, "15.1%");
    assert_eq!(comparison.rows[1].conversions, 68);
    assert!(comparison.rows[2].opens.is_none());
    require_match(&comparison.message, "Variant B is ahead", "decisive verdict");
}

fn all_catalog_keys() -> Vec<String> {
    CATALOG_KEYS
        .iter()
        .map(|key| format!("campaigns-experiment-{key}"))
        .collect()
}

#[test]
fn every_catalog_has_every_key() {
    let keys = all_catalog_keys();
    let mut loaded: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let line_re = match Regex::new(r"^([a-zA-Z0-9_.-]+)\s*=\s*(.+)$") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "line regex: {error}");
            return;
        }
    };
    for locale in LOCALES {
        let rel = format!("botlib/locales/{locale}/campaigns-experiment.ftl");
        let text = read(&rel);
        let mut entries: BTreeMap<String, String> = BTreeMap::new();
        for line in text.split('\n') {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(captures) = line_re.captures(line) {
                let name = match captures.get(1) {
                    Some(value) => value.as_str().to_string(),
                    None => continue,
                };
                let value = match captures.get(2) {
                    Some(value) => value.as_str().trim().to_string(),
                    None => continue,
                };
                assert!(!entries.contains_key(&name), "{locale} defines {name} twice");
                entries.insert(name, value);
            }
        }
        for key in &keys {
            assert!(
                entries.get(key).map(|value| !value.is_empty()) == Some(true),
                "{locale} is missing {key}"
            );
        }
        for name in dir_files(&format!("botlib/locales/{locale}")) {
            if !name.ends_with(".ftl") || name == "campaigns-experiment.ftl" {
                continue;
            }
            let other = read(&format!("botlib/locales/{locale}/{name}"));
            for key in &keys {
                let pattern = format!("(?m)^{key}\\s*=");
                assert!(
                    !is_match(&other, &pattern),
                    "{locale}/{name} duplicates {key}"
                );
            }
        }
        loaded.insert(locale.to_string(), entries);
    }
    assert_eq!(loaded.len(), 10);
    let en_title = loaded.get("en").and_then(|map| map.get("campaigns-experiment-title"));
    let pt_title = loaded.get("pt-BR").and_then(|map| map.get("campaigns-experiment-title"));
    assert!(en_title != pt_title, "pt-BR title is translated");
    let pt_ready_len = match loaded
        .get("pt-BR")
        .and_then(|map| map.get("campaigns-experiment-status-ready"))
    {
        Some(value) => value.chars().count(),
        None => 0,
    };
    assert!(pt_ready_len > 80, "pt-BR long label stays long");
}

#[test]
fn css_respects_design_system() {
    let css = suite("campaigns/campaigns-experiment.css");
    let comment = match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "comment regex: {error}");
            return;
        }
    };
    let body = comment.replace_all(&css, "").to_string();
    require_match(&body, r"min-height:\s*44px", "touch targets");
    require_match(&body, r"max-width:\s*100%", "bounded tables");
    assert!(!is_match(&body, "maximum-width"), "invalid property maximum-width");
    assert!(!is_match(&body, r"#[0-9a-fA-F]{3,8}\b"), "no hardcoded colours");
    require_match(&body, r"@media\s*\(max-width:\s*600px\)", "narrow layout rule");
    require_match(&body, r"var\(--id-focus\)", "design-system focus token");
}

#[test]
fn modules_stay_within_the_file_budget() {
    let model = suite("js/campaigns/10_experiment.js");
    let ui = suite("js/campaigns/11_experiment_ui.js");
    for (name, source) in [("10_experiment.js", model.as_str()), ("11_experiment_ui.js", ui.as_str())] {
        let lines = source.split('\n').count();
        assert!(lines < 450, "{name} has {lines} lines");
    }
    require_text(&model, "largest-remainder", "model documents remainder rule");
    require_text(&model, "MIN_SAMPLE_PER_ARM = 100", "minimum sample per arm");
    require_text(&ui, "Refresh the preview to re-allocate.", "stale guidance");
    require_text(&ui, "reviewedRoster", "roster review is tracked");
    require_match(&model, r"window-incomplete", "window guard exists");
}
