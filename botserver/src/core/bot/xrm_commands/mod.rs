//! #1441 P3 — XRM chat-command executors (`xrm.pipeline.forecast`,
//! `xrm.leads.create`, `xrm.leads.report`, `xrm.deal.create`,
//! `xrm.deal.move-stage`, `xrm.contact.create`). The dispatch arms live in
//! `api_catalog.rs`; every helper here is branch-scoped through `branch_scope`.
//!
//! #1730 — the executors outgrew the 450-line limit, so they are split by
//! responsibility into sibling modules. Every command is re-exported here, so
//! the `xrm_commands::*` paths used by the dispatcher are unchanged.

mod contacts;
mod deals;
mod forecast;
mod leads;
mod report;
mod rows;

pub(crate) use contacts::xrm_create_contact_command;
pub(crate) use deals::{xrm_create_deal_command, xrm_move_deal_stage_command};
pub(crate) use forecast::xrm_forecast_command;
pub(crate) use leads::xrm_create_lead_command;
pub(crate) use report::xrm_pipeline_report_command;
