//! The real work a goal run performs (#3223).
//!
//! A real run either executes a program from the bot's git-owned
//! `.gbdialog` (`program_ref = tool:<name>`) or resolves the key result's
//! metric source (#3216). Both paths report a [`WorkOutcome`]; the engine in
//! `botanalytics::goals::run_state` decides what to persist.
//!
//! The program runs through the same `ScriptService` a chat tool uses, so a
//! goal program is ordinary BASIC (keywords, Drive, mail, sheets) with the run
//! and key result injected as variables. Its return value is the number the
//! checkpoint may record: `42`, `{"value": 42}` or a fenced JSON block.
//!
//! #3224 — there is no goals-private program store. A reference resolves to
//! `{bot}.gbdialog/{name}.bas` and nothing else: a missing file is
//! `program_missing`, a reference outside the repository (or a copy that only
//! exists in the legacy private store) is `program_not_in_repo` and is never
//! executed.

use std::sync::Arc;

use async_trait::async_trait;
use botanalytics::goals::{
    resolve_metric_source_value, ProgramRef, RunWork, WorkOutcome, REASON_PROGRAM_FAILED,
};
use botautotask::program::{
    content_hash, is_stale, ProgramName, REASON_PROGRAM_MISSING, REASON_PROGRAM_NOT_IN_REPO,
};
use botcore::shared::state::AppState;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

/// Machine code when the run's key result is gone or has no scope.
const REASON_CONTEXT_MISSING: &str = "program_context_missing";
/// Machine code when the bot row behind the run is gone.
const REASON_BOT_MISSING: &str = "bot_missing";

pub(super) struct BotRunWork {
    state: Arc<AppState>,
    run_id: String,
}

impl BotRunWork {
    pub(super) fn new(state: Arc<AppState>, run_id: String) -> Self {
        Self { state, run_id }
    }

    async fn context(&self) -> Option<ProgramContext> {
        let pool = self.state.conn.clone();
        let run_id = self.run_id.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().ok()?;
            load_context(&mut conn, &run_id)
        })
        .await
        .ok()
        .flatten()
    }
}

#[async_trait]
impl RunWork for BotRunWork {
    async fn execute_program(&self, program: &ProgramRef) -> WorkOutcome {
        let Some(context) = self.context().await else {
            return WorkOutcome::failure(REASON_CONTEXT_MISSING, String::new());
        };
        let Some(ref bot_name) = context.bot_name else {
            return WorkOutcome::failure(REASON_BOT_MISSING, String::new());
        };
        let name = match ProgramName::parse_for_bot(&program.name, bot_name) {
            Ok(name) => name,
            Err(error) => {
                log::warn!(
                    "goal run {} refused program '{}': {error}",
                    self.run_id,
                    program.name
                );
                return WorkOutcome::failure(error.code(), String::new());
            }
        };
        let (source, current_source) = match read_program(bot_name, &name).await {
            Some(source) => source,
            None => {
                // The file is not in the materialized `.gbdialog`. Before
                // reporting it missing, prove it is not sitting in the legacy
                // goals-private store the epic explicitly rejects: such a copy
                // is reported and never executed.
                if private_program_exists(&self.state, context.bot_id, bot_name, &name).await {
                    log::warn!(
                        "goal run {} program '{}' exists only in the goals-private store; refusing to execute it",
                        self.run_id,
                        name.as_str()
                    );
                    return WorkOutcome::failure(REASON_PROGRAM_NOT_IN_REPO, String::new());
                }
                return WorkOutcome::failure(REASON_PROGRAM_MISSING, String::new());
            }
        };
        let Some(bound_hash) = context.program_content_hash.as_deref() else {
            log::warn!(
                "goal run {} refused unbound program '{}'; re-approval required",
                self.run_id,
                name.as_str()
            );
            return WorkOutcome::failure("program_stale", String::new());
        };
        // Hash the authored `.bas`, not the generated `.ast` execution form.
        if program_is_stale(bound_hash, &current_source) {
            log::warn!(
                "goal run {} refused stale program '{}'",
                self.run_id,
                name.as_str()
            );
            return WorkOutcome::failure("program_stale", String::new());
        }
        run_program(self.state.clone(), context, source).await
    }

