use crate::keywords::row_limit;
use crate::keywords::table_access::{check_table_access, filter_fields_by_role, AccessType, UserRoles};
use botbasic_core::security_utils::sanitize_identifier;
use botbasic_types::UserSession;
use botbasic_types::BasicRuntime;
use botbasic_core::utils;
use botbasic_core::utils::to_array;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text};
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

/// Executes one `FIND` against the bot's database.
///
/// `FIND "table", "filter"` keeps the historical cap of
/// [`row_limit::DEFAULT_ROW_LIMIT`]; `FIND "table", "filter LIMIT n"` asks for
/// `n` rows, validated to `1..=MAX_ROW_LIMIT`. The cap is always a bound
/// parameter, never part of the SQL text.
fn run_find(
    state: &Arc<dyn BasicRuntime>,
    bot_id: Uuid,
    user_roles: &UserRoles,
    table_name: Dynamic,
    filter: String,
    limit: i64,
) -> Result<Dynamic, Box<rhai::EvalAltResult>> {
    let binding2 = table_name.to_string();
    let binding3 = filter;

    // Rows come from the bot's database — the one the writers use.
    let mut binding = data_pool(state.as_ref(), bot_id)
        .get()
        .map_err(|e| format!("Bot DB error: {e}"))?;

    // Permission metadata (`dynamic_table_definitions`) lives in the
    // server database, so the access check keeps its own connection.
    let mut meta_conn = state.db_pool().get().map_err(|e| format!("DB error: {e}"))?;

    let access_info = match check_table_access(&mut meta_conn, &binding2, user_roles, AccessType::Read)
    {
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
            Ok(rt) => rt
                .block_on(async {
                    execute_find(&mut binding, &table_str_clone, &filter_str_clone, limit)
                })
                .map_err(|e| format!("DB error: {e}")),
            Err(_) => Err("Failed to create runtime".into()),
        };
        if let Err(e) = tx.send(result) {
            log::warn!("FIND worker: failed to send result over channel: {e}");
        }
    });
    let result = rx.recv().unwrap_or(Err("Failed to receive result".into()))?;

    if let Some(results) = result.get("results") {
        let filtered = filter_fields_by_role(results.clone(), user_roles, &access_info);
        let array = to_array(&utils::json_value_to_dynamic(&filtered));
        Ok(Dynamic::from(array))
    } else {
        Err("No results".into())
    }
}

/// Registers `FIND "table", "filter"`.
///
/// The row cap is part of the filter argument: `FIND "products",
/// "category=electronics LIMIT 20"`. It stays one registration because Rhai
/// keys custom syntax by the first token — a second `FIND` array would replace
/// this one instead of adding an arity.
pub fn register_find_keyword(state: Arc<dyn BasicRuntime>, user: UserSession, engine: &mut Engine) {
    let bot_id = user.bot_id;
    let user_roles = UserRoles::from_user_session(&user);

    if let Err(e) = engine.register_custom_syntax(
        ["FIND", "$expr$", ",", "$expr$"],
        false,
        move |context, inputs| {
            let table_name = context.eval_expression_tree(&inputs[0])?;
            let raw_filter = context.eval_expression_tree(&inputs[1])?.to_string();
            let (filter, requested) =
                row_limit::split_trailing_limit(&raw_filter).map_err(|e| e.message())?;
            let limit = match requested {
                Some(limit) => limit,
                None => row_limit::DEFAULT_ROW_LIMIT,
            };
            run_find(&state, bot_id, &user_roles, table_name, filter.to_string(), limit)
        },
    ) {
        log::error!("Failed to register the custom syntax: {e}");
    }
}

/// SQL of one `FIND`. The cap is always a bound placeholder (`$1` when the
/// filter binds no value, `$2` when it does), never a literal, so nothing a
/// caller passes can reach the statement text.
fn find_sql(safe_table: &str, where_clause: &str, filter_is_bound: bool) -> String {
    let cap = row_limit::placeholder(filter_is_bound);
    format!(
        "SELECT row_to_json(t)::text as row_data FROM (SELECT * FROM {safe_table} WHERE {where_clause} LIMIT {cap}) t"
    )
}

/// Runs one `FIND`. `limit` is the cap applied when the filter carries no
/// trailing `LIMIT n`; a trailing one wins and is validated here too, so a
/// direct caller cannot bypass the ceiling.
pub fn execute_find(
    conn: &mut diesel::PgConnection,
    table_str: &str,
    filter_str: &str,
    limit: i64,
) -> Result<Value, String> {
    let (filter_str, requested) = row_limit::split_trailing_limit(filter_str)
        .map_err(|e| e.message())?;
    let limit = match requested {
        Some(requested) => requested,
        None => row_limit::validate(limit).map_err(|e| e.message())?,
    };

    trace!("Starting execute_find with table: {table_str}, filter: {filter_str}, limit: {limit}");

    let safe_table = sanitize_identifier(table_str);

    let (where_clause, params) = utils::parse_filter(filter_str).map_err(|e| e.to_string())?;

    // The cap travels as a bound integer; only its placeholder is formatted in.
    let query = find_sql(&safe_table, &where_clause, !params.is_empty());

    let raw_results: Vec<JsonRow> = if params.is_empty() {
        diesel::sql_query(&query)
            .bind::<BigInt, _>(limit)
            .load(conn)
            .map_err(|e| {
                log::error!("SQL execution error: {e}");
                e.to_string()
            })?
    } else {
        diesel::sql_query(&query)
            .bind::<Text, _>(&params[0])
            .bind::<BigInt, _>(limit)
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
    let results = row_limit::cap_rows(results, limit);

    Ok(json!({
        "command": "find",
        "table": table_str,
        "filter": filter_str,
        "limit": limit,
        "results": results,
        "count": results.len()
    }))
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod find_tests;
#[cfg(test)]
#[path = "find_limit_tests.rs"]
mod find_limit_tests;
