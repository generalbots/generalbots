use super::super::support::regex;
use super::{describe, is_clean_detail, state_for, text_of};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct GuardedTranslator {
    pub(super) catalog: BTreeMap<String, String>,
    pub(super) guarded: bool,
    pub(super) original_id: u64,
}

impl GuardedTranslator {
    pub(super) fn raw(catalog: &[(&str, &str)]) -> Self {
        Self {
            catalog: catalog
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
            guarded: false,
            original_id: 7,
        }
    }

    pub(super) fn guard(&self) -> Self {
        Self {
            catalog: self.catalog.clone(),
            guarded: true,
            original_id: self.original_id,
        }
    }

    pub(super) fn call(&self, key: &str, fallback: &str) -> String {
        let mapped = match key {
            "error-email-send-failed" => Some("auto"),
            "mail-ui-auth-failed" => Some("auth_expired"),
            "mail-ui-no-account" | "mail-ui-not-configured" => Some("missing_sender"),
            "mail-ui-oauth-not-connected" => Some("auth_expired"),
            "mail-ui-unreachable" => Some("server_unreachable"),
            _ => None,
        };
        let original = self
            .catalog
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_string());
        match mapped {
            None => original,
            Some("auto") => describe("unknown").message,
            Some(code) => state_for(code).message,
        }
    }

    pub(super) fn call_with_cause(&self, key: &str, fallback: &str, cause: &str) -> String {
        if key != "error-email-send-failed" {
            return self.call(key, fallback);
        }
        let failure = describe(cause);
        if failure.code == "unknown" {
            let safe = is_clean_detail(cause);
            if !safe.is_empty() {
                return safe;
            }
        }
        failure.message
    }
}

pub(super) fn guarded_notification(message: &str, kind: &str) -> (String, String) {
    let capture =
        regex(r"(?i)^(Add account error|Sign-in error)\s*:\s*(.*)$").captures(message);
    match capture {
        Some(caps) => {
            let detail = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let state = describe(detail);
            let next_kind = if kind.is_empty() { "error" } else { kind };
            (text_of(&state), next_kind.to_string())
        }
        None => (message.to_string(), kind.to_string()),
    }
}
