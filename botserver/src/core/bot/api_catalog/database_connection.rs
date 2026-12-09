//! #1425 — external database connections (conn-*) provisioned from chat.
//!
//! The keys ride the `ConfigManager` (sensitive `Password` → Vault per-bot
//! path, the rest → bot_configuration), so the TABLE keyword authenticates the
//! connection and no secret lands in config.csv.
//!
//! Split out of `execute_command.rs`, which was already past the 450-line limit
//! when #3228 added its authoring arm: this is one self-contained write, not a
//! routing decision.

use super::*;

/// The catalogue name answered here.
pub(super) fn handles(name: &str) -> bool {
    name == "database.connections.create"
}

/// A trimmed textual parameter; an empty value counts as absent.
fn text(obj: &serde_json::Map<String, Value>, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// Stores the connection fields, refusing a name the keyword could not address.
pub(super) async fn execute(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    obj: &serde_json::Map<String, Value>,
) -> Result<Value, String> {
    let conn_name = text(obj, "name");
    if conn_name.is_empty() {
        return Err("params.name is required".to_string());
    }
    if !conn_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("params.name must be alphanumeric (dashes/underscores allowed)".to_string());
    }
    let server = text(obj, "server");
    if server.is_empty() {
        return Err("params.server is required".to_string());
    }
    let database = text(obj, "database");
    if database.is_empty() {
        return Err("params.database is required".to_string());
    }
    let driver = match text(obj, "driver") {
        value if value.is_empty() => "postgres".to_string(),
        value => value,
    };
    let prefix = format!("conn-{bot_uuid}-{conn_name}-");
    let config_manager = botcore::config::ConfigManager::new(state.conn.clone());
    let entries: Vec<(&str, String)> = vec![
        ("Server", server),
        ("Name", database),
        ("Username", text(obj, "username")),
        ("Password", text(obj, "password")),
        ("Port", text(obj, "port")),
        ("Driver", driver),
    ];
    let mut stored = 0usize;
    for (field, value) in entries {
        if value.is_empty() {
            continue;
        }
        config_manager
            .set_config_with_branch(&bot_uuid, &format!("{prefix}{field}"), &value, None)
            .map_err(|e| format!("persist conn-{conn_name}-{field}: {e}"))?;
        stored += 1;
    }
    Ok(serde_json::json!({
        "success": true,
        "connection": conn_name,
        "stored_fields": stored,
        "note": "the password is stored in the per-bot Vault path (sensitive key); config.csv is never used for secrets",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_connection_command_is_answered_here() {
        assert!(handles("database.connections.create"));
        assert!(!handles("database.tables.list"));
        assert!(!handles("database.connections"));
    }

    /// A connection name reaches a `conn-*` config key, so it must be a plain
    /// identifier: a dot or a space would make the key unreadable.
    #[test]
    fn an_empty_value_counts_as_absent() {
        let mut obj = serde_json::Map::new();
        obj.insert("name".to_string(), json!("   "));
        assert!(text(&obj, "name").is_empty());
        obj.insert("name".to_string(), json!(" billing-prod "));
        assert_eq!(text(&obj, "name"), "billing-prod");
    }
}
