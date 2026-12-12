//! Sales XRM crate (#2540 consolidation).
//!
//! `/api/xrm/quotes` and `/api/xrm/orders` are the live surface; the older
//! `/api/sales/*` paths answer `410 Gone` with a canonical hint. Approving a
//! document raises exactly one billing invoice for its deal (#3077).

pub mod approve;
pub mod branch;
pub mod db;
pub mod documents;
pub mod handlers;
pub mod leads;
pub mod leads_quotes;
pub mod links;
pub mod models;
pub mod orders;
pub mod reconcile;
pub mod routes;
pub mod sources;
pub mod storage;
pub mod values;

pub use routes::configure;
