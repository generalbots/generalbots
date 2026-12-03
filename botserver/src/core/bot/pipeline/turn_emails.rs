//! #3182 — the turn-scoped map behind the e-mail tokens the model sees.
//!
//! The inbound DLP gate replaces every e-mail address of the person's message
//! with a stable token (`⟦email:1⟧`) so no address ever reaches the provider
//! request. A tool that needs the address — `mail.send`, a Mail app fill step,
//! any command taking `to`/`cc`/`bcc` — receives the token, and
//! [`resolve_text`] / [`resolve_json`] turn it back into the real value inside
//! the process, at execution time.
//!
//! The map is memory only and lives for exactly one turn: [`begin`] installs it
//! and the guard it returns removes the entry on drop, which covers every early
//! return of the pipeline. Nothing is logged and nothing is written to the
//! database, so an address cannot outlive the turn that carried it.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use uuid::Uuid;

use botsecurity_core::dlp::EmailTokenMap;

/// One turn's map, tagged so a turn that ends late cannot drop a newer map of
/// the same session (and the newer turn never loses its tokens to it).
struct ActiveTurn {
    turn_id: Uuid,
    tokens: EmailTokenMap,
}

/// Token maps of the turns in flight, keyed by session.
static TURN_EMAILS: OnceLock<Mutex<HashMap<Uuid, ActiveTurn>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<Uuid, ActiveTurn>> {
    TURN_EMAILS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Locks the registry, recovering a poisoned mutex instead of panicking on a
/// path that must keep answering (AGENTS.md: no panics in production).
fn lock() -> MutexGuard<'static, HashMap<Uuid, ActiveTurn>> {
    match registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Removes this turn's map when the turn ends, however it ends.
#[must_use = "the map is removed when the guard drops; keep it alive for the turn"]
pub struct TurnEmails {
    session_id: Uuid,
    turn_id: Uuid,
}

impl Drop for TurnEmails {
    fn drop(&mut self) {
        let mut map = lock();
        if map
            .get(&self.session_id)
            .is_some_and(|turn| turn.turn_id == self.turn_id)
        {
            map.remove(&self.session_id);
        }
    }
}

/// Installs the map of the turn starting now. An empty map removes any entry
/// left behind, so a turn without addresses never resolves a stale token.
pub fn begin(session_id: Uuid, tokens: EmailTokenMap) -> TurnEmails {
    let turn_id = Uuid::new_v4();
    let mut map = lock();
    if tokens.is_empty() {
        map.remove(&session_id);
    } else {
        map.insert(session_id, ActiveTurn { turn_id, tokens });
    }
    drop(map);
    TurnEmails {
        session_id,
        turn_id,
    }
}

/// Whether this turn carries tokens (drives the prompt instruction).
pub fn has_tokens(session_id: Uuid) -> bool {
    lock()
        .get(&session_id)
        .is_some_and(|turn| !turn.tokens.is_empty())
}

/// Replaces the tokens of this turn in `text`. Without a map — or without the
/// token in it — the text is returned unchanged.
pub fn resolve_text(session_id: Uuid, text: &str) -> String {
    match lock().get(&session_id) {
        Some(turn) => turn.tokens.resolve(text),
        None => text.to_string(),
    }
}

/// Applies [`resolve_text`] to every string of a JSON value: tool arguments,
/// command params and UI plan steps all arrive in this shape.
pub fn resolve_json(session_id: Uuid, value: &mut serde_json::Value) {
    let tokens = lock().get(&session_id).map(|turn| turn.tokens.clone());
    if let Some(tokens) = tokens {
        tokens.resolve_json(value);
    }
}

/// Serializes `value` and resolves this turn's tokens in every string it holds.
/// The UI plan frame uses this so a Mail fill step reaches the browser with the
/// address the person typed instead of the placeholder.
pub fn resolve_serialized<T: serde::Serialize>(session_id: Uuid, value: &T) -> serde_json::Value {
    let mut json = match serde_json::to_value(value) {
        Ok(json) => json,
        Err(error) => {
            log::warn!("turn_emails: value could not be serialized: {error}");
            serde_json::Value::Null
        }
    };
    resolve_json(session_id, &mut json);
    json
}

/// The prompt fragment that teaches the model what a token is. Empty when the
/// turn carries none, so the prompt stays unchanged for ordinary messages.
pub fn instruction(session_id: Uuid) -> String {
    if !has_tokens(session_id) {
        return String::new();
    }
    "E-MAIL ADDRESSES: the person's message contains placeholders such as ⟦email:1⟧ \
     in place of real e-mail addresses, which are kept out of this request for privacy. \
     Each placeholder stands for an address the person already gave you in THIS message. \
     Pass the placeholder EXACTLY as written — for example \"to\": \"⟦email:1⟧\", \"cc\": \
     \"⟦email:2⟧\" — to the command or tool that needs the address (mail.send and the \
     Mail app fill steps both accept it); the platform replaces it with the real address \
     before sending. Never ask the person for that address again, never guess it, and \
     never repeat a placeholder in your answer: refer to the recipient by name or say \
     the address they gave. A placeholder from an EARLIER message is no longer valid — \
     if you need that address, ask the person to type it once more."
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_addresses() -> EmailTokenMap {
        let mut tokens = EmailTokenMap::default();
        tokens.token_for("alice@example.com");
        tokens.token_for("bob@example.org");
        tokens
    }

    #[test]
    fn a_token_resolves_inside_the_turn_and_not_after_it() {
        let session = Uuid::new_v4();
        {
            let _turn = begin(session, two_addresses());
            assert_eq!(
                resolve_text(session, "to ⟦email:1⟧"),
                "to alice@example.com"
            );
            let mut args = serde_json::json!({"to": "⟦email:1⟧", "cc": "⟦email:2⟧"});
            resolve_json(session, &mut args);
            assert_eq!(args["to"], "alice@example.com");
            assert_eq!(args["cc"], "bob@example.org");
            assert!(instruction(session).contains("⟦email:1⟧"));
            let plan = resolve_serialized(
                session,
                &serde_json::json!({"steps": [{"op": "fill", "value": "⟦email:2⟧"}]}),
            );
            assert_eq!(plan["steps"][0]["value"], "bob@example.org");
        }
        // Dropping the guard ends the turn: the address is gone with it.
        assert_eq!(resolve_text(session, "to ⟦email:1⟧"), "to ⟦email:1⟧");
        assert!(!has_tokens(session));
        assert!(instruction(session).is_empty());
    }

    #[test]
    fn an_empty_map_resolves_nothing_and_clears_a_previous_entry() {
        let session = Uuid::new_v4();
        {
            let _first = begin(session, two_addresses());
            let _second = begin(session, EmailTokenMap::default());
            assert_eq!(resolve_text(session, "⟦email:1⟧"), "⟦email:1⟧");
        }
    }

    #[test]
    fn an_unknown_token_in_a_known_turn_is_left_untouched() {
        let session = Uuid::new_v4();
        let _turn = begin(session, two_addresses());
        assert_eq!(
            resolve_text(session, "⟦email:9⟧ or ⟦email:1⟧"),
            "⟦email:9⟧ or alice@example.com"
        );
    }

    #[test]
    fn a_late_finishing_turn_does_not_drop_the_newer_map() {
        let session = Uuid::new_v4();
        let older = begin(session, two_addresses());
        let mut newer = EmailTokenMap::default();
        newer.token_for("carol@example.net");
        let _newer_turn = begin(session, newer);
        // The older turn ends after the newer one started.
        drop(older);
        assert_eq!(
            resolve_text(session, "to ⟦email:1⟧"),
            "to carol@example.net"
        );
    }
}
