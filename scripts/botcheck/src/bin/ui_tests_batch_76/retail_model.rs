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

#[path = "retail_model_part2.rs"]
mod retail_model_part2;
pub use retail_model_part2::*;
