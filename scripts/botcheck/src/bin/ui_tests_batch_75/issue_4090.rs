use crate::support::{count_literal, ftl_value, read, suite, Checks, LOCALES};

#[derive(Clone)]
struct QueueItem {
    id: String,
    state: String,
    deadline: String,
    hidden: bool,
    text: String,
}

#[derive(Clone)]
struct ScopeButton {
    scope: String,
    pressed: bool,
}

struct QueueModel {
    items: Vec<QueueItem>,
    scopes: Vec<ScopeButton>,
    empty_hidden: bool,
    current_scope: String,
    formatted: usize,
}

impl QueueModel {
    fn fixture() -> Self {
        Self {
            items: vec![
                QueueItem {
                    id: "late-a".to_string(),
                    state: "breached".to_string(),
                    deadline: "2026-12-15T11:59:59Z".to_string(),
                    hidden: false,
                    text: "2026-12-15 11:59:59 UTC".to_string(),
                },
                QueueItem {
                    id: "risk-a".to_string(),
                    state: "at_risk".to_string(),
                    deadline: "2026-12-15T12:00:45Z".to_string(),
                    hidden: false,
                    text: "2026-12-15 12:00:45 UTC".to_string(),
                },
                QueueItem {
                    id: "track-a".to_string(),
                    state: "on_track".to_string(),
                    deadline: "2026-12-15T16:00:01Z".to_string(),
                    hidden: false,
                    text: "2026-12-15 16:00:01 UTC".to_string(),
                },
                QueueItem {
                    id: "late-b".to_string(),
                    state: "breached".to_string(),
                    deadline: "2026-12-15T12:01:00Z".to_string(),
                    hidden: false,
                    text: "2026-12-15 12:01:00 UTC".to_string(),
                },
            ],
            scopes: vec![
                ScopeButton { scope: "all".to_string(), pressed: true },
                ScopeButton { scope: "breached".to_string(), pressed: false },
                ScopeButton { scope: "at_risk".to_string(), pressed: false },
                ScopeButton { scope: "on_track".to_string(), pressed: false },
            ],
            empty_hidden: true,
            current_scope: "all".to_string(),
            formatted: 0,
        }
    }

    fn filter(&mut self, scope: &str) {
        let current = if scope.is_empty() { "all" } else { scope };
        self.current_scope = current.to_string();
        for button in &mut self.scopes {
            button.pressed = button.scope == current;
        }
        let mut visible = false;
        for item in &mut self.items {
            item.hidden = current != "all" && item.state != current;
            if !item.hidden {
                visible = true;
            }
        }
        self.empty_hidden = visible;
    }

    fn visible_ids(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|item| !item.hidden)
            .map(|item| item.id.clone())
            .collect()
    }

    fn pressed_scopes(&self) -> Vec<String> {
        self.scopes
            .iter()
            .filter(|button| button.pressed)
            .map(|button| button.scope.clone())
            .collect()
    }

    fn format_deadlines(&mut self) {
        self.formatted += self.items.len();
        for item in &mut self.items {
            item.text = format!("formatted:{}", item.deadline);
        }
    }

    fn after_swap(&mut self) {
        self.format_deadlines();
    }

    fn locale_changed(&mut self) {
        self.format_deadlines();
    }
}

fn check_model(checks: &mut Checks) {
    let mut queue = QueueModel::fixture();
    queue.filter("breached");
    checks.check(
        queue.visible_ids().join(",") == "late-a,late-b",
        "breached keeps chronological order and hides other rows",
    );
    checks.check(queue.pressed_scopes().join(",") == "breached", "one filter is pressed");
    checks.check(queue.empty_hidden, "empty region stays hidden with rows visible");

    queue.filter("at_risk");
    checks.check(queue.visible_ids().join(",") == "risk-a", "at-risk shows only its row");
    checks.check(queue.empty_hidden, "empty region hidden for at-risk");

    queue.filter("on_track");
    checks.check(queue.visible_ids().join(",") == "track-a", "on-track shows only its row");

    queue.filter("closed");
    checks.check(queue.visible_ids().is_empty(), "unknown scope hides every row");
    checks.check(!queue.empty_hidden, "empty region appears when nothing matches");

    queue.filter("all");
    checks.check(
        queue.visible_ids().join(",") == "late-a,risk-a,track-a,late-b",
        "all restores rendered chronological order",
    );
    checks.check(queue.empty_hidden, "empty region hidden for all");

    queue.after_swap();
    checks.check(queue.formatted == queue.items.len(), "swap localises every deadline");
    let first = match queue.items.first() {
        Some(item) => item.text.clone(),
        None => String::new(),
    };
    checks.check(
        first == "formatted:2026-12-15T11:59:59Z",
        "exact deadline is passed to formatter",
    );
    queue.locale_changed();
    checks.check(
        queue.formatted == queue.items.len() * 2,
        "localeChanged re-formats exposed deadlines",
    );
}

