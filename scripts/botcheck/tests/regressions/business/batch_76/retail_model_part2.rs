use super::*;
use serde_json::{json, Value};

fn project_stockout(
    now_day: i64,
    available: Option<f64>,
    demand: Option<f64>,
    counted: &[CountedArrival],
) -> Option<String> {
    let available = available?;
    let demand = demand?;
    if demand <= 0.0 {
        return None;
    }
    let mut balance = available;
    for offset in 0..=730i64 {
        let day = now_day + offset;
        for entry in counted {
            if entry.day == day {
                balance += entry.quantity;
            }
        }
        if balance < demand {
            return Some(iso_day(day));
        }
        balance -= demand;
    }
    None
}

pub fn calculate(input: &CalculateInput) -> Plan {
    let row = &input.row;
    let now_day = match parse_day(&input.now) {
        Some(value) => value,
        None => 0,
    };
    let lead = input.assumptions.lead_days;
    let review = input.assumptions.review_days;
    let safety = input.assumptions.safety;
    let case_size = input.assumptions.case_size;
    let min_history = input.assumptions.min_history_days;
    let available = match row.available {
        Some(value) => Some(value),
        None => match row.on_hand {
            Some(on_hand) => {
                let reserved = match row.reserved {
                    Some(value) => value,
                    None => 0.0,
                };
                Some(on_hand - reserved)
            }
            None => None,
        },
    };
    let horizon_end_day = now_day + lead.round() as i64 + review.round() as i64;
    let (counted, excluded) =
        split_arrivals(&input.arrivals, now_day, horizon_end_day, &row.sku);
    let basis = demand_basis(input, min_history, &row.sku);
    let due_inbound: f64 = counted.iter().map(|entry| entry.quantity).sum();
    let usable = available.map(|value| value + due_inbound);
    let demand = basis.demand_per_day;
    let target = demand.map(|value| value * (lead + review) + safety);
    let shortfall = match (target, usable) {
        (Some(target_value), Some(usable_value)) => Some((target_value - usable_value).max(0.0)),
        _ => None,
    };
    let suggested = shortfall.map(|deficit| {
        if deficit > 0.0 && case_size > 0.0 {
            (deficit / case_size).ceil() * case_size
        } else {
            0.0
        }
    });
    let stockout_date = project_stockout(now_day, available, demand, &counted);
    let stockout_day = stockout_date.as_deref().and_then(parse_day);
    let interim_shortage = match stockout_day {
        Some(day) => day < horizon_end_day,
        None => false,
    };
    Plan {
        read_only: true,
        sku: row.sku.clone(),
        product: row.product.clone(),
        variant: row.variant.clone(),
        unit: row.unit.clone(),
        branch: if row.branch_id.is_empty() {
            row.branch_name.clone()
        } else {
            row.branch_id.clone()
        },
        branch_name: if row.branch_name.is_empty() {
            row.branch_id.clone()
        } else {
            row.branch_name.clone()
        },
        available,
        target,
        due_inbound,
        usable_supply: usable,
        shortfall,
        suggested,
        horizon_end: iso_day(horizon_end_day),
        stockout_date,
        interim_shortage,
        demand: basis,
        demand_per_day: demand,
        counted_arrivals: counted,
        excluded_arrivals: excluded,
        min_history_days: min_history,
    }
}

pub fn plan_key(plan: &Plan) -> String {
    format!(
        "{}|{}|{}|{}",
        plan.branch, plan.sku, plan.variant, plan.unit
    )
}

fn approved_branch(entry_branch: &Option<String>, accepted: &[String]) -> bool {
    match entry_branch {
        Some(value) => accepted.iter().any(|item| item == value),
        None => false,
    }
}

