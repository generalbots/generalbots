//! #3154 — where the directory group → GB role map is read from.
//!
//! The map itself (roles, resolution, the "unmapped grants nothing" rule) lives
//! in [`crate::rbac_mapping`]. This module only answers "which rows belong to
//! it": the settings store — `bot_configuration(config_key, config_value)`,
//! table shape `botschema/src/core.rs:327` — the same store the Settings screen
//! writes and the Attendant switches read
//! (`botserver/crates/botattendance/src/llm_assist_config.rs:247`).
//!
//! It is deliberately **not** the environment: the environment is not a
//! settings store (#3241) and `scripts/env_allowlist.py --check` refuses a new
//! name. The deployment's groups are a code table
//! ([`crate::rbac_mapping::BUILTIN_ADMIN_GROUPS`]) that an operator adds to with
//! rows of the form:
//!
//! ```text
//! config_key   = directory-group-role.<group name>
//! config_value = admin | user
//! ```
//!
//! A read failure returns the code table (never an empty map) and logs one
//! typed line, so an unreachable settings store cannot strip every
//! administrator of the role.

use uuid::Uuid;

use crate::rbac_mapping::GroupRoleMap;
use crate::DbPool;

/// Settings-store key prefix for one mapped group.
pub const SETTINGS_KEY_PREFIX: &str = "directory-group-role.";

/// The settings key for one group name.
pub fn settings_key(group: &str) -> String {
    format!("{SETTINGS_KEY_PREFIX}{}", group.trim())
}

impl GroupRoleMap {
    /// Builds the map from settings-store rows (`config_key`, `config_value`).
    ///
    /// Only `directory-group-role.<group>` rows are considered; every other row
    /// of the bot's configuration is ignored, so this can be handed the whole
    /// settings map without leaking unrelated keys into a role decision. A row
    /// whose value is not a known role is dropped (a typo grants nothing).
    pub fn from_settings_rows<I>(rows: I) -> Self
    where
        I: IntoIterator<Item = (String, String)>,
    {
        let pairs = rows.into_iter().filter_map(|(key, value)| {
            let group = key.trim().strip_prefix(SETTINGS_KEY_PREFIX)?;
            let group = group.trim();
            if group.is_empty() {
                return None;
            }
            Some((group.to_string(), value))
        });
        Self::from_pairs(pairs)
    }

    /// The map for one bot's settings store, merged over the code table.
    ///
    /// A read failure is logged with the database's own message and the code
    /// table is returned: fail closed on *access*, never on *administration*.
    pub fn load_from_settings(pool: &DbPool, bot_id: Uuid) -> Self {
        match read_settings_rows(pool, bot_id) {
            Ok(rows) => Self::from_settings_rows(rows).with_defaults(),
            Err(error) => {
                log::warn!(
                    "directory group role map: settings read failed for bot {bot_id}, \
                     using the code table: {error}"
                );
                Self::builtin()
            }
        }
    }

    /// The map of **this deployment**: the settings rows of its default bot,
    /// merged over the code table.
    pub fn deployment_map(pool: &DbPool) -> Self {
        match deployment_bot_id(pool) {
            Some(bot_id) => Self::load_from_settings(pool, bot_id),
            None => Self::builtin(),
        }
    }
}

/// Reads the `directory-group-role.*` rows of one bot's settings store.
///
/// Same query shape as the Attendant switch reader
/// (`botserver/crates/botattendance/src/llm_assist_config.rs:247`), narrowed to
/// the keys this module owns and ordered so the newest write wins.
fn read_settings_rows(pool: &DbPool, bot_id: Uuid) -> Result<Vec<(String, String)>, String> {
    use diesel::prelude::*;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct SettingsRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        config_key: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        config_value: String,
    }

    let mut conn = pool.get().map_err(|e| format!("pool: {e}"))?;
    let rows = diesel::sql_query(
        "SELECT c.config_key, c.config_value FROM bot_configuration c \
         WHERE c.bot_id = $1 AND c.config_key LIKE 'directory-group-role.%' \
         ORDER BY c.updated_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .load::<SettingsRow>(&mut conn)
    .map_err(|e| format!("settings query for bot {bot_id}: {e}"))?;
    Ok(rows
        .into_iter()
        .map(|row| (row.config_key, row.config_value))
        .collect())
}

/// The deployment's anchor bot: the default one when the schema says so, else
/// the oldest. `None` only when the database has no bot at all.
fn deployment_bot_id(pool: &DbPool) -> Option<Uuid> {
    use diesel::prelude::*;
    use diesel::OptionalExtension;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }

    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("directory group role map: bot lookup skipped, pool: {error}");
            return None;
        }
    };
    match diesel::sql_query(
        "SELECT id FROM bots \
         ORDER BY (COALESCE(is_default_for_branch, FALSE) OR COALESCE(is_default, FALSE)) DESC, \
                  created_at ASC \
         LIMIT 1",
    )
    .get_result::<BotRow>(&mut conn)
    .optional()
    {
        Ok(row) => row.map(|row| row.id),
        Err(error) => {
            log::warn!("directory group role map: bot lookup failed: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rbac_mapping::GbRole;

    #[test]
    fn settings_rows_are_filtered_by_prefix_and_parsed() {
        let map = GroupRoleMap::from_settings_rows([
            (
                "directory-group-role.gb-platform-admins".to_string(),
                "admin".to_string(),
            ),
            (
                "directory-group-role.gb-staff".to_string(),
                "user".to_string(),
            ),
            // An unrelated settings row must never become a role.
            ("attendant-llm-tips".to_string(), "true".to_string()),
            ("directory-group-role.".to_string(), "admin".to_string()),
        ]);
        assert_eq!(map.len(), 2);
        assert_eq!(map.role_for("gb-platform-admins"), Some(GbRole::Admin));
        assert_eq!(map.role_for("gb-staff"), Some(GbRole::User));
        assert_eq!(map.role_for("attendant-llm-tips"), None);
    }

    #[test]
    fn the_settings_key_is_the_one_the_settings_screen_writes() {
        assert_eq!(
            settings_key(" gb-platform-admins "),
            "directory-group-role.gb-platform-admins"
        );
        let key = settings_key("gb-staff");
        let map = GroupRoleMap::from_settings_rows([(key, "user".to_string())]);
        assert_eq!(map.role_for("gb-staff"), Some(GbRole::User));
    }

    #[test]
    fn settings_merge_over_the_code_table_without_demoting_it() {
        let map = GroupRoleMap::from_settings_rows([(
            "directory-group-role.gb-staff".to_string(),
            "user".to_string(),
        )])
        .with_defaults();
        assert_eq!(map.role_for("gb-staff"), Some(GbRole::User));
        assert!(
            map.resolve(["admin"]).admin,
            "a settings row must not remove the code default administrator group"
        );
        assert!(!map.resolve(["gb-staff"]).admin, "user stays user");
    }

    #[test]
    fn an_unknown_role_value_in_a_settings_row_grants_nothing() {
        let map = GroupRoleMap::from_settings_rows([(
            "directory-group-role.gb-typo".to_string(),
            "superuser".to_string(),
        )])
        .with_defaults();
        assert_eq!(map.role_for("gb-typo"), None);
        assert!(!map.resolve(["gb-typo"]).user, "a typo grants no role");
    }
}
