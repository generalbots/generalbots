use super::retail_model::{
    calculate, plan_all, plan_key, Arrival, Assumptions, CalculateInput, Panel, Plan, PlanAllInput,
    SalesEntry, StockRow,
};
use super::support::{read, require_text, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeSet;

fn days(count: usize) -> Vec<String> {
    (0..count)
        .map(|index| format!("2025-12-{:02}", 20 + index))
        .collect()
}

fn sales(dates: &[String], units: f64) -> Vec<SalesEntry> {
    dates
        .iter()
        .map(|date| SalesEntry {
            date: date.clone(),
            units: Some(units),
            ..Default::default()
        })
        .collect()
}

fn sales_values(dates: &[String], values: &[f64]) -> Vec<SalesEntry> {
    dates
        .iter()
        .enumerate()
        .map(|(index, date)| SalesEntry {
            date: date.clone(),
            units: Some(values[index]),
            ..Default::default()
        })
        .collect()
}

fn branch_sales(branch: &str, units: f64) -> Vec<SalesEntry> {
    days(7)
        .into_iter()
        .map(|date| SalesEntry {
            sku: Some("W".to_string()),
            branch_id: Some(branch.to_string()),
            date,
            units: Some(units),
        })
        .collect()
}

fn fixture() -> CalculateInput {
    CalculateInput {
        row: StockRow {
            sku: "SKU-1".to_string(),
            product: "Widget".to_string(),
            branch_id: "b1".to_string(),
            branch_name: "Downtown".to_string(),
            on_hand: Some(18.0),
            reserved: Some(5.0),
            available: Some(13.0),
            ..Default::default()
        },
        now: "2026-01-01".to_string(),
        assumptions: Assumptions::order_fixture(),
        sales: sales(&days(7), 4.0),
        arrivals: vec![
            Arrival {
                date: Some("2026-01-03".to_string()),
                quantity: Some(3.0),
                status: Some("confirmed".to_string()),
                ..Default::default()
            },
            Arrival {
                date: Some("2026-01-20".to_string()),
                quantity: Some(10.0),
                status: Some("confirmed".to_string()),
                ..Default::default()
            },
            Arrival {
                date: Some("2026-01-03".to_string()),
                quantity: Some(5.0),
                status: Some("pending".to_string()),
                ..Default::default()
            },
        ],
        demand_per_day: None,
        manual_demand: false,
    }
}

fn find_plan<'a>(plans: &'a [Plan], branch: &str, variant: &str) -> Option<&'a Plan> {
    plans
        .iter()
        .find(|plan| plan.branch == branch && plan.variant == variant)
}

#[test]
fn fixture_arithmetic_target_usable_shortfall_proposal() {
    let plan = calculate(&fixture());
    assert!(plan.read_only, "planner is read-only");
    assert_eq!(plan.available, Some(13.0));
    assert_eq!(plan.demand_per_day, Some(4.0));
    assert_eq!(plan.demand.measured_days, 7);
    assert_eq!(plan.target, Some(32.0));
    assert_eq!(plan.due_inbound, 3.0);
    assert_eq!(plan.usable_supply, Some(16.0));
    assert_eq!(plan.shortfall, Some(16.0));
    assert_eq!(plan.suggested, Some(18.0));
    assert_eq!(plan.horizon_end, "2026-01-08");
    assert_eq!(plan.counted_arrivals.len(), 1);
    assert_eq!(plan.counted_arrivals[0].date, "2026-01-03");
    let mut reasons: Vec<String> = plan
        .excluded_arrivals
        .iter()
        .map(|entry| entry.reason.clone())
        .collect();
    reasons.sort();
    assert_eq!(reasons.join(","), "late,unconfirmed");
    assert_eq!(plan.stockout_date.as_deref(), Some("2026-01-05"));
    assert!(plan.interim_shortage);
}

