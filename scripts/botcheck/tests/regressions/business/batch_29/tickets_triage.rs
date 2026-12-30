use super::common::*;

#[test]
fn issue_3515_tickets_triage_queue_and_reply_contract() {
    let server = read("botserver/crates/bottickets/src/ui/sla_queue.rs");
    let routes = read("botserver/crates/bottickets/src/ui/html_escape.rs");
    let detail = read("botserver/crates/bottickets/src/ui/handle_tickets_cards.rs");
    let reply = read("botserver/crates/bottickets/src/ui/reply.rs");
    let css = read("botui/ui/suite/tickets/tickets-triage.css");
    let queue_js = read("botui/ui/suite/tickets/tickets-queue.js");
    let pane = read("botui/ui/suite/tickets/tickets-pane.js");
    let partial = read("botui/ui/suite/tickets/partials/sla.html");
    let page = read("botui/ui/suite/tickets/tickets.html");

    check(
        server.contains("response_deadline")
            && server.contains("resolution_deadline")
            && server.contains("entry.deadline")
            && server.contains("AT_RISK_MINUTES"),
        "the SLA queue is ordered by the first unmet deadline",
    );

    for state in ["breached", "at_risk", "on_track"] {
        check(
            server.contains(&format!("\"{state}\"")),
            "the queue renders breached, at-risk and on-track states",
        );
    }
    check(
        css.contains(r#".sla-queue-item[data-state="breached"]"#),
        "breached style",
    );
    check(
        css.contains(r#".sla-queue-item[data-state="at_risk"]"#),
        "at-risk style",
    );

    check(
        server.contains("sla-queue-open")
            && server.contains("data-ticket-id")
            && queue_js.contains("window.selectTicket")
            && queue_js.contains("sla-queue-item"),
        "the queue row opens the focused case pane",
    );

    check(
        partial.contains("/api/ui/tickets/sla/queue")
            && partial.contains(r#"hx-trigger="load""#)
            && queue_js.contains("refreshSlaQueue"),
        "the SLA panel loads the queue fragment and can refresh it",
    );

    check(
        routes.contains("/api/ui/tickets/:id/comments")
            && routes.contains(".post(handle_ticket_reply)")
            && reply.contains("crate::add_comment")
            && reply.contains("handle_ticket_detail")
            && reply.contains("internal_flag")
            && detail.contains("data-ticket-id"),
        "reply posts through the UI route and returns the rendered case",
    );

    check(
        pane.contains("tickets-audience-reply")
            && pane.contains("tickets-audience-internal")
            && pane.contains(r#"document.addEventListener("submit", onSubmitCapture, true)"#)
            && pane.contains(r#""Content-Type": "application/json""#)
            && pane.contains("is_internal: internal")
            && page.contains(r#"id="ticket-detail" hx-ext="json-enc""#)
            && pane.contains("gbLogError"),
        "the pane distinguishes reply from internal note and never auto-posts",
    );

    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let keys = [
        "tickets-sla-queue",
        "tickets-sla-queue-hint",
        "tickets-sla-refresh",
        "tickets-queue-label",
        "tickets-queue-all",
        "tickets-queue-breached",
        "tickets-queue-at-risk",
        "tickets-queue-on-track",
        "tickets-queue-empty",
        "tickets-queue-response-due",
        "tickets-queue-resolution-due",
        "tickets-queue-assigned",
        "tickets-send-reply",
        "tickets-save-note",
        "tickets-saving",
        "tickets-reply-failed",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        for key in keys {
            check(
                regex_match(&format!(r"(?m)^{key}\s*="), &catalog),
                &format!("{locale} {key}"),
            );
        }
    }
}
