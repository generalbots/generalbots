//! Shared context passed to sample record seeders (#4244).

use std::collections::HashMap;

use botcore::i18n::Locale;
use serde_json::Value;
use uuid::Uuid;

use super::catalog::CatalogTemplate;
use super::workday_model::ParsedEmail;
use super::workday_pack::PackAsset;
use super::workday_store_rows::{ParticipantRow, RunRow};

pub(crate) struct SeedContext<'a> {
    pub(crate) run: &'a RunRow,
    pub(crate) template: &'a CatalogTemplate,
    pub(crate) locale: &'a Locale,
    pub(crate) brief_asset: &'a PackAsset,
    pub(crate) tracker_asset: &'a PackAsset,
    pub(crate) request_asset: &'a PackAsset,
    pub(crate) meeting_asset: &'a PackAsset,
    pub(crate) task_title: &'a str,
    pub(crate) task_context: &'a str,
    pub(crate) task_request: &'a str,
    pub(crate) request_subject: &'a str,
    pub(crate) parsed_request: &'a ParsedEmail,
    pub(crate) parsed_meeting: &'a Value,
    pub(crate) review_rows: &'a [Value],
    pub(crate) total_planned: i64,
    pub(crate) total_checked: i64,
    pub(crate) total_pending: i64,
    pub(crate) previous_date: &'a str,
    pub(crate) due_at: &'a str,
    pub(crate) meeting_start: &'a str,
    pub(crate) meeting_end: &'a str,
    pub(crate) next_start: &'a str,
    pub(crate) next_end: &'a str,
    pub(crate) learner_addr: &'a str,
    pub(crate) operations_addr: &'a str,
    pub(crate) review_addr: &'a str,
    pub(crate) communications_addr: &'a str,
    pub(crate) service_addr: &'a str,
    pub(crate) team_folder: &'a str,
    pub(crate) cases_folder: &'a str,
    pub(crate) folder_index: &'a [Value],
    pub(crate) tracker_record: &'a Value,
    pub(crate) base: &'a Value,
    pub(crate) roles: &'a HashMap<String, &'a ParticipantRow>,
}

impl SeedContext<'_> {
    pub(crate) fn role_id(&self, role: &str) -> Option<Uuid> {
        self.roles.get(role).map(|participant| participant.id)
    }

    pub(crate) fn role_name(&self, role: &str) -> String {
        self.roles
            .get(role)
            .map(|participant| participant.display_name.clone())
            .unwrap_or_else(|| role.to_string())
    }
}