#[test]
fn late_arrivals_and_identical_skus_stay_scoped_to_branch_and_variant() {
    let stock = vec![
        StockRow {
            sku: "W".to_string(),
            product: "Widget".to_string(),
            branch_id: "b1".to_string(),
            branch_name: "Downtown".to_string(),
            available: Some(13.0),
            ..Default::default()
        },
        StockRow {
            sku: "W".to_string(),
            product: "Widget".to_string(),
            branch_id: "b2".to_string(),
            branch_name: "Airport".to_string(),
            available: Some(30.0),
            ..Default::default()
        },
        StockRow {
            sku: "W".to_string(),
            product: "Widget".to_string(),
            branch_id: "b1".to_string(),
            branch_name: "Downtown".to_string(),
            variant: "Large".to_string(),
            unit: "box".to_string(),
            available: Some(13.0),
            ..Default::default()
        },
    ];
    let arrivals = vec![
        Arrival {
            sku: Some("W".to_string()),
            branch_id: Some("b1".to_string()),
            date: Some("2026-01-03".to_string()),
            quantity: Some(3.0),
            status: Some("confirmed".to_string()),
            ..Default::default()
        },
        Arrival {
            sku: Some("W".to_string()),
            branch_id: Some("b2".to_string()),
            date: Some("2026-01-03".to_string()),
            quantity: Some(9.0),
            status: Some("confirmed".to_string()),
            ..Default::default()
        },
        Arrival {
            sku: Some("W".to_string()),
            branch_id: Some("b1".to_string()),
            date: Some("2026-01-20".to_string()),
            quantity: Some(100.0),
            status: Some("confirmed".to_string()),
            ..Default::default()
        },
    ];
    let mut branch_sales_all = branch_sales("b1", 4.0);
    branch_sales_all.extend(branch_sales("b2", 6.0));
    let plans = plan_all(&PlanAllInput {
        stock: stock.clone(),
        arrivals,
        sales: branch_sales_all,
        now: "2026-01-01".to_string(),
        assumptions: Assumptions::order_fixture(),
        branch: None,
    });
    assert_eq!(plans.len(), 3);
    let downtown = match find_plan(&plans, "b1", "") {
        Some(plan) => plan,
        None => {
            assert!(false, "downtown plan missing");
            return;
        }
    };
    let airport = match find_plan(&plans, "b2", "") {
        Some(plan) => plan,
        None => {
            assert!(false, "airport plan missing");
            return;
        }
    };
    assert_eq!(downtown.due_inbound, 3.0);
    assert_eq!(airport.due_inbound, 9.0);
    let late_count = downtown
        .excluded_arrivals
        .iter()
        .filter(|entry| entry.reason == "late")
        .count();
    assert_eq!(late_count, 1);
    assert_eq!(airport.excluded_arrivals.len(), 0);
    assert_ne!(plan_key(downtown), plan_key(airport));
    let large = match find_plan(&plans, "b1", "Large") {
        Some(plan) => plan,
        None => {
            assert!(false, "large variant missing");
            return;
        }
    };
    assert_ne!(plan_key(downtown), plan_key(large));
    let filtered = plan_all(&PlanAllInput {
        stock,
        arrivals: Vec::new(),
        sales: branch_sales("b2", 6.0),
        now: "2026-01-01".to_string(),
        assumptions: Assumptions::order_fixture(),
        branch: Some("b2".to_string()),
    });
    assert_eq!(filtered.len(), 1);
}

#[test]
fn demand_states_confirmed_zero_unmeasured_insufficient_spike_manual() {
    let mut zero_input = fixture();
    zero_input.sales = sales(&days(7), 0.0);
    let zero = calculate(&zero_input);
    assert_eq!(zero.demand.state, "zero");
    assert_eq!(zero.demand.confidence, "confirmed");
    assert_eq!(zero.target, Some(4.0));
    assert_eq!(zero.suggested, Some(0.0));

    let mut unmeasured_input = fixture();
    unmeasured_input.sales = Vec::new();
    let unmeasured = calculate(&unmeasured_input);
    assert_eq!(unmeasured.demand.state, "unmeasured");
    assert_eq!(unmeasured.demand_per_day, None);
    assert_eq!(unmeasured.target, None);
    assert_eq!(unmeasured.shortfall, None);
    assert_eq!(unmeasured.suggested, None);

    let mut short_input = fixture();
    short_input.sales = sales(&days(2), 5.0);
    let short = calculate(&short_input);
    assert_eq!(short.demand.state, "insufficient");
    assert_eq!(short.demand.confidence, "low");
    assert_eq!(short.demand_per_day, Some(5.0));
    assert_eq!(short.target, Some(39.0));

    let mut spiky_input = fixture();
    spiky_input.assumptions.min_history_days = 3.0;
    spiky_input.assumptions.window_days = Some(4.0);
    spiky_input.sales = sales_values(&days(4), &[3.0, 4.0, 3.0, 20.0]);
    let spiky = calculate(&spiky_input);
    assert_eq!(spiky.demand.spikes.len(), 1);
    assert_eq!(spiky.demand.spikes[0].units, 20.0);
    let demand = match spiky.demand_per_day {
        Some(value) => value,
        None => 0.0,
    };
    assert!((demand - 10.0 / 3.0).abs() < 1e-9);
    assert_eq!(spiky.demand.sample_average, Some(7.5));
    assert_eq!(spiky.demand.confidence, "medium");

    let mut manual_input = fixture();
    manual_input.sales = Vec::new();
    manual_input.manual_demand = true;
    manual_input.demand_per_day = Some(4.0);
    let manual = calculate(&manual_input);
    assert_eq!(manual.demand.state, "manual");
    assert_eq!(manual.demand.confidence, "manual");
    assert_eq!(manual.target, Some(32.0));
    assert_eq!(manual.suggested, Some(18.0));
}

