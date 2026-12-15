pub(crate) use axum::{ extract::{Path, State}, response::IntoResponse, };
pub(crate) use diesel::prelude::*;
pub(crate) use log::{info, warn};
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;
pub(crate) use crate::models::{AppState, EmailError, extract_user_from_session};

#[derive(Debug, QueryableByName, serde::Serialize)]
pub struct SignatureRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub content_plain: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Bool>)]
    pub is_default: Option<bool>,
}

#[derive(Debug, QueryableByName, serde::Serialize)]
pub struct TemplateRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub subject_template: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub body_html_template: String,
}

#[derive(Debug, QueryableByName, serde::Serialize)]
pub struct RuleRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub conditions_json: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub actions_json: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub is_active: bool,
}

/// #3902 — the state the database acknowledged after a rule toggle. The client
/// renders this value instead of trusting the click.
#[derive(Debug, QueryableByName)]
pub struct RuleActiveRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub is_active: bool,
}

use axum::http::StatusCode;

mod folder_nav;
mod create_rule;
mod list_emails_htmx;
mod list_labels_htmx;
mod list_templates_htmx;
mod mail_list_render;
mod search_emails_htmx;

pub use folder_nav::*;
pub use create_rule::*;
pub use list_emails_htmx::*;
pub(crate) use mail_list_render::{render_mail_list, render_mail_list_filtered};
pub use list_labels_htmx::*;
pub use list_templates_htmx::*;
pub use search_emails_htmx::*;
