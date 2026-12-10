use axum::Router;
use std::sync::Arc;

use crate::session_pool::DbPool;
use botanalytics::GetBotContextFn;

pub fn configure_goals_routes() -> Router<(Arc<DbPool>, GetBotContextFn)> {
    botanalytics::goals::configure_goals_routes()
}

/// Install the host callbacks for the live `sheet` and `api_command` metric
/// sources (#3216). The goals crate owns the selector, numeric coercion and
/// timeout; only Drive and the api command catalog live here.
///
/// Called once from the goals router merge. A second call is ignored, so the
/// first (real) provider always wins.
pub fn install_live_sources(state: &Arc<botcore::shared::state::AppState>, pool: Arc<DbPool>) {
    // #3214 — the sheet import hands the uploaded workbook to the same
    // spreadsheet reader the Sheet app uses, then maps its CSV like a paste.
    if !botanalytics::goals::install_sheet_csv_parser(sheet_csv) {
        log::debug!("goals: sheet CSV parser already installed");
    }
    let provider = Arc::new(GoalsLiveSources {
        state: Arc::clone(state),
        pool,
    });
    if !botanalytics::goals::install_live_source_provider(provider) {
        log::debug!("goals: live metric source provider already installed");
    }
}

/// Workbook bytes → the requested worksheet as CSV text, using the product's
/// own import and export path.
fn sheet_csv(bytes: &[u8], worksheet: Option<&str>) -> Result<String, String> {
    #[cfg(feature = "sheet")]
    {
        let detected = botsheet::storage::detect_spreadsheet_format(bytes);
        let filename = format!("import.{detected}");
        let spreadsheet = botsheet::storage::import_spreadsheet_bytes(
            bytes,
            &filename,
            "goals-import",
        )?;
        let selected = match worksheet {
            Some(name) => spreadsheet
                .worksheets
                .iter()
                .find(|sheet| sheet.name == name)
                .ok_or_else(|| {
                    let available = spreadsheet
                        .worksheets
                        .iter()
                        .map(|sheet| sheet.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("worksheet \"{name}\" not found (available: {available})")
                })?,
            None => spreadsheet
                .worksheets
                .iter()
                .find(|sheet| sheet.sheet_state.is_none())
                .or_else(|| spreadsheet.worksheets.first())
                .ok_or_else(|| "the sheet document has no worksheets".to_string())?,
        };
        let mut single = spreadsheet.clone();
        single.worksheets = vec![selected.clone()];
        Ok(botsheet::export::export_to_csv(&single))
    }
    #[cfg(not(feature = "sheet"))]
    {
        let _ = (bytes, worksheet);
        Err("the spreadsheet feature is off on this server".to_string())
    }
}

struct GoalsLiveSources {
    state: Arc<botcore::shared::state::AppState>,
    pool: Arc<DbPool>,
}

#[async_trait::async_trait]
impl botanalytics::goals::LiveSourceProvider for GoalsLiveSources {
    async fn load_sheet(
        &self,
        request: botanalytics::goals::SheetSourceRequest,
    ) -> Result<serde_json::Value, botanalytics::goals::SourceError> {
        let user = request.user_id.to_string();
        if looks_like_drive_path(&request.workbook) {
            return load_sheet_from_drive(self.state.as_ref(), &user, &request.workbook).await;
        }
        load_sheet_by_id(self.state.as_ref(), &user, &request.workbook).await
    }

    async fn run_command(
        &self,
        request: botanalytics::goals::ApiCommandRequest,
    ) -> Result<serde_json::Value, botanalytics::goals::SourceError> {
        let bot_uuid = bot_for_branch(&self.pool, request.branch_id)
            .ok_or(botanalytics::goals::SourceError::CommandFailed)?;
        match crate::core::bot::api_catalog::execute_command(
            self.state.as_ref(),
            bot_uuid,
            request.user_id,
            &request.command,
            &request.params,
        )
        .await
        {
            Ok(answer) => Ok(answer),
            Err(error) => {
                botlog::safe_warn!(
                    "goals: api command metric '{}' failed: {}",
                    request.command,
                    error
                );
                Err(botanalytics::goals::SourceError::CommandFailed)
            }
        }
    }
}

fn looks_like_drive_path(workbook: &str) -> bool {
    workbook.contains('/')
        || workbook.ends_with(".xlsx")
        || workbook.ends_with(".xls")
        || workbook.ends_with(".xlsm")
        || workbook.ends_with(".ods")
        || workbook.ends_with(".json")
}

fn bot_for_branch(pool: &DbPool, branch_id: uuid::Uuid) -> Option<uuid::Uuid> {
    use diesel::prelude::*;
    let mut conn = pool.get().ok()?;
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .order((
            botschema::bots::is_default.desc(),
            botschema::bots::created_at.asc(),
        ))
        .select(botschema::bots::id)
        .first(&mut conn)
        .ok()
}

/// The Sheet app's persistence bucket (`botsheet::tenant_access::SHEET_BUCKET`).
fn drive_bucket() -> &'static str {
    "gbo"
}

