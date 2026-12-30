//! Stripe Webhook — processes asynchronous payment events.
//!
//! Handled events:
//! - `checkout.session.completed` → paid invoice, XRM deal won, GL entry, subscription
//! - `invoice.paid` → recurring charge paid
//! - `invoice.payment_failed` → payment failure
//! - `charge.refunded` → refund against the original invoice
//! - `customer.subscription.*` → subscription lifecycle

pub(crate) use axum::{ extract::State, http::{HeaderMap, StatusCode}, routing::post, Json, Router, };
pub(crate) use diesel::{ExpressionMethods, QueryDsl, RunQueryDsl};
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;
pub(crate) use crate::{integration, notifier, SaasService};

mod configure_webhook_routes;
mod invoice_repository;
mod process_invoice_paid;
mod process_refund;
mod processor_inbox;
pub(crate) mod processor_mapping;
pub mod reconciliation;
mod reconciliation_invoice;
mod reconciliation_summary;

pub use configure_webhook_routes::*;
use process_invoice_paid::*;
use process_refund::*;

#[cfg(test)]
mod reconciliation_flow_tests;
#[cfg(test)]
mod reconciliation_tests;
