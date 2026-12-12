//! Leads, quotes and orders endpoints for the Sales XRM suite app.
//!
//! The implementation lives in focused modules so no file carries the whole
//! sales surface on its own: [`crate::leads`] for leads, [`crate::documents`]
//! and [`crate::orders`] for the billable documents and [`crate::reconcile`] /
//! [`crate::approve`] for turning an approved document into a billing invoice
//! (#3077). This module keeps the historical import paths
//! (`leads_quotes::list_quotes`, …) working.

pub use crate::approve::{approve_order, approve_quote};
pub use crate::documents::{create_quote, list_quotes, NewQuote, Quote};
pub use crate::leads::{create_lead, list_leads, Lead, NewLead};
pub use crate::orders::{create_order, list_orders, NewOrder, Order};
