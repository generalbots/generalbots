//! Channel credentials for the messaging gateway (#3094, #3103).
//!
//! A channel credential has one owner and one source. The provider keys the
//! Integrations app owns (#3235 — `telegram-bot-token`, `whatsapp-api-key`,
//! `teams-app-password`, …) resolve from the bot's active
//! `integration_connections` row: secrets live in that connection's Vault
//! entry, the non-secret ids in the connection `configuration` object, and
//! `bot_configuration` / the environment are never consulted. Every other
//! credential keeps the `ConfigManager` path, which is Vault-first and never
//! falls back to a value in the repository. This module only names the fields:
//! it logs a field *name* when a read fails and never a value, and a failure to
//! read is always a `None` rather than an error carrying the response body.
//!
//! A channel crate that keeps its own Vault sub-entry still declares its
//! configuration keys here, because the matrix answers "is this channel
//! configured?" with the same keys the adapter falls back to.

use botcore::config::ConfigManager;
use botcore::shared::utils::DbPool;
use uuid::Uuid;

/// Path of a channel secret inside the KV mount: the bot's own entry.
pub const VAULT_PATH_PATTERN: &str = "secret/gbo/{org}/{branch}/{bot}";

/// Where a channel adapter reads one credential field.
///
/// The trait exists so a transport can be proven without Vault: the production
/// reader below resolves the bot's Vault entry, and a test substitutes its own
/// source to assert the exact request a provider receives (#3094). Nothing else
/// in the gateway knows which implementation it has.
pub trait CredentialSource: Send + Sync + std::fmt::Debug {
    /// The value of `field` for `bot_id`, or `None` when it is unset.
    fn read(&self, bot_id: &Uuid, field: &str) -> Option<String>;
}

/// Vault-first reader for one bot's channel credentials.
pub struct ChannelCredentialReader {
    manager: ConfigManager,
    pool: DbPool,
}

impl std::fmt::Debug for ChannelCredentialReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The reader holds a live configuration handle; its field names are
        // public, the values behind them are not, so printing the type is all
        // a log line may carry.
        f.write_str("ChannelCredentialReader")
    }
}

impl CredentialSource for ChannelCredentialReader {
    fn read(&self, bot_id: &Uuid, field: &str) -> Option<String> {
        ChannelCredentialReader::read(self, bot_id, field)
    }
}

impl ChannelCredentialReader {
    /// A reader bound to the shared bot pool.
    pub fn new(pool: DbPool) -> Self {
        Self {
            manager: ConfigManager::new(pool.clone()),
            pool,
        }
    }

    /// Reads one field, or `None` when the Integrations connection and the bot
    /// configuration hold no value for it.
    ///
    /// A provider key the Integrations app owns (#3235 — `telegram-bot-token`,
    /// `whatsapp-api-key`, `teams-app-password`, …) is read from the bot's
    /// active connection record only: the matrix must answer "connected" from
    /// the same source the adapter sends with.
    pub fn read(&self, bot_id: &Uuid, field: &str) -> Option<String> {
        if botintegrations::runtime_credentials::is_provider_credential(field) {
            return botintegrations::runtime_credentials::read_legacy_key(
                &self.pool, bot_id, field,
            );
        }
        match self.manager.get_config(bot_id, field, None) {
            Ok(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            }
            Err(error) => {
                botlog::safe_warn!("gateway: credential '{field}' could not be read: {error}");
                None
            }
        }
    }

    /// The declared fields Vault does not hold, in declaration order.
    pub fn missing_fields(&self, bot_id: &Uuid, fields: &[&'static str]) -> Vec<String> {
        fields
            .iter()
            .filter(|field| self.read(bot_id, field).is_none())
            .map(|field| (*field).to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published pattern tells an operator where to write a credential
    /// without the source having to know any tenant id.
    #[test]
    fn the_published_pattern_documents_the_org_and_the_bot() {
        assert_eq!(VAULT_PATH_PATTERN, "secret/gbo/{org}/{branch}/{bot}");
    }
}
