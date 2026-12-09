//! Markers a catalog command attaches to the answer the user reads (#3228).
//!
//! Two facts forced this transport: the model composes the prose (so a marker
//! written into the command's own message is rewritten away), and the client
//! (not the server) renders the card, so the payload has to survive as opaque
//! text inside the delivered answer. `consent_gate::marker_content` does the
//! same for `GB-CONSENT-REQUEST` — one marker line, base64url, appended after
//! the prose (`botserver/src/core/bot/consent_gate.rs:302`).
//!
//! The seam is a single result key: a command that answers with
//! [`KEY`] gets that value appended to whatever the answer builder produced,
//! composed or not. The composer never sees the key: it is transport for the
//! client, not content for the model, so it is removed before the result is
//! serialized into the composition prompt.

use super::*;

/// Result key carrying a marker line for the client. Never shown to the model.
pub(super) const KEY: &str = "answer_marker";

/// Appends the answer marker a command produced, once.
///
/// A command that answers without [`KEY`] keeps its answer untouched, so this
/// is safe on every path of the answer builder.
pub fn answer_with_marker(text: String, result: &Value) -> String {
    let Some(marker) = result.get(KEY).and_then(Value::as_str) else {
        return text;
    };
    let marker = marker.trim();
    if marker.is_empty() || text.contains(marker) {
        return text;
    }
    let prose = text.trim_end();
    if prose.is_empty() {
        return marker.to_string();
    }
    format!("{prose}\n{marker}")
}

/// The result as the composing model may see it: everything but the marker.
///
/// A base64 payload in the prompt invites the model to quote it, and the card
/// already owns it, so the key is dropped from the copy.
pub fn for_composer(result: &Value) -> Value {
    let mut copy = result.clone();
    if let Some(map) = copy.as_object_mut() {
        map.remove(KEY);
    }
    copy
}

/// Encodes one marker line: `prefix` plus the payload as base64url (no padding).
///
/// URL-safe because the marker travels inside a message body that the client
/// also mirrors into links and logs; the decoder in `chat-goals.js` accepts
/// both alphabets and restores the padding.
pub(super) fn marker(prefix: &str, payload: &Value) -> String {
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
    format!("{prefix}{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_without_a_marker_leaves_the_answer_untouched() {
        let result = json!({ "message": "done" });
        assert_eq!(
            answer_with_marker("Already written.".to_string(), &result),
            "Already written."
        );
    }

    #[test]
    fn the_marker_is_appended_once_on_its_own_line() {
        let result = json!({ KEY: "GB-DRAFT:abc" });
        let composed = answer_with_marker("Draft ready.\n".to_string(), &result);
        assert_eq!(composed, "Draft ready.\nGB-DRAFT:abc");
        assert_eq!(
            answer_with_marker(composed.clone(), &result),
            composed,
            "a marker already in the answer is not repeated"
        );
    }

    #[test]
    fn an_empty_answer_becomes_the_marker_alone() {
        let result = json!({ KEY: "GB-DRAFT:abc" });
        assert_eq!(
            answer_with_marker("   ".to_string(), &result),
            "GB-DRAFT:abc"
        );
    }

    /// The composer must not receive the payload: it would quote base64 at the
    /// user instead of describing the draft.
    #[test]
    fn the_composer_never_sees_the_marker() {
        let result = json!({ KEY: "GB-DRAFT:abc", "draft": { "name": "kr" } });
        let seen = for_composer(&result);
        assert!(seen.get(KEY).is_none());
        assert_eq!(seen["draft"]["name"], "kr");
        assert_eq!(
            result[KEY], "GB-DRAFT:abc",
            "the original result keeps its marker"
        );
    }

    /// The encoder is what the client decodes: URL-safe alphabet, no padding,
    /// and the payload survives the round trip byte for byte.
    #[test]
    fn the_marker_round_trips_as_base64url_without_padding() {
        let payload = json!({ "objective": "Receita › Crescer 20%", "code": "TALK \"olá\"" });
        let line = marker("GB-AUTOTASK-DRAFT:", &payload);
        let encoded = line
            .strip_prefix("GB-AUTOTASK-DRAFT:")
            .expect("the marker carries its prefix");
        assert!(!encoded.contains('+') && !encoded.contains('/'));
        assert!(!encoded.contains('='), "padding is left to the decoder");
        let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .expect("the marker is valid base64url");
        let text = String::from_utf8(decoded).expect("the payload is utf-8");
        assert_eq!(
            serde_json::from_str::<Value>(&text).expect("the payload is json"),
            payload
        );
        assert!(!line.contains('\n'), "a marker is one line");
    }
}
