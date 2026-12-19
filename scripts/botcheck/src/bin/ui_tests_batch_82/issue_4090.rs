use super::support::{count_matches, locale_catalog, read, require_match, require_text, suite, LOCALES};

#[test]
fn edge_4090_sla_boundaries_keep_signed_duration_and_labels() {
    let server = read("botserver/crates/bottickets/src/ui/sla_queue.rs");
    let rust_tests = read("botserver/crates/bottickets/src/ui/sla_queue_tests.rs");
    let page = suite("tickets/tickets.html");
    assert!(!server.contains("remaining_minutes"));
    require_text(&server, "let remaining = deadline - now;", "signed duration kept");
    require_text(&server, "remaining < Duration::zero()", "strict breach boundary");
    require_text(&server, "remaining <= Duration::minutes(AT_RISK_MINUTES)", "exact risk boundary");
    assert_eq!(count_matches(&server, "num_minutes("), 1);
    require_text(&server, "fn render_remaining(remaining: Duration)", "duration label renderer");
    require_text(&server, "wait = render_remaining(entry.remaining)", "row wait uses renderer");
    require_text(&server, "tickets-queue-due-now", "due-now label key");
    require_text(&server, "tickets-queue-under-minute-left", "under-minute-left key");
    require_text(&server, "tickets-queue-under-minute-late", "under-minute-late key");
    require_text(&server, r#"<time datetime=\"{deadline}\">"#, "exact deadline time element");
    require_text(&server, "deadline_text = entry.deadline.format(", "deadline formatting");
    require_text(&server, "hidden = if visible", "hidden out-of-scope rows");
    require_match(&server, r#"role=\\?"status\\?" aria-live=\\?"polite\\?""#, "empty status region");
    let due_at = server.find("tickets-queue-due-now");
    let minutes_at = server.find("match minutes");
    assert!(due_at.is_some() && minutes_at.is_some() && due_at < minutes_at);

    require_text(&rust_tests, "(false, 8, \"response\")", "response boundary fixture");
    require_text(&rust_tests, "(true, 72, \"resolution\")", "resolution boundary fixture");
    for fixture in [
        "(1, SlaState::AtRisk",
        "(45, SlaState::AtRisk",
        "(0, SlaState::AtRisk",
        "(-1, SlaState::Breached",
        "(14_400, SlaState::AtRisk",
        "(14_401, SlaState::OnTrack",
    ] {
        require_text(&rust_tests, fixture, &format!("fixed-clock fixture {fixture}"));
    }
    require_text(&rust_tests, "−0m", "negative-zero label regression");

    let keys = [
        "tickets-queue-due-now",
        "tickets-queue-under-minute-left",
        "tickets-queue-under-minute-late",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "suite-apps-extra.ftl");
        for key in keys {
            let pattern = format!("(?m)^{key}\\s*=\\s*(.+)$");
            require_match(&catalog, &pattern, &format!("{locale} carries {key}"));
        }
    }
    require_text(&page, "tickets-queue.js?v=2", "queue asset cache bust");
    require_text(&page, "tickets-triage.css?v=2", "triage stylesheet cache bust");

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum SlaState {
        Breached,
        AtRisk,
        OnTrack,
    }
    fn classify(seconds: i64) -> SlaState {
        if seconds < 0 {
            SlaState::Breached
        } else if seconds <= 14_400 {
            SlaState::AtRisk
        } else {
            SlaState::OnTrack
        }
    }
    fn label(seconds: i64) -> String {
        if seconds < 0 {
            if seconds > -60 {
                return "under a minute late".to_string();
            }
            return format!("{}m late", (-seconds) / 60);
        }
        if seconds == 0 {
            return "due now".to_string();
        }
        if seconds < 60 {
            return "under a minute left".to_string();
        }
        if seconds <= 14_400 {
            return format!("{}m left", seconds / 60);
        }
        return format!("{}h left", seconds / 3600);
    }
    assert_eq!(classify(1), SlaState::AtRisk);
    assert_eq!(classify(45), SlaState::AtRisk);
    assert_eq!(classify(0), SlaState::AtRisk);
    assert_eq!(classify(-1), SlaState::Breached);
    assert_eq!(classify(14_400), SlaState::AtRisk);
    assert_eq!(classify(14_401), SlaState::OnTrack);
    assert_eq!(label(0), "due now");
    assert_eq!(label(45), "under a minute left");
    assert_eq!(label(-1), "under a minute late");
    assert!(!label(-1).contains("-0"));
}
