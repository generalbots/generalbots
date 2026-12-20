use super::common::*;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn issue_4316_tickets_queue_refresh_and_selection_contract() {
    let queue = read("botui/ui/suite/tickets/tickets-queue.js");
    check(
        queue.contains(r#"root.setAttribute("data-active-scope", currentScope)"#)
            && queue.contains(r#"url += "?scope=" + encodeURIComponent(currentScope)"#)
            && queue.contains("window.getSelectedTicketId")
            && queue.contains(r#"item.classList.add("selected")"#),
        "queue filtering and refresh keep the scope and selected case",
    );

    let tickets = read("botui/ui/suite/tickets/tickets.js");
    check(
        tickets.contains(r#"document.body.addEventListener("htmx:beforeRequest""#)
            && tickets.contains(r#"document.body.addEventListener("htmx:beforeSwap""#)
            && tickets.contains("detail.shouldSwap = false")
            && tickets.contains(r#"target.id !== "tickets-list-body" && target.id !== "sla-queue-body""#)
            && tickets.contains("window.getSelectedTicketId"),
        "a stale detail response cannot overwrite a newer selected case",
    );
    check(
        tickets.contains(r#"document.querySelectorAll(".ticket-card")"#)
            && tickets.contains(r#"document.querySelectorAll(".sla-queue-item")"#)
            && tickets.contains(r#"item.setAttribute("aria-current", "true")"#),
        "selection is restored on both the list and the SLA queue",
    );

    let pane = read("botui/ui/suite/tickets/tickets-pane.js");
    check(
        pane.contains("function slaLabel(raw)")
            && pane.contains(r#"t("tickets-context-sla", "SLA state")"#)
            && pane.contains(r#"ticket-context-sla"#)
            && pane.contains("detail.dataset")
            && pane.contains(r#"field("slaState")"#),
        "the focused pane shows the selected case SLA state from the server",
    );

    let pane_reject = between(&pane, "function reportRejected(fetchError)", "return fetch(request.url");
    check(
        !pane_reject.contains("textarea.value")
            && pane_reject.contains(r#"t("tickets-reply-failed", "Could not save the reply")"#)
            && !pane_reject.contains("refreshCase("),
        "a rejected submission keeps the draft and refreshes nothing",
    );
    check(
        pane.contains("var submittingForms = new WeakSet();")
            && pane.contains("submittingForms.add(form);")
            && pane.contains("submittingForms.delete(form);")
            && pane.contains("if (!form || submittingForms.has(form))"),
        "a submission cannot be posted twice while in flight",
    );

    let detail = read("botserver/crates/bottickets/src/ui/handle_tickets_cards.rs");
    check(
        detail.contains("queue_entry(&ticket, &policies, ChronoUtc::now())")
            && detail.contains("data-sla-state=\\\"{}\\\"")
            && detail.contains("data-sla-deadline=\\\"{}\\\"")
            && detail.contains("state_badge(sla.state)")
            && detail.contains("data-ticket-id=\\\"{}\\\"")
            && detail.contains("data-priority=\\\"{}\\\"")
            && detail.contains("data-due=\\\"{}\\\""),
        "the detail fragment carries the current SLA state and case context",
    );

    let sla = read("botserver/crates/bottickets/src/ui/sla_queue.rs");
    check(
        sla.contains("pub(super) fn queue_entry(")
            && sla.contains("if !response_met && response_deadline <= resolution_deadline")
            && sla.contains("entries.sort_by_key(|entry| entry.deadline);")
            && sla.contains("remaining < Duration::zero()")
            && sla.contains("remaining <= Duration::minutes(AT_RISK_MINUTES)"),
        "the queue still sorts by the first unmet deadline with exact states",
    );

    let change = read("botserver/crates/bottickets/src/change_status.rs");
    let reply_policy = read("botserver/crates/bottickets/src/reply_policy.rs");
    check(
        change.contains("let public_reply = !comment.is_internal;")
            && change.contains("scoped_ticket(id, branch_id).for_update()")
            && change.contains("ticket_timestamps_for_comment(")
            && change.contains("support_tickets::first_response_at.eq(first_response)")
            && reply_policy
                .contains("(counts_as_response && !is_internal).then_some(comment_created_at)"),
        "internal notes stay internal and replies scope to their ticket",
    );

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        check(
            regex_match(r"(?m)^tickets-context-sla\s*=\s*\S", &catalog),
            &format!("{locale} carries tickets-context-sla"),
        );
        for key in [
            "tickets-queue-breached",
            "tickets-queue-at-risk",
            "tickets-queue-on-track",
            "tickets-context-none",
            "tickets-reply-failed",
        ] {
            check(
                regex_match(&format!(r"(?m)^{key}\s*=\s*\S"), &catalog),
                &format!("{locale} carries {key}"),
            );
        }
    }
}
