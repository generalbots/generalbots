//! Order intent and checkout transition types for the quote service.

use crate::settlement::SettlementEnvironment;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Draft,
    AwaitingPayment,
    InvoiceIssued,
    Paid,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutTransition {
    PaidCheckout,
    TrialStart,
    FreeActivation,
    CustomQuote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderIntent {
    pub order_id: Uuid,
    pub idempotency_key: String,
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub customer_account_branch_id: Uuid,
    pub customer_account_org_id: Uuid,
    pub seller_branch_id: Uuid,
    pub legal_issuer: String,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub currency: String,
    pub total_minor: i64,
    pub due_now_minor: i64,
    pub transition: CheckoutTransition,
    pub status: OrderStatus,
    pub invoice_id: Option<Uuid>,
    pub processor_session_id: Option<String>,
    pub settlement_account_reference: Option<String>,
    pub settlement_environment: Option<SettlementEnvironment>,
    pub accepted_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

pub struct InvoiceAttach<'a> {
    pub order_id: Uuid,
    pub invoice_id: Uuid,
    pub issuer_branch_id: Uuid,
    pub customer_branch_id: Uuid,
    pub customer_org_id: Uuid,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub currency: &'a str,
    pub total_minor: i64,
    pub amount_due_minor: i64,
}

