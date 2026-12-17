use super::VibeToolCall;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MAX_REDUNDANT_TURNS: u8 = 3;

#[derive(Default)]
pub(super) struct ReadProgress {
    seen: HashSet<[u8; 32]>,
    redundant_turns: u8,
}

impl ReadProgress {
    /// Detect repeated results without caching reads. The same path can be
    /// edited outside the run at any time, so each read still reaches storage.
    pub(super) fn stalled(&mut self, calls: &[VibeToolCall]) -> bool {
        if calls.is_empty() {
            self.redundant_turns = 0;
            return false;
        }
        let mut changed = false;
        for call in calls {
            if !matches!(call.tool_name.as_str(), "file/list" | "file/read" | "file/exists") {
                // Any other tool may change project state. A future read-back
                // starts a fresh baseline even after a partly failed write.
                self.seen.clear();
                self.redundant_turns = 0;
                return false;
            }
            if !call.handler_succeeded() {
                self.redundant_turns = 0;
                return false;
            }
            let Some(result) = call.result.as_ref() else {
                self.redundant_turns = 0;
                return false;
            };
            let mut digest = Sha256::new();
            digest.update(call.tool_name.as_bytes());
            digest.update([0]);
            digest.update(call.arguments.to_string().as_bytes());
            digest.update([0]);
            digest.update(result.data.to_string().as_bytes());
            changed |= self.seen.insert(digest.finalize().into());
        }
        self.redundant_turns = if changed { 0 } else { self.redundant_turns.saturating_add(1) };
        self.redundant_turns >= MAX_REDUNDANT_TURNS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::VibeToolResult;
    use serde_json::json;
    use uuid::Uuid;

    fn call(name: &str, result: serde_json::Value) -> VibeToolCall {
        let mut call = VibeToolCall::new(Uuid::nil(), name.to_string(), json!({"path":"site"}), false);
        call.result = Some(VibeToolResult { success: true, data: result, error: None, latency_ms: 2 });
        call
    }

    #[test]
    fn repeated_listing_stops_but_external_changes_reset_progress() {
        let listing = [call("file/list", json!(["index.html"]))];
        let changed = [call("file/list", json!(["index.html", "style.css"]))];
        let mut progress = ReadProgress::default();
        assert!(!progress.stalled(&listing));
        assert!(!progress.stalled(&listing));
        assert!(!progress.stalled(&listing));
        assert!(!progress.stalled(&changed));
        assert!(!progress.stalled(&changed));
        assert!(!progress.stalled(&changed));
        assert!(progress.stalled(&changed));
        assert!(!progress.stalled(&[call("file/write", json!({"written":true}))]));
        assert!(!progress.stalled(&changed));
    }
}
