use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct ProjectLaborBudget {
    pub currency: String,
    pub amount_minor: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLaborRatesRequest {
    pub standard_rate: Option<f64>,
    pub overtime_rate: Option<f64>,
    pub rate_currency: Option<String>,
}

/// A full replacement from the authorized labor source. Remaining effort is
/// outstanding effort, with approved entries already removed from it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AssignmentLabor {
    pub remaining_standard_minutes: Option<u32>,
    pub remaining_overtime_minutes: Option<u32>,
    pub approved_actuals: Vec<ApprovedLaborActual>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ApprovedLaborActual {
    pub id: Uuid,
    pub date: NaiveDate,
    pub minutes: u32,
    pub rate_kind: LaborRateKind,
    pub rate_minor: Option<u64>,
    pub amount_minor: u64,
    pub currency: String,
    pub source: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaborRateKind {
    Standard,
    Overtime,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaborSource {
    ApprovedActual,
    OutstandingEffort,
    PlannedEffort,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaborInputIssue {
    MissingActuals,
    MissingAssignment,
    MissingEffort,
    MissingRate,
    IncompatibleCurrency,
    DuplicateActual,
    InvalidAmount,
}

#[derive(Debug, Serialize)]
pub struct LaborForecastLine {
    pub task_id: Uuid,
    pub task_name: String,
    pub assignment_id: Option<Uuid>,
    pub resource_name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub minutes: Option<u32>,
    pub rate_kind: Option<LaborRateKind>,
    pub rate_amount: Option<String>,
    pub amount_minor: Option<String>,
    pub currency: Option<String>,
    pub source: LaborSource,
    pub source_reference: Option<String>,
    pub issue: Option<LaborInputIssue>,
}

#[derive(Debug, Serialize)]
pub struct LaborForecast {
    pub currency: Option<String>,
    pub fraction_digits: u32,
    pub budget_minor: Option<String>,
    pub actual_minor: String,
    pub remaining_minor: String,
    pub known_minor: String,
    pub forecast_minor: Option<String>,
    pub variance_minor: Option<String>,
    pub partial: bool,
    pub lines: Vec<LaborForecastLine>,
}

pub(crate) fn normalize_labor_currency(value: &str) -> Option<String> {
    let value = value.trim();
    (value.len() == 3 && value.bytes().all(|b| b.is_ascii_alphabetic()))
        .then(|| value.to_ascii_uppercase())
}

pub(crate) fn currency_fraction_digits(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF"
        | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        "CLF" | "UYW" => 4,
        _ => 2,
    }
}

pub(crate) fn validate_assignment_labor(labor: &AssignmentLabor) -> bool {
    let mut ids = std::collections::HashSet::new();
    labor.approved_actuals.len() <= 10_000
        && labor.approved_actuals.iter().all(|entry| {
            !entry.id.is_nil()
                && ids.insert(entry.id)
                && !entry.source.trim().is_empty()
                && entry.source.len() <= 256
                && normalize_labor_currency(&entry.currency).is_some()
        })
}
