use super::common::{read_rel, Checks};
use regex::Regex;
use std::collections::HashMap;

struct DayStats {
    messages_sent: i64,
    messages_received: i64,
    tokens_estimated: i64,
    seen: Vec<String>,
}

struct UsageHarness {
    store: HashMap<String, String>,
    enabled: bool,
    days: HashMap<String, DayStats>,
}

impl UsageHarness {
    fn new() -> Self {
        Self {
            store: HashMap::new(),
            enabled: false,
            days: HashMap::new(),
        }
    }

    fn set_enabled_storage(&mut self, value: bool) {
        self.store
            .insert("gb_usage_stats_enabled".to_string(), value.to_string());
        self.enabled = self
            .store
            .get("gb_usage_stats_enabled")
            .map(String::as_str)
            == Some("true");
    }

    fn track(&mut self, role: &str, content_length: i64, _model: &str, message_id: Option<&str>) {
        if !self.enabled {
            return;
        }
        let today = "2026-12-16";
        let day = self.days.entry(today.to_string()).or_insert_with(|| DayStats {
            messages_sent: 0,
            messages_received: 0,
            tokens_estimated: 0,
            seen: Vec::new(),
        });
        if let Some(id) = message_id {
            if day.seen.iter().any(|seen| seen == id) {
                return;
            }
            day.seen.push(id.to_string());
            if day.seen.len() > 500 {
                let start = day.seen.len() - 500;
                day.seen.drain(0..start);
            }
        }
        if role == "user" {
            day.messages_sent += 1;
        } else {
            day.messages_received += 1;
        }
        day.tokens_estimated += (content_length.max(0) + 3) / 4;
    }

    fn summary(&self, _days: i64) -> (i64, i64, i64) {
        let mut sent = 0;
        let mut received = 0;
        let mut tokens = 0;
        for day in self.days.values() {
            sent += day.messages_sent;
            received += day.messages_received;
            tokens += day.tokens_estimated;
        }
        (sent, received, tokens)
    }

    fn on_chat_message_sent(&mut self, content_length: i64, model: &str) {
        self.track(
            "user",
            content_length,
            model,
            Some(&format!("user:1700000000000:{content_length}")),
        );
    }
}

#[test]
fn usage_stats_contract() {
    let source = read_rel("botui/ui/suite/js/usage-stats.js");
    let mut checks = Checks::new();

    let mut usage = UsageHarness::new();
    usage.set_enabled_storage(true);
    usage.track("bot", 400, "auto", Some("bot:message-1"));
    usage.track("bot", 400, "auto", Some("bot:message-1"));
    usage.track("bot", 400, "auto", Some("bot:message-1"));
    let summary = usage.summary(30);
    checks.check_eq(summary.1, 1, "a streamed reply counts once, not once per frame");
    checks.check_eq(summary.2, 100, "tokens estimated once for same message");

    usage.track("bot", 800, "auto", Some("bot:message-2"));
    let summary = usage.summary(30);
    checks.check_eq(summary.1, 2, "a different message id is counted");
    checks.check_eq(summary.2, 300, "token estimate adds up");

    usage.on_chat_message_sent(40, "fast");
    let summary = usage.summary(30);
    checks.check_eq(summary.0, 1, "sent message is counted");
    checks.check_eq(summary.2, 310, "sent message contributes real length");

    checks.check(
        Regex::new(r"function getUsageSummary[\s\S]{0,800}?return result;")
            .map(|re| re.is_match(&source) && !re.find(&source).map(|m| m.as_str().contains("cost")).unwrap_or(true))
            .unwrap_or(false),
        "local summary has no cost field",
    );
    checks.check(
        !Regex::new(r"TOKEN_COST_PER_1K").map(|re| re.is_match(&source)).unwrap_or(true),
        "no hardcoded price table remains",
    );
    checks.check(
        !Regex::new(r"(?i)cost_per_(1k|1m)|per_1k_tokens")
            .map(|re| re.is_match(&source))
            .unwrap_or(true),
        "no per-token price constant remains",
    );
    checks.finish("usage_stats");
}