fn check_sources(checks: &mut Checks) {
    let queue_js = suite("tickets/tickets-queue.js");
    checks.contains(&queue_js, "filter: applyFilter", "queue exposes filter");
    checks.contains(&queue_js, "refresh: window.refreshSlaQueue", "queue exposes refresh");
    checks.contains(&queue_js, "function applyFilter(", "applyFilter is defined");
    checks.contains(&queue_js, "function formatDeadlines(", "formatDeadlines is defined");
    checks.contains(&queue_js, "htmx:afterSwap", "queue listens for swaps");
    checks.contains(&queue_js, "localeChanged", "queue listens for locale changes");

    let server = read("botserver/crates/bottickets/src/ui/sla_queue.rs");
    let tests = read("botserver/crates/bottickets/src/ui/sla_queue_tests.rs");
    let page = suite("tickets/tickets.html");

    checks.check(!server.contains("remaining_minutes"), "classification drops whole minutes");
    checks.contains(&server, "let remaining = deadline - now;", "signed duration is kept");
    checks.contains(&server, "remaining < Duration::zero()", "breach is strictly past deadline");
    checks.contains(
        &server,
        "remaining <= Duration::minutes(AT_RISK_MINUTES)",
        "risk boundary is exact",
    );
    checks.check(count_literal(&server, "num_minutes(") == 1, "num_minutes only rounds label");
    checks.contains(
        &server,
        "fn render_remaining(remaining: Duration)",
        "label renderer takes duration",
    );
    checks.contains(
        &server,
        "wait = render_remaining(entry.remaining)",
        "row wait uses renderer",
    );
    checks.contains(
        &server,
        r#"data-i18n=\"tickets-queue-due-now\""#,
        "due-now label is localised",
    );
    checks.contains(&server, "tickets-queue-under-minute-left", "under-minute-left exists");
    checks.contains(&server, "tickets-queue-under-minute-late", "under-minute-late exists");
    checks.contains(
        &server,
        r#"<time datetime=\"{deadline}\">"#,
        "exact deadline is a time element",
    );
    checks.contains(
        &server,
        "deadline_text = entry.deadline.format(",
        "deadline text is rendered",
    );
    checks.contains(&server, "hidden = if visible", "rows outside scope render hidden");
    checks.contains(
        &server,
        r#"role=\"status\" aria-live=\"polite\""#,
        "empty region is a status region",
    );
    let due_at = server.find("tickets-queue-due-now");
    let minutes_at = server.find("match minutes");
    checks.check(
        match (due_at, minutes_at) {
            (Some(a), Some(b)) => a < b,
            _ => false,
        },
        "zero remaining is labelled before minute rounding",
    );

    checks.contains(&tests, r#"(false, 8, "response")"#, "response boundary fixture");
    checks.contains(&tests, r#"(true, 72, "resolution")"#, "resolution boundary fixture");
    for fixture in [
        "(1, SlaState::AtRisk",
        "(45, SlaState::AtRisk",
        "(0, SlaState::AtRisk",
        "(-1, SlaState::Breached",
        "(14_400, SlaState::AtRisk",
        "(14_401, SlaState::OnTrack",
    ] {
        checks.contains(&tests, fixture, format!("fixed-clock fixture {fixture}"));
    }
    checks.contains(&tests, "−0m", "regression rejects a negative-zero label");

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        for key in [
            "tickets-queue-due-now",
            "tickets-queue-under-minute-left",
            "tickets-queue-under-minute-late",
        ] {
            let value = ftl_value(&catalog, key);
            checks.check(value.is_some(), format!("{locale} carries {key}"));
            checks.check(
                matches!(&value, Some(text) if !text.trim().is_empty()),
                format!("{locale} has a value for {key}"),
            );
        }
    }

    checks.contains(&page, "tickets-queue.js?v=2", "queue asset cache is busted");
    checks.contains(&page, "tickets-triage.css?v=2", "triage stylesheet cache is busted");
}

#[test]
fn sla_boundaries_4090() {
    let mut checks = Checks::new();
    check_model(&mut checks);
    check_sources(&mut checks);
    checks.finish("4090_sla_boundaries");
}
