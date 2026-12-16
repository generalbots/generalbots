pub(crate) use crate::handlers::tracking;
#[cfg(feature = "mail")]
pub(crate) use crate::models::ImapCredentialsRow;
pub(crate) use crate::models::{
    extract_user_from_session, AppState, EmailError, SmtpCredentialsRow,
};
pub(crate) use crate::types::{
    ApiResponse, EmailResponse, EmailTrackingParams, FolderInfo, ListEmailsRequest,
    SaveDraftRequest, SaveDraftResponse, SendEmailRequest,
};
pub(crate) use axum::{
    extract::{Path, State},
    Json,
};
pub(crate) use base64::{engine::general_purpose, Engine as _};
pub(crate) use diesel::prelude::*;
pub(crate) use lettre::{transport::smtp::authentication::Credentials, Message, SmtpTransport, Transport};
#[cfg(feature = "mail")]
pub(crate) use mailparse::{parse_mail, MailHeaderMap};
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;

#[derive(Debug, serde::Deserialize)]
pub struct BulkActionRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, serde::Deserialize)]
pub struct BulkMarkReadRequest {
    pub ids: Vec<Uuid>,
    pub is_read: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct CreateLabelRequest {
    pub name: String,
    pub color: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct BulkAddLabelRequest {
    pub ids: Vec<Uuid>,
    pub label_name: String,
}

/// #3482 — folder administration. `account_id` is optional: the primary
/// mailbox is used when the caller does not name one.
#[derive(Debug, serde::Deserialize)]
pub struct FolderCreateRequest {
    pub account_id: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct FolderRenameRequest {
    pub account_id: Option<Uuid>,
    pub from: String,
    pub to: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct FolderDeleteRequest {
    pub account_id: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct BulkMoveRequest {
    pub ids: Vec<Uuid>,
    pub folder: String,
}

#[derive(Debug, serde::Serialize)]
pub struct FolderChange {
    pub folder: String,
    pub moved: usize,
    /// Always true today: folders are local to this mailbox cache, the
    /// provider is not asked to create or rename anything (#3482).
    pub local_only: bool,
}

/// #3482 — categories are applied without moving mail.
#[derive(Debug, serde::Deserialize)]
pub struct BulkRemoveLabelRequest {
    pub ids: Vec<Uuid>,
    pub label_id: Uuid,
}

#[derive(Debug, serde::Deserialize)]
pub struct RenameLabelRequest {
    pub label_id: Uuid,
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct DeleteLabelRequest {
    pub label_id: Uuid,
}

#[derive(Debug, serde::Serialize)]
pub struct LabelChange {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    pub affected: usize,
}

mod add_label_to_emails_bulk;
mod after_send;
mod archive_emails_bulk;
mod create_label;
mod decrypt_password;
mod folders_local;
mod labels_bulk;
mod list_folders;
mod list_messages;
// #3298 — what the outbound spool is still holding, scoped to the caller.
mod queue_status;
mod reply_headers;
mod send_delivery;
mod send_email;
mod smtp_settings;
#[cfg(feature = "mail")]
mod sync_account;

pub use add_label_to_emails_bulk::*;
pub use archive_emails_bulk::*;
pub use create_label::*;
pub use decrypt_password::*;
pub use folders_local::*;
pub use labels_bulk::*;
pub use list_folders::*;
pub use list_messages::*;
pub use queue_status::*;
pub(crate) use send_email::deliver_request;
pub use send_delivery::send_email;
#[cfg(feature = "mail")]
pub use sync_account::*;