    async fn resolve_metric_source(&self) -> WorkOutcome {
        let Some(context) = self.context().await else {
            return WorkOutcome::failure(REASON_CONTEXT_MISSING, String::new());
        };
        let (Some(org), Some(branch), Some(key_result)) =
            (context.org_id, context.branch_id, context.key_result_id)
        else {
            return WorkOutcome::failure(REASON_CONTEXT_MISSING, String::new());
        };
        let pool = self.state.conn.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|error| error.to_string())?;
            resolve_metric_source_value(&mut conn, org, branch, key_result)
        })
        .await;
        match result {
            Ok(Ok(value)) => {
                WorkOutcome::success(format!("metric source value: {value}"), Some(value))
            }
            Ok(Err(code)) => WorkOutcome::failure(&code, String::new()),
            Err(error) => WorkOutcome::failure(
                REASON_PROGRAM_FAILED,
                sanitized(&format!("metric source task failed: {error}")),
            ),
        }
    }
}

/// Shared boundary used immediately before the script runner. Keeping the
/// hash calculation here makes it difficult for callers to accidentally gate
/// the generated AST instead of the authored source.
fn program_is_stale(bound_hash: &str, authored_source: &str) -> bool {
    let current_hash = content_hash(authored_source);
    is_stale(Some(bound_hash), Some(&current_hash))
}

/// Run metadata the program reads as variables.
#[derive(Debug, Clone)]
struct ProgramContext {
    bot_id: Uuid,
    bot_name: Option<String>,
    user_id: Uuid,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    key_result_id: Option<Uuid>,
    objective_id: Uuid,
    program_content_hash: Option<String>,
}

#[derive(Debug, QueryableByName)]
struct ContextRow {
    #[diesel(sql_type = SqlUuid)]
    objective_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    key_result_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    program_content_hash: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    bot_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
}

fn load_context(conn: &mut PgConnection, run_id: &str) -> Option<ProgramContext> {
    let row = diesel::sql_query(
        "SELECT r.objective_id, r.user_id, r.key_result_id, r.program_content_hash, \
                k.bot_id, k.org_id, k.branch_id \
           FROM goal_runs r JOIN okr_key_results k ON k.id = r.key_result_id \
          WHERE r.id = $1::uuid",
    )
    .bind::<Text, _>(run_id)
    .get_result::<ContextRow>(conn)
    .optional()
    .ok()
    .flatten()?;
    let bot_name = bot_name_for(conn, row.bot_id);
    Some(ProgramContext {
        bot_id: row.bot_id,
        bot_name,
        user_id: row.user_id,
        org_id: Some(row.org_id),
        branch_id: Some(row.branch_id),
        key_result_id: row.key_result_id,
        objective_id: row.objective_id,
        program_content_hash: row.program_content_hash,
    })
}

fn bot_name_for(conn: &mut PgConnection, bot_id: Uuid) -> Option<String> {
    #[derive(Debug, QueryableByName)]
    struct NameRow {
        #[diesel(sql_type = Text)]
        bot_name: String,
    }
    diesel::sql_query("SELECT name::text AS bot_name FROM bots WHERE id = $1")
        .bind::<SqlUuid, _>(bot_id)
        .get_result::<NameRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.bot_name)
}

/// Reads the compiled tool, falling back to the `.bas` source while the
/// DriveMonitor has not compiled it yet (same order as the event dispatcher).
/// Returns `(execution_source, authored_bas_source)` so stale checks compare
/// the bound hash with the human-authored source rather than generated AST.
async fn read_program(bot_name: &str, name: &ProgramName) -> Option<(String, String)> {
    let relative = format!(
        "{bot_name}.gborg/{bot_name}.gbai/{bot_name}.gbdialog/{}",
        name.file_name()
    );
    if !crate::core::bot::ws::handler::verify_path_within_workdir(&relative) {
        log::error!("goal run program path rejected: {relative}");
        return None;
    }
    let work = botcore::shared::utils::get_work_path();
    let bas = std::path::Path::new(&work).join(&relative);
    let authored = match tokio::fs::read_to_string(&bas).await {
        Ok(source) if !source.trim().is_empty() => source,
        Err(error) => {
            log::warn!(
                "goal run program {bot_name}/{} is not available: {error}",
                name.as_str()
            );
            return None;
        }
        _ => return None,
    };
    let ast = bas.with_extension("ast");
    if let Ok(compiled) = tokio::fs::read_to_string(&ast).await {
        if !compiled.trim().is_empty() {
            return Some((compiled, authored));
        }
    }
    Some((authored.clone(), authored))
}

