//! Database demo-data seeding.
//!
//! All inserts are guarded so re-running is safe. Every domain is scoped to
//! the dedicated sample tenant (org/branch/bot), never to a real tenant or to
//! the nil/global scope.

pub(crate) use crate::sample::{ensure_sample_scope, SampleScope};
pub(crate) use diesel::prelude::*;
pub(crate) use diesel::sql_query;
pub(crate) use diesel::sql_types::{Integer, Nullable, Text, Uuid as SqlUuid};
pub(crate) use uuid::Uuid;

/// Scopes resolved at seed time from the dedicated sample tenant so demo data
/// never lands in a real tenant. Real tenants are never queried or modified.
pub struct Scopes {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
    pub org_str: String,
    pub branch_str: String,
    pub bot_str: String,
    pub user_str: String,
}

#[derive(diesel::QueryableByName)]
struct UuidRowNamed {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

mod seed;
mod seed_calendar;
pub(crate) mod seed_chat;
mod seed_defaults;
mod seed_notes;
mod seed_people;
mod seed_preview;
mod seed_social;
// #3229 — the clothing-retailer launch pack (data + rules, then the seed).
mod goals_pack;
mod seed_goals_pack;

pub use seed::*;
use seed_calendar::*;
use seed_chat::*;
use seed_defaults::*;
use seed_goals_pack::*;
use seed_people::*;
pub(crate) use seed_people::seed_xrm_fixture;
use seed_preview::*;
use seed_social::*;

#[cfg(test)]
mod billing_pg;

#[cfg(test)]
mod scope_pg;
