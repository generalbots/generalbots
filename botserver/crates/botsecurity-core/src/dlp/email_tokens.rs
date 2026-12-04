//! #3182 — e-mail addresses become stable tokens on the way to the model and
//! turn back into the real address inside a tool argument.
//!
//! The shared DLP gate keeps addresses out of the provider request. Masking
//! them as `[EMAIL REDACTED]` also removed the one value a mail tool needs, so
//! "send an e-mail to name@domain" could never be executed: the model had no
//! address to pass and asking the person again produced the same mask.
//!
//! The replacement is now a stable, opaque token (`⟦email:1⟧`, `⟦email:2⟧`,
//! …) that the model can copy verbatim into a tool argument. The mapping
//! token → address lives only in memory, only for the turn (see
//! `pipeline::turn_emails` in botserver), and is applied at execution time,
//! inside the process — never in a prompt and never in a log line.
//!
//! Why a token and not an address hidden inside the token (base64/ROT): the
//! provider receives the payload, so an encoded address is still the address.

use super::*;

/// Opening delimiter of an address token.
///
/// The token deliberately avoids the `[[…]]` shape: the prompt-injection
/// detector flags `\[\[.*\]\]` as a recursive injection (High), and with the
/// default `block_on_injection: true` the turn carrying the token would be
/// blocked outright. These mathematical white brackets are plain text to every
/// guard, are not markdown, and models reproduce them verbatim.
pub const EMAIL_TOKEN_OPEN: &str = "⟦email:";
/// Closing delimiter of an address token.
pub const EMAIL_TOKEN_CLOSE: &str = "⟧";

/// The addresses of one turn, in token order. Memory only: nothing here is
/// serialized to the database or written to a log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmailTokenMap {
    /// `(token, address)` pairs; the token is `⟦email:N⟧` with `N` starting
    /// at 1 and the address is the exact text the person wrote.
    entries: Vec<(String, String)>,
}

impl EmailTokenMap {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The token for `address`, minting the next one when the address is new.
    /// The same address always receives the same token, so a message that
    /// repeats an address does not create a second placeholder.
    pub fn token_for(&mut self, address: &str) -> String {
        if let Some((token, _)) = self.entries.iter().find(|(_, known)| known == address) {
            return token.clone();
        }
        let token = format!(
            "{EMAIL_TOKEN_OPEN}{}{EMAIL_TOKEN_CLOSE}",
            self.entries.len() + 1
        );
        self.entries.push((token.clone(), address.to_string()));
        token
    }

    /// The address behind a token, when the token belongs to this turn.
    pub fn lookup(&self, token: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(known, _)| known == token)
            .map(|(_, address)| address.as_str())
    }

    /// Replaces every *known* token in `text` with its address. An unknown
    /// token (a placeholder from an earlier turn, or text the person typed) is
    /// left exactly as it is, so nothing is invented.
    pub fn resolve(&self, text: &str) -> String {
        if self.entries.is_empty() || !text.contains(EMAIL_TOKEN_OPEN) {
            return text.to_string();
        }
        let mut resolved = text.to_string();
        for (token, address) in &self.entries {
            if resolved.contains(token.as_str()) {
                resolved = resolved.replace(token.as_str(), address);
            }
        }
        resolved
    }

    /// Applies [`Self::resolve`] to every string inside a JSON value, in place.
    /// Tool arguments and UI plan steps arrive in this shape.
    pub fn resolve_json(&self, value: &mut serde_json::Value) {
        match value {
            serde_json::Value::String(text) => {
                let resolved = self.resolve(text);
                if resolved != *text {
                    *text = resolved;
                }
            }
            serde_json::Value::Array(items) => {
                for item in items.iter_mut() {
                    self.resolve_json(item);
                }
            }
            serde_json::Value::Object(map) => {
                for item in map.values_mut() {
                    self.resolve_json(item);
                }
            }
            serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => {
            }
        }
    }
}

