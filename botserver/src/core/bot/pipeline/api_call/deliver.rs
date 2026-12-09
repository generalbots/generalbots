//! Delivery of one api-call answer: the transport and the citation chips.
//!
//! Split out of `handle.rs` to keep that dispatcher under the 450-line limit
//! (it landed at 495 when #3228 added the composed-answer marker append).

use super::super::types::SessionIdentity;

/// Delivers one reply and records it in the transcript. Both sides are
/// best-effort: a transport or storage failure is logged, not surfaced to the
/// user, so a lost notification never hides the command result.
pub(super) async fn deliver_and_save(
    identity: &SessionIdentity<'_>,
    resp: &botlib::models::BotResponse,
    context: &str,
) {
    // #3182 — the answer may echo a turn token (`⟦email:1⟧`); the person
    // typed that address, so show it to them. The transcript keeps the token:
    // history is replayed to the provider, and an address must never travel
    // there again.
    let mut delivered = resp.clone();
    delivered.content =
        crate::core::bot::pipeline::turn_emails::resolve_text(identity.session_id, &resp.content);
    if let Err(e) = identity.sink.send_bot_response(&delivered).await {
        log::warn!("api_call: {context} reply not delivered: {e}");
    }
    let sm = identity.state.session_manager.clone();
    if let Err(e) = sm.save_message(identity.session_id, identity.user_id, 2, &resp.content, 2) {
        log::warn!("api_call: {context} reply not saved: {e}");
    }
}

/// Turns `web.search` hits into citation chips for the answer.
pub(super) fn search_citations(result: &serde_json::Value) -> Vec<serde_json::Value> {
    let results = match result.get("results").and_then(|v| v.as_array()) {
        Some(results) => results,
        None => return Vec::new(),
    };
    let mut citations = Vec::new();
    for r in results {
        let title = r
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let url = r
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if url.is_empty() {
            continue;
        }
        let host = url
            .split("://")
            .nth(1)
            .unwrap_or(&url)
            .split('/')
            .next()
            .unwrap_or(&url)
            .trim_start_matches("www.")
            .to_string();
        citations.push(serde_json::json!({ "title": title, "url": url, "host": host }));
    }
    citations
}
