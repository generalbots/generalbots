//! Deterministic Q3 Sales fixture for the Sheet MVP (#4774).
//!
//! The fixture is a Drive-saved workbook in the caller's own `sheets/`
//! namespace: two worksheets, monthly values, SUM/AVERAGE formulas, a chart
//! configuration, an autofilter/table plus list validation. The workbook id is
//! derived from the user id, so re-running the seed is idempotent and never
//! duplicates or overwrites an operator's edits. All data is synthetic and
//! contains no PII, secrets or outbound side effects.

use crate::fixture_locale::{self, FixtureStrings};
use crate::state::{
    drive_error_is_not_found, get_user_sheets_path, persist_sheet_to_drive, SheetState,
};
use crate::types::Spreadsheet;
use chrono::{TimeZone, Utc};
use serde::Serialize;
use uuid::Uuid;

/// Stable fixture version returned by the seed action.
pub const FIXTURE_VERSION: &str = "sheet-mvp-v1";
/// Visible workbook name (kept invariant so UAT/operators can find it).
pub const FIXTURE_NAME: &str = "Q3 Sales";
/// Canonical English fixture document committed in this crate.
pub const FIXTURE_DOCUMENT: &str = include_str!("../fixtures/q3_sales_4774.json");

#[derive(Debug, Clone, Serialize)]
pub struct FixtureSeedOutcome {
    pub fixture: String,
    pub id: String,
    pub name: String,
    pub created: bool,
    pub worksheets: usize,
    pub charts: usize,
    pub validations: usize,
    pub tables: usize,
}

/// Deterministic per-user workbook id: reruns reuse the same workbook and two
/// users never share one.
pub fn fixture_sheet_id(user_id: &str) -> String {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{user_id}:sheet:q3-sales:{FIXTURE_VERSION}").as_bytes(),
    )
    .to_string()
}

fn fixture_timestamp() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

/// Builds the localized, recalculated workbook without touching storage.
pub fn build_fixture(user_id: &str, locale: &str) -> Result<Spreadsheet, String> {
    let mut sheet: Spreadsheet = serde_json::from_str(FIXTURE_DOCUMENT)
        .map_err(|error| format!("invalid Q3 Sales fixture document: {error}"))?;
    let timestamp = fixture_timestamp();
    sheet.id = fixture_sheet_id(user_id);
    sheet.owner_id = user_id.to_string();
    sheet.name = FIXTURE_NAME.to_string();
    sheet.created_at = timestamp;
    sheet.updated_at = timestamp;
    sheet.acl.clear();
    let target: FixtureStrings =
        fixture_locale::strings(fixture_locale::locale_code(Some(locale)));
    fixture_locale::localize(&mut sheet, target);
    // Formulas and charts are cached in the stored document too, so a cold
    // load and a seed response agree even before the loader recalculation pass.
    botsheet_core::recalc::recalculate_workbook(&mut sheet.worksheets);
    botsheet_core::chart_data::refresh_chart_data(&mut sheet.worksheets);
    Ok(sheet)
}

fn count_charts(sheet: &Spreadsheet) -> usize {
    sheet
        .worksheets
        .iter()
        .map(|worksheet| {
            worksheet
                .charts
                .as_ref()
                .map_or(0, |charts| charts.len())
        })
        .sum()
}

fn count_validations(sheet: &Spreadsheet) -> usize {
    sheet
        .worksheets
        .iter()
        .map(|worksheet| {
            worksheet
                .validations
                .as_ref()
                .map_or(0, |rules| rules.len())
        })
        .sum()
}

fn count_tables(sheet: &Spreadsheet) -> usize {
    sheet
        .worksheets
        .iter()
        .map(|worksheet| {
            worksheet
                .tables
                .as_ref()
                .map_or(0, |tables| tables.len())
        })
        .sum()
}

/// Seeds the workbook into the caller's Drive-backed sheet namespace. Existing
/// workbooks (including operator edits) are left untouched.
pub async fn ensure_q3_sales_fixture(
    state: &SheetState,
    user_id: &str,
    locale: &str,
) -> Result<FixtureSeedOutcome, String> {
    let sheet = build_fixture(user_id, locale)?;
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;
    let path = format!("{}/{}.json", get_user_sheets_path(user_id), sheet.id);
    let exists = match drive.get_object("gbo", &path).await {
        Ok(_) => true,
        Err(error) if drive_error_is_not_found(&error) => false,
        Err(error) => return Err(format!("could not check Q3 Sales fixture: {error}")),
    };
    let created = if exists {
        false
    } else {
        persist_sheet_to_drive(state, user_id, &sheet).await?;
        true
    };
    Ok(FixtureSeedOutcome {
        fixture: FIXTURE_VERSION.to_string(),
        id: sheet.id.clone(),
        name: sheet.name.clone(),
        created,
        worksheets: sheet.worksheets.len(),
        charts: count_charts(&sheet),
        validations: count_validations(&sheet),
        tables: count_tables(&sheet),
    })
}