impl DlpManager {
    /// Rebuilds `content` replacing every e-mail address with its token and
    /// every other sensitive match with its `[X REDACTED]` label. Returns the
    /// safe text plus the map the turn needs to resolve the tokens again.
    pub fn tokenize_emails(&self, content: &str, matches: &[DlpMatch]) -> (String, EmailTokenMap) {
        // With redaction switched off the operator asked for the literal text,
        // exactly as `redact_text` returns it.
        if !self.config.redact_sensitive_data || matches.is_empty() {
            return (content.to_string(), EmailTokenMap::default());
        }
        let mut tokens = EmailTokenMap::default();
        let text = Self::redact_with(content, matches, |dlp_match| {
            if dlp_match.data_type == SensitiveDataType::Email {
                tokens.token_for(&dlp_match.matched_text)
            } else {
                dlp_match.data_type.redaction_pattern().to_string()
            }
        });
        (text, tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn two_addresses_become_two_tokens_and_no_address_survives() {
        let Ok(manager) = DlpManager::with_defaults() else {
            return;
        };
        let text = "send it to alice@example.com and copy bob@example.org please";
        let scan = manager.scan_direction(text, ScanDirection::Inbound).await;
        let (safe, tokens) = manager.tokenize_emails(text, &scan.matches);

        assert_eq!(tokens.len(), 2);
        assert!(!safe.contains("alice@example.com"));
        assert!(!safe.contains("bob@example.org"));
        assert!(!safe.contains('@'));
        assert!(safe.contains("⟦email:1⟧"));
        assert!(safe.contains("⟦email:2⟧"));
        assert_eq!(tokens.lookup("⟦email:1⟧"), Some("alice@example.com"));
        assert_eq!(tokens.lookup("⟦email:2⟧"), Some("bob@example.org"));
    }

    #[tokio::test]
    async fn the_tokens_round_trip_to_the_two_real_addresses() {
        let Ok(manager) = DlpManager::with_defaults() else {
            return;
        };
        let text = "to alice@example.com cc bob@example.org";
        let scan = manager.scan_direction(text, ScanDirection::Inbound).await;
        let (safe, tokens) = manager.tokenize_emails(text, &scan.matches);

        let mut args = serde_json::json!({
            "to": "⟦email:1⟧",
            "cc": "⟦email:2⟧",
            "body": "hello",
        });
        tokens.resolve_json(&mut args);

        assert_eq!(args["to"], "alice@example.com");
        assert_eq!(args["cc"], "bob@example.org");
        // The map resolves the same token the safe text carried to the model.
        assert_eq!(tokens.resolve(&safe), text);
    }

    #[tokio::test]
    async fn an_unknown_token_is_left_untouched() {
        let Ok(manager) = DlpManager::with_defaults() else {
            return;
        };
        let text = "write to ⟦email:7⟧ and cc alice@example.com";
        let scan = manager.scan_direction(text, ScanDirection::Inbound).await;
        let (_safe, tokens) = manager.tokenize_emails(text, &scan.matches);

        assert_eq!(tokens.resolve("⟦email:7⟧"), "⟦email:7⟧");
        assert_eq!(tokens.resolve("nothing to do"), "nothing to do");
    }

    #[test]
    fn one_address_repeated_keeps_one_token() {
        let mut tokens = EmailTokenMap::default();
        let first = tokens.token_for("alice@example.com");
        let second = tokens.token_for("alice@example.com");
        assert_eq!(first, second);
        assert_eq!(tokens.len(), 1);
    }

    /// The token must survive the other inbound guard: `[[…]]` is flagged as a
    /// recursive injection by `prompt_security`, so the brackets are part of
    /// the contract, not decoration.
    #[tokio::test]
    async fn a_token_does_not_trip_the_injection_detector() {
        let Ok(manager) = DlpManager::with_defaults() else {
            return;
        };
        let text = "send it to alice@example.com";
        let scan = manager.scan_direction(text, ScanDirection::Inbound).await;
        let (safe, tokens) = manager.tokenize_emails(text, &scan.matches);
        assert_eq!(tokens.len(), 1);

        let (decision, sanitized) = crate::prompt_security::scan_inbound(&safe);
        assert!(!decision.blocked, "the token blocked the turn: {safe}");
        assert_eq!(sanitized, safe);
    }

    #[tokio::test]
    async fn other_secrets_keep_their_redaction_label() {
        let Ok(manager) = DlpManager::with_defaults() else {
            return;
        };
        let text = "card 4111111111111111 for alice@example.com";
        let scan = manager.scan_direction(text, ScanDirection::Inbound).await;
        let (safe, tokens) = manager.tokenize_emails(text, &scan.matches);

        assert!(safe.contains("[CARD REDACTED]"));
        assert!(safe.contains("⟦email:1⟧"));
        assert_eq!(tokens.len(), 1);
    }
}