#[test]
fn interim_shortage_and_late_deliveries_are_reported() {
    let mut tight_input = fixture();
    tight_input.arrivals = Vec::new();
    let tight = calculate(&tight_input);
    assert_eq!(tight.stockout_date.as_deref(), Some("2026-01-04"));
    assert!(tight.interim_shortage);

    let mut covered_input = fixture();
    covered_input.row = StockRow {
        sku: "SKU-1".to_string(),
        branch_id: "b1".to_string(),
        available: Some(100.0),
        ..Default::default()
    };
    let covered = calculate(&covered_input);
    assert!(covered.stockout_date.is_some());
    assert!(!covered.interim_shortage);

    let mut late_input = fixture();
    late_input.arrivals = vec![Arrival {
        date: Some("2026-02-01".to_string()),
        quantity: Some(50.0),
        status: Some("confirmed".to_string()),
        ..Default::default()
    }];
    let late_only = calculate(&late_input);
    assert_eq!(late_only.due_inbound, 0.0);
    assert_eq!(late_only.excluded_arrivals[0].reason, "late");
    assert_eq!(late_only.suggested, Some(24.0));
}

#[test]
fn panel_renders_reviewable_plan_without_mutating_stock() {
    let stock = vec![
        StockRow {
            sku: "W".to_string(),
            product: "Widget".to_string(),
            branch_id: "b1".to_string(),
            branch_name: "Downtown".to_string(),
            on_hand: Some(18.0),
            reserved: Some(5.0),
            available: Some(13.0),
            sales: Some(sales(&days(7), 4.0)),
            arrivals: Some(vec![Arrival {
                date: Some("2026-01-03".to_string()),
                quantity: Some(3.0),
                status: Some("confirmed".to_string()),
                ..Default::default()
            }]),
            ..Default::default()
        },
        StockRow {
            sku: "W".to_string(),
            product: "Widget".to_string(),
            branch_id: "b2".to_string(),
            branch_name: "Airport".to_string(),
            on_hand: Some(30.0),
            reserved: Some(0.0),
            available: Some(30.0),
            sales: Some(sales(&days(7), 6.0)),
            ..Default::default()
        },
    ];
    let mut panel = Panel::new(stock);
    let before = panel.snapshot_json();
    assert_eq!(panel.plans.len(), 2);
    let body = panel.body_text();
    assert!(body.contains("Widget (W)"));
    assert!(body.contains("2026-01-05"));
    assert!(body.contains("Measured from 7 selling days"));
    assert!(body.contains("32") && body.contains("16"));
    assert!(panel.details_text().contains("Counted arrivals"));
    assert!(panel.note_text().contains("Planning only"));
    assert_eq!(panel.snapshot_json(), before);
    panel.current_branch = "b2".to_string();
    panel.render();
    assert_eq!(panel.plans.len(), 1);
    let narrowed = panel.body_text();
    assert!(narrowed.contains("Airport"));
    assert!(!narrowed.contains("Downtown"));
    let source = suite("retail/retail-replenishment.js");
    require_text(&source, "retail-replenish-tbody", "panel exposes the table");
    require_text(&source, "retail-replenish-note", "panel exposes the read-only note");
    require_text(&suite("retail/retail-replenishment-model.js"), "readOnly: true", "model exposes read-only plan");
}

#[test]
fn retail_html_loads_model_before_panel() {
    let html = suite("retail/retail.html");
    let model_at = html.find("/suite/retail/retail-replenishment-model.js");
    let panel_at = html.find("/suite/retail/retail-replenishment.js");
    assert!(model_at.is_some(), "model is included in the Retail app");
    assert!(panel_at.is_some(), "panel is included in the Retail app");
    assert!(model_at < panel_at, "model must load before panel");
}

fn replenishment_keys(path: &str) -> BTreeSet<String> {
    let text = read(path);
    let pattern = match Regex::new(r"(?m)^(retail-replenish-[a-z0-9-]+)\s*=") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "key regex: {error}");
            return BTreeSet::new();
        }
    };
    let mut keys = BTreeSet::new();
    for captures in pattern.captures_iter(&text) {
        if let Some(name) = captures.get(1) {
            keys.insert(name.as_str().to_string());
        }
    }
    keys
}

#[test]
fn all_ten_locale_catalogs_carry_the_same_replenishment_keys() {
    let expected = replenishment_keys("botlib/locales/en/apps.ftl");
    assert!(expected.len() >= 40, "English catalog carries keys, got {}", expected.len());
    for locale in LOCALES {
        let path = format!("botlib/locales/{locale}/apps.ftl");
        let keys = replenishment_keys(&path);
        assert_eq!(keys, expected, "{locale} must define exactly the English replenishment keys");
    }
}
