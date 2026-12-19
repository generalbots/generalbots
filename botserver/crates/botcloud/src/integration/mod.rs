//! SaaS Integration → XRM, ERP (GL) and Subscriptions.
//!
//! Connects the SaaS checkout flow with:
//! - **XRM**: creates contact and deal (opportunity) in pipeline
//! - **ERP (GL)**: posts entry to general ledger when invoice is paid
//! - **Subscription**: creates recurring record in `billing_recurring`
//! - **Signup**: creates tenant, org, branch, bot, OtterIO bucket, trial subscription, workspace

pub(crate) use chrono::{Utc, Duration};
pub(crate) use diesel::deserialize::QueryableByName;
pub(crate) use diesel::sql_types::{Date, Nullable, Numeric, Text, Timestamptz, Uuid as DieselUuid};
pub(crate) use diesel::RunQueryDsl;
pub(crate) use diesel::PgConnection;
pub(crate) use botsecurity::command_guard::SafeCommand;
pub(crate) use std::io::Write;
pub(crate) use std::path::Path;
pub(crate) use uuid::Uuid;

/// Helper struct to read Uuid from raw SQL queries.
#[derive(QueryableByName, Debug)]
struct IdRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
}

use crate::{DbPool, SaasConfig};

mod slugify;
#[cfg(test)]
mod slugify_tests;
mod link_org_to_tenant;
mod signup_provider_scope;
mod copy_dir_all;
mod bucket_provision;
mod commercial_events;
mod commercial_projection;
mod commercial_rules;
#[cfg(test)]
mod commercial_rules_tests;

pub use slugify::*;
pub use link_org_to_tenant::*;
pub use signup_provider_scope::*;
pub use copy_dir_all::*;
pub use bucket_provision::*;
pub use commercial_events::*;
pub use commercial_projection::*;
pub use commercial_rules::*;
