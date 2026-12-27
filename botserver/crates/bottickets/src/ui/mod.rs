pub(crate) use axum::{ extract::{Path, Query, State}, http::HeaderMap, response::{Html, IntoResponse}, routing::{get, post}, Router, };
pub(crate) use chrono::Utc as ChronoUtc;
pub(crate) use diesel::prelude::*;
pub(crate) use serde::Deserialize;
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;
pub(crate) use crate::{scoped_ticket, support_tickets, tenant_branch, ticket_comments, ticket_sla_policies, SupportTicket, TicketComment, TicketsState};

#[derive(Debug, Deserialize)]
pub struct StatusQuery {
    pub status: Option<String>,
    pub priority: Option<String>,
    pub category: Option<String>,
    pub record_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

#[derive(Deserialize)]
pub struct AiSuggestForm {
    pub subject: Option<String>,
    pub description: Option<String>,
}

mod html_escape;
mod handle_tickets_cards;
mod handle_stats_by_status;
mod handle_ai_suggest;
mod stats_helpers;
mod sla_queue;
mod escalation_preview;
mod reply;
mod ticket_detail;

pub use html_escape::*;
use handle_tickets_cards::*;
use handle_stats_by_status::*;
use handle_ai_suggest::*;
use stats_helpers::*;
use sla_queue::*;
use escalation_preview::*;
use reply::*;
use ticket_detail::*;

#[cfg(test)]
#[path = "html_escape_tests.rs"]
mod html_escape_tests;

#[cfg(test)]
#[path = "handle_ai_suggest_tests.rs"]
mod handle_ai_suggest_tests;

#[cfg(test)]
#[path = "stats_helpers_tests.rs"]
mod stats_helpers_tests;