pub fn plan_all(input: &PlanAllInput) -> Vec<Plan> {
    let filter_branch = match &input.branch {
        Some(value) if value != "all" && !value.is_empty() => Some(value.clone()),
        _ => None,
    };
    let mut plans = Vec::new();
    for row in &input.stock {
        if let Some(filter) = &filter_branch {
            let matches = [&row.branch_id, &row.branch_name]
                .iter()
                .any(|value| !value.is_empty() && *value == filter);
            if !matches {
                continue;
            }
        }
        if row.sku.is_empty() {
            continue;
        }
        let accepted = vec![
            row.branch_id.clone(),
            row.branch_name.clone(),
        ];
        let arrivals = match &row.arrivals {
            Some(list) => list.clone(),
            None => input
                .arrivals
                .iter()
                .filter(|entry| {
                    entry_belongs(&entry.sku, &row.sku)
                        && approved_branch(&entry.branch_id, &accepted)
                })
                .cloned()
                .collect(),
        };
        let sales = match &row.sales {
            Some(list) => list.clone(),
            None => input
                .sales
                .iter()
                .filter(|entry| {
                    entry_belongs(&entry.sku, &row.sku)
                        && approved_branch(&entry.branch_id, &accepted)
                })
                .cloned()
                .collect(),
        };
        let plan_input = CalculateInput {
            row: row.clone(),
            now: input.now.clone(),
            assumptions: Assumptions {
                lead_days: input.assumptions.lead_days,
                review_days: input.assumptions.review_days,
                safety: input.assumptions.safety,
                case_size: input.assumptions.case_size,
                min_history_days: input.assumptions.min_history_days,
                window_days: input.assumptions.window_days,
                spike_factor: input.assumptions.spike_factor,
            },
            sales,
            arrivals,
            demand_per_day: None,
            manual_demand: false,
        };
        plans.push(calculate(&plan_input));
    }
    plans.sort_by(|left, right| {
        if left.branch_name != right.branch_name {
            left.branch_name.cmp(&right.branch_name)
        } else {
            left.sku.cmp(&right.sku)
        }
    });
    plans
}

pub struct Panel {
    pub stock: Vec<StockRow>,
    pub current_branch: String,
    pub plans: Vec<Plan>,
}

impl Panel {
    pub fn new(stock: Vec<StockRow>) -> Self {
        let mut panel = Self {
            stock,
            current_branch: "all".to_string(),
            plans: Vec::new(),
        };
        panel.render();
        panel
    }

    pub fn render(&mut self) -> &[Plan] {
        self.plans = plan_all(&PlanAllInput {
            stock: self.stock.clone(),
            arrivals: Vec::new(),
            sales: Vec::new(),
            now: "2026-01-01".to_string(),
            assumptions: Assumptions::panel_defaults(),
            branch: Some(self.current_branch.clone()),
        });
        &self.plans
    }

    pub fn body_text(&self) -> String {
        let mut out = String::new();
        for plan in &self.plans {
            out.push_str(&format!("{} ({}) ", plan.product, plan.sku));
            if let Some(target) = plan.target {
                out.push_str(&format!("{} ", target.round()));
            }
            if let Some(usable) = plan.usable_supply {
                out.push_str(&format!("{} ", usable.round()));
            }
            if let Some(stockout) = &plan.stockout_date {
                out.push_str(stockout);
                out.push(' ');
            }
            if plan.demand.state == "measured" {
                out.push_str(&format!(
                    "Measured from {} selling days ",
                    plan.demand.measured_days
                ));
            }
            out.push_str(&plan.branch_name);
            out.push(' ');
        }
        out
    }

    pub fn details_text(&self) -> String {
        let mut out = String::new();
        for plan in &self.plans {
            if !plan.counted_arrivals.is_empty() {
                out.push_str("Counted arrivals ");
            }
            for entry in &plan.excluded_arrivals {
                out.push_str(&format!("Excluded arrivals {} ", entry.reason));
            }
        }
        out
    }

    pub fn note_text(&self) -> String {
        format!(
            "Planning only. No purchase, supplier contact or stock change. Source snapshot 2026-01-01 · {} stock rows",
            self.stock.len()
        )
    }

    pub fn snapshot_json(&self) -> Value {
        let rows: Vec<Value> = self
            .stock
            .iter()
            .map(|row| {
                json!({
                    "sku": row.sku,
                    "product": row.product,
                    "branch_id": row.branch_id,
                    "branch_name": row.branch_name,
                    "variant": row.variant,
                    "unit": row.unit,
                    "on_hand": row.on_hand,
                    "reserved": row.reserved,
                    "available": row.available
                })
            })
            .collect();
        Value::Array(rows)
    }
}
