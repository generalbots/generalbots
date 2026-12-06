//! Channel credentials for the messaging gateway (#3094, #3103).
//!
//! Every credential a channel needs lives in the bot's Vault entry —
//! `secret/gbo/{org}/{branch}/{bot}` — under the exact key the adapter reads
//! (`telegram-bot-token`, `slack-bot-token`, …), and is read through
//! `ConfigManager`, which is Vault-first for sensitive keys and never falls
//! back to a value in the repository. This module only names the fields: it
//! logs a field *name* when a read fails and never a value, and a failure to
//! read is always a `None` rather than an error carrying the response body.
//!
//! A channel crate that keeps its own Vault sub-entry (the WhatsApp module
//! reads `{bot}/whatsapp`) still declares its configuration keys here, because
//! the matrix answers "is this channel configured?" with the same keys the
//! adapter falls back to.

use botcore::config::ConfigManager;
use botcore::shared::utils::DbPool;
use uuid::Uuid;

/// Path of a channel secret inside the KV mount: the bot's own entry.
pub const VAULT_PATH_PATTERN: &str = "secret/gbo/{org}/{branch}/{bot}";

/// Vault-first reader for one bot's channel credentials.
pub struct ChannelCredentialReader {
    manager: ConfigManager,
}

impl ChannelCredentialReader {
    /// A reader bound to the shared bot pool.
    pub fn new(pool: DbPool) -> Self {
        Self {
            manager: ConfigManager::new(pool),
        }
    }

    /// Reads one field, or `None` when Vault and the bot configuration hold no
    /// value for it.
    pub fn read(&self, bot_id: &Uuid, field: &str) -> Option<String> {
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
