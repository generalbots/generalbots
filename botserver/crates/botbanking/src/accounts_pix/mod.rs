//! Accounts, PIX transfers, statements, settings and dashboard stats for the
//! banking reconciliation suite app.

pub(crate) use axum::extract::{Json, Path};
pub(crate) use axum::http::{HeaderMap, StatusCode};
pub(crate) use chrono::Utc;
pub(crate) use rust_decimal::Decimal;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use uuid::Uuid;
pub(crate) use diesel::prelude::*;
pub(crate) use crate::db;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankAccount {
    pub id: Uuid,
    pub bank: String,
    pub agency: String,
    pub account_number: String,
    pub account_type: String,
    pub balance: String,
    pub currency: String,
    pub last_sync: Option<chrono::DateTime<Utc>>,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct NewAccount {
    pub bank: String,
    #[serde(default)]
    pub agency: String,
    #[serde(default)]
    pub account_number: String,
    #[serde(default = "default_account_type")]
    pub account_type: String,
    #[serde(default)]
    pub balance: String,
    #[serde(default = "default_currency")]
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixTransfer {
    pub id: Uuid,
    pub direction: String,
    pub key_type: String,
    pub key_value: String,
    pub counterparty: String,
    pub amount: String,
    pub description: String,
    pub status: String,
    pub end_to_end_id: Option<String>,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct NewPixTransfer {
    pub key_type: String,
    pub key_value: String,
    #[serde(default)]
    pub counterparty: String,
    pub amount: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub scheduled_at: Option<chrono::DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct NewPixReceive {
    pub key_type: String,
    pub key_value: String,
    #[serde(default)]
    pub counterparty: String,
    pub amount: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Statement {
    pub id: Uuid,
    pub period: String,
    pub account_label: String,
    pub opening: String,
    pub closing: String,
    pub generated_at: chrono::DateTime<Utc>,
    pub format: String,
    #[serde(default)]
    pub kind: StatementKind,
    pub account_id: Option<Uuid>,
    pub currency: Option<String>,
    pub period_start: Option<chrono::DateTime<Utc>>,
    pub period_end: Option<chrono::DateTime<Utc>>,
    pub source_reference: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatementKind {
    Reconciled,
    #[default]
    LegacySnapshot,
}

#[derive(Debug, Deserialize)]
pub struct NewStatement {
    pub account_id: Uuid,
    pub period: String,
    #[serde(default = "default_statement_format")]
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankingSettings {
    pub tolerance_cents: i32,
    pub date_window_days: i32,
    pub auto_approve_under: String,
    pub notify_on_unmatched: bool,
    pub webhook: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveSettings {
    #[serde(default)]
    pub tolerance_cents: Option<i32>,
    #[serde(default)]
    pub date_window_days: Option<i32>,
    #[serde(default)]
    pub auto_approve_under: Option<String>,
    #[serde(default)]
    pub notify_on_unmatched: Option<bool>,
    #[serde(default)]
    pub webhook: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BankingStats {
    pub total_in: f64,
    pub total_out: f64,
    pub net: f64,
    pub pending: i64,
    pub match_rate: f64,
}

#[derive(Debug, Deserialize)]
pub struct GenerateReport {
    pub kind: String,
}

mod resolve_branch;
mod default_account_type;
mod gen_end_to_end;
mod pix_receive;
mod default_statement_format;
mod statement_history;
mod default_settings;
mod stats;
mod generate_report;

use resolve_branch::*;
pub use default_account_type::*;
pub use gen_end_to_end::*;
pub use pix_receive::*;
pub use default_statement_format::*;
pub use statement_history::import_statement_history;
pub use default_settings::*;
pub use stats::*;
pub use generate_report::*;

#[cfg(test)]
#[path = "pix_id_tests.rs"]
mod pix_id_tests;
