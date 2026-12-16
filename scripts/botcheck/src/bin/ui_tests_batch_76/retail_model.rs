use serde_json::{json, Value};

pub const DASH: &str = "—";

#[derive(Clone, Debug, PartialEq)]
pub struct Assumptions {
    pub lead_days: f64,
    pub review_days: f64,
    pub safety: f64,
    pub case_size: f64,
    pub min_history_days: f64,
    pub window_days: Option<f64>,
    pub spike_factor: f64,
}

impl Assumptions {
    pub fn order_fixture() -> Self {
        Self {
            lead_days: 5.0,
            review_days: 2.0,
            safety: 4.0,
            case_size: 6.0,
            min_history_days: 7.0,
            window_days: None,
            spike_factor: 1.75,
        }
    }

    pub fn panel_defaults() -> Self {
        Self {
            lead_days: 5.0,
            review_days: 2.0,
            safety: 4.0,
            case_size: 1.0,
            min_history_days: 7.0,
            window_days: None,
            spike_factor: 1.75,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SalesEntry {
    pub sku: Option<String>,
    pub branch_id: Option<String>,
    pub date: String,
    pub units: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Arrival {
    pub sku: Option<String>,
    pub branch_id: Option<String>,
    pub date: Option<String>,
    pub quantity: Option<f64>,
    pub status: Option<String>,
    pub confirmed: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StockRow {
    pub sku: String,
    pub product: String,
    pub branch_id: String,
    pub branch_name: String,
    pub variant: String,
    pub unit: String,
    pub on_hand: Option<f64>,
    pub reserved: Option<f64>,
    pub available: Option<f64>,
    pub sales: Option<Vec<SalesEntry>>,
    pub arrivals: Option<Vec<Arrival>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spike {
    pub units: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DemandBasis {
    pub measured_days: usize,
    pub missing_days: usize,
    pub stockout_days: usize,
    pub sample_average: Option<f64>,
    pub demand_per_day: Option<f64>,
    pub spikes: Vec<Spike>,
    pub source: String,
    pub confidence: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CountedArrival {
    pub date: String,
    pub day: i64,
    pub quantity: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExcludedArrival {
    pub date: Option<String>,
    pub quantity: Option<f64>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub read_only: bool,
    pub sku: String,
    pub product: String,
    pub variant: String,
    pub unit: String,
    pub branch: String,
    pub branch_name: String,
    pub available: Option<f64>,
    pub target: Option<f64>,
    pub due_inbound: f64,
    pub usable_supply: Option<f64>,
    pub shortfall: Option<f64>,
    pub suggested: Option<f64>,
    pub horizon_end: String,
    pub stockout_date: Option<String>,
    pub interim_shortage: bool,
    pub demand: DemandBasis,
    pub demand_per_day: Option<f64>,
    pub counted_arrivals: Vec<CountedArrival>,
    pub excluded_arrivals: Vec<ExcludedArrival>,
    pub min_history_days: f64,
}

pub struct CalculateInput {
    pub row: StockRow,
    pub now: String,
    pub assumptions: Assumptions,
    pub sales: Vec<SalesEntry>,
    pub arrivals: Vec<Arrival>,
    pub demand_per_day: Option<f64>,
    pub manual_demand: bool,
}

pub struct PlanAllInput {
    pub stock: Vec<StockRow>,
    pub arrivals: Vec<Arrival>,
    pub sales: Vec<SalesEntry>,
    pub now: String,
    pub assumptions: Assumptions,
    pub branch: Option<String>,
}

fn parse_day(value: &str) -> Option<i64> {
    if value.len() < 10 {
        return None;
    }
    let year = match value[0..4].parse::<i32>() {
        Ok(value) => value,
        Err(_) => return None,
    };
    let month = match value[5..7].parse::<u32>() {
        Ok(value) => value,
        Err(_) => return None,
    };
    let day = match value[8..10].parse::<u32>() {
        Ok(value) => value,
        Err(_) => return None,
    };
    Some(days_from_civil(year, month, day))
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let m = month as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

pub fn iso_day(day: i64) -> String {
    let (year, month, date) = civil_from_days(day);
    format!("{year:04}-{month:02}-{date:02}")
}

pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|left, right| {
        if left < right {
            std::cmp::Ordering::Less
        } else if left > right {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[middle])
    } else {
        Some((sorted[middle - 1] + sorted[middle]) / 2.0)
    }
}

fn entry_belongs(entry_sku: &Option<String>, sku: &str) -> bool {
    match entry_sku {
        Some(value) if !sku.is_empty() => value == sku,
        _ => true,
    }
}

fn demand_basis(
    input: &CalculateInput,
    min_history_days: f64,
    sku: &str,
) -> DemandBasis {
    let mut measured: Vec<(Option<i64>, f64)> = Vec::new();
    let mut missing_days = 0usize;
    for entry in &input.sales {
        if !entry_belongs(&entry.sku, sku) {
            continue;
        }
        match entry.units {
            None => {
                missing_days += 1;
                continue;
            }
            Some(units) => {
                measured.push((parse_day(&entry.date), units));
            }
        }
    }
    if let Some(window) = input.assumptions.window_days {
        if window > measured.len() as f64 {
            let missing = (window - measured.len() as f64).max(0.0) as usize;
            if missing > missing_days {
                missing_days = missing;
            }
        }
    }
    let values: Vec<f64> = measured.iter().map(|(_, units)| *units).collect();
    let nonzero: Vec<f64> = values.iter().copied().filter(|value| *value > 0.0).collect();
    let center = median(&nonzero);
    let mut spikes = Vec::new();
    if measured.len() >= 3 {
        if let Some(center_value) = center {
            if center_value > 0.0 {
                for (_, units) in &measured {
                    if *units > center_value * input.assumptions.spike_factor {
                        spikes.push(Spike { units: *units });
                    }
                }
            }
        }
    }
    let usable: Vec<f64> = if measured.len() >= 3 {
        measured
            .iter()
            .filter(|(_, units)| {
                !spikes
                    .iter()
                    .any(|spike| (spike.units - *units).abs() < 1e-12)
            })
            .map(|(_, units)| *units)
            .collect()
    } else {
        values.clone()
    };
    let sample_average = if values.is_empty() {
        None
    } else {
        Some(values.iter().sum::<f64>() / values.len() as f64)
    };
    let adjusted_average = if usable.is_empty() {
        sample_average
    } else {
        Some(usable.iter().sum::<f64>() / usable.len() as f64)
    };
    let manual = input.demand_per_day;
    let mut basis = DemandBasis {
        measured_days: measured.len(),
        missing_days,
        stockout_days: 0,
        sample_average,
        demand_per_day: adjusted_average,
        spikes,
        source: "sample".to_string(),
        confidence: "none".to_string(),
        state: "unmeasured".to_string(),
    };
    if let Some(manual_value) = manual {
        if manual_value >= 0.0 && input.manual_demand {
            basis.source = "manual".to_string();
            basis.demand_per_day = Some(manual_value);
            basis.state = "manual".to_string();
            basis.confidence = "manual".to_string();
            return basis;
        }
        if manual_value >= 0.0 {
            basis.source = "provided".to_string();
            basis.demand_per_day = Some(manual_value);
            basis.state = "measured".to_string();
            basis.confidence = "medium".to_string();
        }
    }
    if measured.is_empty() {
        return basis;
    }
    let all_zero = values.iter().all(|value| *value == 0.0);
    if all_zero && missing_days == 0 {
        basis.state = "zero".to_string();
        basis.confidence = "confirmed".to_string();
        basis.demand_per_day = Some(0.0);
    } else if (measured.len() as f64) < min_history_days {
        basis.state = "insufficient".to_string();
        basis.confidence = if basis.source == "provided" { "medium" } else { "low" }.to_string();
    } else {
        basis.state = "measured".to_string();
        basis.confidence = if !basis.spikes.is_empty() || missing_days > 0 {
            "medium"
        } else {
            "high"
        }
        .to_string();
    }
    basis
}

fn arrival_state(entry: &Arrival) -> String {
    let status = match &entry.status {
        Some(value) => value.to_lowercase(),
        None => String::new(),
    };
    if status == "cancelled" || status == "canceled" {
        return "cancelled".to_string();
    }
    if entry.confirmed == Some(false)
        || status == "pending"
        || status == "planned"
        || status == "tentative"
    {
        return "unconfirmed".to_string();
    }
    if entry.confirmed == Some(true)
        || status == "confirmed"
        || status == "approved"
        || status == "scheduled"
    {
        return "confirmed".to_string();
    }
    "unconfirmed".to_string()
}

fn split_arrivals(
    arrivals: &[Arrival],
    now_day: i64,
    horizon_end: i64,
    sku: &str,
) -> (Vec<CountedArrival>, Vec<ExcludedArrival>) {
    let mut counted = Vec::new();
    let mut excluded = Vec::new();
    for entry in arrivals {
        if !entry_belongs(&entry.sku, sku) {
            continue;
        }
        let day = entry.date.as_deref().and_then(parse_day);
        let quantity = entry.quantity;
        let state = arrival_state(entry);
        let quantity_value = match quantity {
            Some(value) if value > 0.0 => value,
            _ => {
                excluded.push(ExcludedArrival {
                    date: day.map(iso_day),
                    quantity,
                    reason: "invalid".to_string(),
                });
                continue;
            }
        };
        if state == "cancelled" || state == "unconfirmed" {
            excluded.push(ExcludedArrival {
                date: day.map(iso_day),
                quantity: Some(quantity_value),
                reason: state,
            });
            continue;
        }
        let day_value = match day {
            Some(value) => value,
            None => {
                excluded.push(ExcludedArrival {
                    date: None,
                    quantity: Some(quantity_value),
                    reason: "undated".to_string(),
                });
                continue;
            }
        };
        if day_value < now_day {
            excluded.push(ExcludedArrival {
                date: Some(iso_day(day_value)),
                quantity: Some(quantity_value),
                reason: "past".to_string(),
            });
            continue;
        }
        if day_value > horizon_end {
            excluded.push(ExcludedArrival {
                date: Some(iso_day(day_value)),
                quantity: Some(quantity_value),
                reason: "late".to_string(),
            });
            continue;
        }
        counted.push(CountedArrival {
            date: iso_day(day_value),
            day: day_value,
            quantity: quantity_value,
        });
    }
    counted.sort_by_key(|entry| entry.day);
    (counted, excluded)
}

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
