//! Pure naming helpers for tenant databases.
//!
//! Split from `bot_database.rs` (#3281) so the budget-aware pool factory stays
//! readable; nothing here touches a connection.

use super::BotDatabaseManager;

impl BotDatabaseManager {
    /// Extract base URL without database name
    /// Converts "postgres://user:pass@host:port/dbname" to "postgres://user:pass@host:port"
    pub(super) fn extract_base_url(database_url: &str) -> String {
        if let Some(last_slash_pos) = database_url.rfind('/') {
            // Check if there's a query string
            let db_part = &database_url[last_slash_pos..];
            if let Some(query_pos) = db_part.find('?') {
                // Keep query string, just remove db name
                format!(
                    "{}{}",
                    &database_url[..last_slash_pos],
                    &db_part[query_pos..]
                )
            } else {
                database_url[..last_slash_pos].to_string()
            }
        } else {
            database_url.to_string()
        }
    }

    /// Generate a database name for a bot: bot_{branch_slug}_{bot_name}
    /// #1386 — the `_dev` suffix is reserved for Vibe dev-twin databases:
    /// a bot named `{bot}-dev` (the twin) naturally resolves to
    /// `bot_{branch}_{bot}_dev`, never colliding with the production bot.
    pub fn generate_database_name(branch_slug: &str, bot_name: &str) -> String {
        let clean = |s: &str| -> String {
            s.replace(['-', ' '], "_")
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_')
                .collect::<String>()
        };
        format!("bot_{}_{}", clean(branch_slug), clean(bot_name))
    }

    /// #1386 — true when a bot name is reserved for the Vibe dev-twin
    /// convention (`{bot}-dev`). Manually created bots must not take these
    /// names, or the twin's per-environment database isolation breaks.
    pub fn is_reserved_dev_bot_name(bot_name: &str) -> bool {
        bot_name.ends_with("-dev") || bot_name == "dev"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_base_url() {
        assert_eq!(
            BotDatabaseManager::extract_base_url("postgres://user:pass@localhost:5432/mydb"),
            "postgres://user:pass@localhost:5432"
        );

        assert_eq!(
            BotDatabaseManager::extract_base_url(
                "postgres://user:pass@localhost:5432/mydb?sslmode=require"
            ),
            "postgres://user:pass@localhost:5432?sslmode=require"
        );

        assert_eq!(
            BotDatabaseManager::extract_base_url("postgres://user:pass@localhost/mydb"),
            "postgres://user:pass@localhost"
        );
    }

    #[test]
    fn test_generate_database_name() {
        assert_eq!(
            BotDatabaseManager::generate_database_name("default", "my-bot"),
            "bot_default_my_bot"
        );
        assert_eq!(
            BotDatabaseManager::generate_database_name("branch1", "My Bot 2"),
            "bot_branch1_my_bot_2"
        );

        assert_eq!(
            BotDatabaseManager::generate_database_name("prod", "test@bot!"),
            "bot_prod_testbot"
        );
    }

    #[test]
    fn test_reserved_dev_bot_names() {
        assert!(BotDatabaseManager::is_reserved_dev_bot_name("mybot-dev"));
        assert!(BotDatabaseManager::is_reserved_dev_bot_name("dev"));
        assert!(!BotDatabaseManager::is_reserved_dev_bot_name("developer"));
        assert!(!BotDatabaseManager::is_reserved_dev_bot_name("mybot"));
        // Twin naming convention: `{bot}-dev` produces `{bot}_dev` in the DB name.
        assert_eq!(
            BotDatabaseManager::generate_database_name("default", "mybot-dev"),
            "bot_default_mybot_dev"
        );
    }
}