async fn load_sheet_from_drive(
    state: &botcore::shared::state::AppState,
    user_id: &str,
    path: &str,
) -> Result<serde_json::Value, botanalytics::goals::SourceError> {
    if !botdrive::tenant_access::path_belongs_to_owner(path, user_id) {
        return Err(botanalytics::goals::SourceError::SheetUnreadable);
    }
    let drive = state
        .drive
        .as_ref()
        .ok_or(botanalytics::goals::SourceError::SheetUnreadable)?;
    let bytes = drive
        .get_object(drive_bucket(), path)
        .await
        .map_err(|error| {
            botlog::safe_warn!("goals: sheet metric read of {path} failed: {error}");
            botanalytics::goals::SourceError::SheetUnreadable
        })?;
    if path.ends_with(".json") {
        return serde_json::from_slice(&bytes)
            .map_err(|_| botanalytics::goals::SourceError::SheetUnreadable);
    }
    #[cfg(feature = "sheet")]
    {
        let name = path.rsplit('/').next().unwrap_or("import.xlsx");
        let spreadsheet = botsheet::storage::import_spreadsheet_bytes(&bytes, name, user_id)
            .map_err(|_| botanalytics::goals::SourceError::SheetUnreadable)?;
        serde_json::to_value(spreadsheet)
            .map_err(|_| botanalytics::goals::SourceError::SheetUnreadable)
    }
    #[cfg(not(feature = "sheet"))]
    {
        Err(botanalytics::goals::SourceError::ProviderUnavailable)
    }
}

#[cfg(feature = "sheet")]
async fn load_sheet_by_id(
    state: &botcore::shared::state::AppState,
    user_id: &str,
    sheet_id: &str,
) -> Result<serde_json::Value, botanalytics::goals::SourceError> {
    let drive = state.drive.as_ref().map(|drive| {
        Arc::new(crate::sheet::drive_adapter::DriveOpsAdapter(drive.clone()))
            as Arc<dyn crate::sheet::state::DriveOps>
    });
    let sheet_state = crate::sheet::state::SheetState::new(drive);
    let spreadsheet = crate::sheet::state::load_sheet_by_id(&sheet_state, user_id, sheet_id)
        .await
        .map_err(|error| {
            botlog::safe_warn!("goals: sheet metric load of '{sheet_id}' failed: {error}");
            botanalytics::goals::SourceError::SheetUnreadable
        })?;
    serde_json::to_value(spreadsheet)
        .map_err(|_| botanalytics::goals::SourceError::SheetUnreadable)
}

#[cfg(not(feature = "sheet"))]
async fn load_sheet_by_id(
    _state: &botcore::shared::state::AppState,
    _user_id: &str,
    _sheet_id: &str,
) -> Result<serde_json::Value, botanalytics::goals::SourceError> {
    Err(botanalytics::goals::SourceError::ProviderUnavailable)
}