/// Locations of the goals-private program store the epic rejects (#3222
/// decision 2). A program found here is reported, never executed: it is not a
/// bot source and `git_bot_monitor` never materializes it.
const PRIVATE_STORE_PREFIXES: [&str; 2] = ["/goals/programs/", "/goals/"];

/// True when the program exists only in the legacy goals-private Drive store.
async fn private_program_exists(
    state: &Arc<AppState>,
    bot_id: Uuid,
    bot_name: &str,
    name: &ProgramName,
) -> bool {
    let Some(drive) = state.drive.clone() else {
        return false;
    };
    let pool = state.conn.clone();
    let bot = bot_name.to_string();
    let location = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        Ok::<_, String>(botbasic_core::utils::bot_drive_location_for(
            &mut conn, bot_id,
        ))
    })
    .await;
    let Ok(Ok(location)) = location else {
        return false;
    };
    for prefix in PRIVATE_STORE_PREFIXES {
        let key = format!(
            "{}{}.gbdrive{prefix}{}.bas",
            location.bot_prefix,
            bot,
            name.as_str()
        );
        match drive.object_exists(&location.bucket, &key).await {
            Ok(true) => return true,
            Ok(false) => {}
            Err(error) => log::warn!(
                "goal run private-store probe failed for {}/{key}: {error}",
                location.bucket
            ),
        }
    }
    false
}

async fn run_program(state: Arc<AppState>, context: ProgramContext, source: String) -> WorkOutcome {
    let session = botlib::models::UserSession {
        id: Uuid::new_v4(),
        user_id: context.user_id,
        branch_id: context.branch_id.unwrap_or_else(Uuid::nil),
        bot_id: context.bot_id,
        org_id: context.org_id,
        title: "goal run".to_string(),
        context_data: serde_json::json!({
            "goal_run": context.objective_id.to_string(),
        }),
        current_tool: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        locked: false,
        lock_pin_hash: None,
    };
    let variables = program_variables(&context);
    let state_for_script = state.clone();
    let bot_id = context.bot_id;
    let outcome = tokio::task::spawn_blocking(move || {
        let mut service = crate::basic::ScriptService::new(state_for_script.clone(), session);
        service.load_bot_config_params(&state_for_script, bot_id);
        for (name, value) in variables {
            if let Err(error) = service.set_variable(&name, &value) {
                log::warn!("goal run variable {name} not injected: {error}");
            }
        }
        service.run(&source).map(|value| value.to_string())
    })
    .await;
    match outcome {
        Ok(Ok(output)) => WorkOutcome::success(output, None),
        Ok(Err(error)) => {
            WorkOutcome::failure(REASON_PROGRAM_FAILED, sanitized(&error.to_string()))
        }
        Err(error) => WorkOutcome::failure(
            REASON_PROGRAM_FAILED,
            sanitized(&format!("program task failed: {error}")),
        ),
    }
}

fn program_variables(context: &ProgramContext) -> Vec<(String, String)> {
    let mut variables = vec![
        (
            "goal_objective_id".to_string(),
            context.objective_id.to_string(),
        ),
        ("goal_bot_id".to_string(), context.bot_id.to_string()),
    ];
    if let Some(key_result) = context.key_result_id {
        variables.push(("goal_key_result_id".to_string(), key_result.to_string()));
    }
    variables
}

/// Logs the real error and keeps only the generic message in the run record:
/// a program error may carry a host path or a connection string.
fn sanitized(error: &str) -> String {
    botsecurity_core::error_sanitizer::log_and_sanitize_str(error, "goal_runs::program", None)
        .message
}

#[cfg(test)]
mod tests {
    use super::program_is_stale;
    use botautotask::program::content_hash;

    #[test]
    fn unchanged_bound_source_is_allowed() {
        let source = "RETURN 42\n";
        assert!(!program_is_stale(&content_hash(source), source));
    }

    #[test]
    fn edited_bound_source_is_refused_before_execution() {
        let approved = "RETURN 42\n";
        assert!(program_is_stale(&content_hash(approved), "RETURN 43\n"));
    }

    #[test]
    fn missing_binding_is_fail_closed() {
        assert!(program_is_stale("", "RETURN 42\n"));
    }
}
