use crate::keywords::table_access::{check_table_access, filter_fields_by_role, AccessType, UserRoles};
use botbasic_core::security_utils::sanitize_identifier;
use botbasic_types::UserSession;
use botbasic_types::BasicRuntime;
use botbasic_core::utils;
use botbasic_core::utils::to_array;
use diesel::prelude::*;
use diesel::sql_types::Text;
use log::{trace, warn};
use rhai::Dynamic;
use rhai::Engine;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

#[derive(QueryableByName)]
struct JsonRow {
    #[diesel(sql_type = Text)]
    row_data: String,
}

/// The pool that owns a bot's data tables.
///
/// `tables.bas` is materialised by `sync_bot_tables`, which creates the table in
/// the bot's own database (`bot_{branch}_{bot}`) — the same database that
/// `SAVE`/`UPDATE`/`INSERT`/`DELETE` write through `get_bot_pool`. A read that
/// resolves anywhere else looks at the server database and answers
/// `relation "…" does not exist`; the server pool is only the fallback for a
/// context with no tenant database, exactly like the writers.
fn data_pool(state: &dyn BasicRuntime, bot_id: Uuid) -> botlib::db_pool::DbPool {
    state
        .bot_database_manager()
        .get_bot_pool(bot_id)
        .unwrap_or_else(|| state.db_pool().clone())
}

pub fn register_find_keyword(state: Arc<dyn BasicRuntime>, user: UserSession, engine: &mut Engine) {
    let state_for_closure = Arc::clone(&state);
    let bot_id = user.bot_id;
    let user_roles = UserRoles::from_user_session(&user);

    if let Err(e) = engine
        .register_custom_syntax(["FIND", "$expr$", ",", "$expr$"], false, {
            move |context, inputs| {
                let table_name = context.eval_expression_tree(&inputs[0])?;
                let filter = context.eval_expression_tree(&inputs[1])?;
                let binding2 = table_name.to_string();
                let binding3 = filter.to_string();

                // Rows come from the bot's database — the one the writers use.
                let mut binding = data_pool(state_for_closure.as_ref(), bot_id)
                    .get()
                    .map_err(|e| format!("Bot DB error: {e}"))?;

                // Permission metadata (`dynamic_table_definitions`) lives in the
                // server database, so the access check keeps its own connection.
                let mut meta_conn = state_for_closure
                    .db_pool()
                    .get()
                    .map_err(|e| format!("DB error: {e}"))?;

                let access_info = match check_table_access(
                    &mut meta_conn,
                    &binding2,
                    &user_roles,
                    AccessType::Read,
                ) {
                    Ok(info) => info,
                    Err(e) => {
                        warn!("FIND access denied: {e}");
                        return Err(e.into());
                    }
                };
                drop(meta_conn);

                let (tx, rx) = std::sync::mpsc::channel();
                let table_str_clone = binding2.clone();
                let filter_str_clone = binding3.clone();
                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build();
                    let result = match rt {
                        Ok(rt) => rt.block_on(async { execute_find(&mut binding, &table_str_clone, &filter_str_clone) })
                        .map_err(|e| format!("DB error: {e}")),
                        Err(_) => Err("Failed to create runtime".into()),
                    };
                    if let Err(e) = tx.send(result) {
                        log::warn!("FIND worker: failed to send result over channel: {e}");
                    }
                });
                let result = rx.recv().unwrap_or(Err("Failed to receive result".into()))?;

                if let Some(results) = result.get("results") {
                    let filtered =
                        filter_fields_by_role(results.clone(), &user_roles, &access_info);
                    let array = to_array(&utils::json_value_to_dynamic(&filtered));
                    Ok(Dynamic::from(array))
                } else {
                    Err("No results".into())
                }
            }
        })
    {
        log::error!("Failed to register the custom syntax: {e}");
    }
}

pub fn execute_find(
    conn: &mut diesel::PgConnection,
    table_str: &str,
    filter_str: &str,
) -> Result<Value, String> {
    trace!(
        "Starting execute_find with table: {table_str}, filter: {filter_str}"
    );

    let safe_table = sanitize_identifier(table_str);

    let (where_clause, params) = utils::parse_filter(filter_str).map_err(|e| e.to_string())?;

    let query = format!(
        "SELECT row_to_json(t)::text as row_data FROM (SELECT * FROM {safe_table} WHERE {where_clause} LIMIT 10) t"
    );

    let raw_results: Vec<JsonRow> = if params.is_empty() {
        diesel::sql_query(&query)
            .load(conn)
            .map_err(|e| {
                log::error!("SQL execution error: {e}");
                e.to_string()
            })?
    } else {
        diesel::sql_query(&query)
            .bind::<Text, _>(&params[0])
            .load(conn)
            .map_err(|e| {
                log::error!("SQL execution error: {e}");
                e.to_string()
            })?
    };

    let results: Vec<Value> = raw_results
        .into_iter()
        .filter_map(|row| serde_json::from_str(&row.row_data).ok())
        .collect();

    Ok(json!({
        "command": "find",
        "table": table_str,
        "filter": filter_str,
        "results": results,
        "count": results.len()
    }))
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod find_tests;
