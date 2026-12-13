pub mod xrm_activity;
pub mod email_triage;
pub mod mail_reason;
pub mod account_types;
pub mod schema;
pub mod models;
pub mod types;
pub mod routes;
pub mod handlers;
pub mod unified_inbox;
pub mod threading;
pub mod thread_actions;
pub mod conversation;
pub mod conversation_store;
pub mod conversation_render;
pub mod conversation_labels;
pub mod search_handler;
pub mod draft_handler;
pub mod mail_context;
pub mod mail_context_render;
pub mod thread_assist;
pub mod thread_followup;
pub mod signature_design;
pub mod signature_delivery;
pub mod oauth;
pub mod secret_box;
pub(crate) mod credential_migration;
pub mod imap_folders;
pub mod attachments;
pub mod address_list;
pub mod html_body;
pub mod sent_store;
pub mod delivery;
pub mod tone_edit;
pub mod tone_service;
pub mod tracking_guard;
pub mod tracking_notify;
pub mod smtp_transport;
pub mod spool_drain;
#[cfg(feature = "mail")]
pub mod imap_auth;
#[cfg(feature = "mail")]
mod backoff;
#[cfg(feature = "mail")]
mod poller_fetch;
#[cfg(feature = "mail")]
pub mod poller;
/// One-shot mailbox sync for the Mail app's retry action (#3206).
#[cfg(feature = "mail")]
#[path = "poller_manual.rs"]
mod poller_manual;
#[cfg(feature = "mail")]
pub(crate) use poller_manual::sync_account_now;
#[cfg(feature = "mail")]
mod poller_replies;

pub use models::*;
pub use types::*;

#[cfg(test)]
#[path = "secret_resolution_tests.rs"]
mod secret_resolution_tests;
