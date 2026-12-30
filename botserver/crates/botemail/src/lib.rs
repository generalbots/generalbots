pub mod account_types;
pub mod address_list;
pub mod attachment_local;
pub mod attachments;
#[cfg(feature = "mail")]
mod backoff;
pub mod conversation;
pub mod conversation_labels;
pub mod conversation_render;
pub mod conversation_store;
pub(crate) mod credential_migration;
pub mod delivery;
pub mod draft_handler;
pub mod email_triage;
pub mod fixture;
pub mod handlers;
pub mod html_body;
#[cfg(feature = "mail")]
pub mod imap_auth;
pub mod imap_folders;
pub mod mail_context;
pub mod mail_context_render;
pub mod mail_reason;
pub mod models;
pub mod oauth;
#[cfg(feature = "mail")]
pub mod poller;
#[cfg(feature = "mail")]
mod poller_fetch;
/// One-shot mailbox sync for the Mail app's retry action (#3206).
#[cfg(feature = "mail")]
#[path = "poller_manual.rs"]
mod poller_manual;
pub mod routes;
pub mod schedule;
pub mod schema;
pub mod search_handler;
pub mod search_query;
pub mod secret_box;
pub mod sent_store;
pub mod signature_list;
pub mod signature_delivery;
pub mod signature_design;
pub mod signature_vector;
pub mod smtp_transport;
pub mod spool_drain;
pub mod thread_actions;
pub mod thread_assist;
pub mod thread_followup;
pub mod threading;
pub mod tone_edit;
pub mod tone_service;
pub mod tracking_guard;
pub mod tracking_notify;
pub mod types;
pub mod unified_inbox;
pub mod xrm_activity;
#[cfg(feature = "mail")]
pub(crate) use poller_manual::sync_account_now;
#[cfg(feature = "mail")]
mod poller_replies;

pub use models::*;
pub use types::*;

#[cfg(test)]
#[path = "secret_resolution_tests.rs"]
mod secret_resolution_tests;
