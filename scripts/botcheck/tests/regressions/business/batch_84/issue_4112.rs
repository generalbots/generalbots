#[path = "escalation_model.rs"]
mod escalation_model;
use escalation_model::{
    create_episode, episode_key, preview, transition, Action, Episode, MINUTE,
};
use super::support::{
    locale_catalog, read, require_match, require_no_match, require_text, suite, LOCALES,
};

const T0: i64 = 1_797_336_000_000;
const CUSTOMER_DEADLINE: i64 = 1_797_350_400_000;

fn requested() -> Episode {
    let base = create_episode("case-1");
    transition(
        &base,
        Action::Request,
        T0,
        "agent@example.com",
    )
}

#[test]
fn edge_4112_escalation_preview_reducer_and_contracts() {
    let model = suite("tickets/tickets-escalation-model.js");
    let source = suite("tickets/tickets-escalation.js");
    let css = suite("tickets/tickets-escalation.css");
    let page = suite("tickets/tickets.html");
    let routes = read("botserver/crates/bottickets/src/ui/html_escape.rs");
    let module = read("botserver/crates/bottickets/src/ui/escalation_preview.rs");

    let base = create_episode("case-1");
    assert_eq!(base.case_id, "case-1");
    assert_eq!(base.policy_revision, "p1");
    assert_eq!(base.ack_minutes, 5);
    assert_eq!(base.requested_at, None);
    let initial = preview(&base, T0);
    assert_eq!(initial.obligation, "first_response");
    assert_eq!(initial.next_owner, "agent@example.com");
    assert_eq!(initial.trigger, "first_response_at_risk");
    assert_eq!(initial.owner_until_acceptance, "agent@example.com");
    assert_eq!(initial.next_team, "tier-1");
    assert_eq!(initial.fallback_team, "tier-2");
    assert_eq!(initial.ack_due_at, None);
    assert_eq!(initial.customer_deadline, Some(CUSTOMER_DEADLINE));
    assert_eq!(initial.state, "idle");
    assert_eq!(
        episode_key("case-1", "first_response", "p1"),
        "case-1|first_response|p1"
    );

    let mut episode = requested();
    assert_eq!(episode.state, "requested");
    assert_eq!(episode.ack_due_at, Some(T0 + 5 * MINUTE));
    assert_eq!(episode.history.len(), 1);
    assert_eq!(episode.history[0].at, T0);
    assert_eq!(episode.history[0].detail, "agent@example.com");
    let again = transition(&episode, Action::Request, T0 + 1000, "agent@example.com");
    assert_eq!(again, episode, "repeated request is idempotent");
    assert_eq!(again.history.len(), 1);
    let expired_before = transition(&episode, Action::Expire, T0 + MINUTE, "");
    assert_eq!(expired_before, episode, "expire before deadline is a no-op");
    let refreshed = transition(&episode, Action::Refresh, T0 + MINUTE, "");
    assert_eq!(refreshed, episode, "refresh before deadline is a no-op");

    let accepted = transition(&episode, Action::Acknowledge, T0 + MINUTE, "agent@example.com");
    assert_eq!(accepted.state, "accepted");
    assert_eq!(accepted.accepted_by, "agent@example.com");
    assert_eq!(accepted.accepted_at, Some(T0 + MINUTE));
    let competing = transition(
        &accepted,
        Action::Acknowledge,
        T0 + 2 * MINUTE,
        "other@example.com",
    );
    assert_eq!(competing, accepted, "competing ack is ignored");
    assert_eq!(competing.accepted_by, "agent@example.com");
    let accepted_preview = preview(&accepted, T0 + 2 * MINUTE);
    assert_eq!(accepted_preview.owner_until_acceptance, "agent@example.com");
    assert_eq!(accepted_preview.next_owner, "agent@example.com");

    let late = transition(
        &episode,
        Action::Acknowledge,
        T0 + 5 * MINUTE,
        "agent@example.com",
    );
    assert_eq!(late.state, "expired");
    assert_eq!(late.accepted_by, "");
    assert_eq!(late.owner, "tier-2");
    assert_eq!(late.reason, "ack_timeout");
    assert_eq!(late.customer_deadline, Some(CUSTOMER_DEADLINE));
    assert_eq!(late.expired_at, Some(T0 + 5 * MINUTE));
    let expired_refresh = transition(&late, Action::Refresh, T0 + 6 * MINUTE, "");
    assert_eq!(expired_refresh, late, "refreshing expired repeats nothing");

    let stranger = transition(&episode, Action::Acknowledge, T0 + MINUTE, "other@example.com");
    assert_eq!(stranger, episode, "non-owner cannot accept");
    let eligible = transition(&episode, Action::Acknowledge, T0 + MINUTE, "tier-1");
    assert_eq!(eligible.state, "accepted");

    let note = transition(&episode, Action::Note, T0 + MINUTE, "");
    assert_eq!(note, episode, "internal note changes nothing");
    let internal_reply = transition(
        &episode,
        Action::Respond { internal: true },
        T0 + MINUTE,
        "",
    );
    assert_eq!(internal_reply, episode, "internal note cannot close episode");
    let public_reply = transition(
        &episode,
        Action::Respond { internal: false },
        T0 + MINUTE,
        "",
    );
    assert_eq!(public_reply.state, "superseded");
    assert_eq!(public_reply.reason, "public_response");
    assert_eq!(public_reply.customer_deadline, episode.customer_deadline);

    let acked = transition(&episode, Action::Acknowledge, T0 + MINUTE, "agent@example.com");
    let before = acked.history.len();
    let resolved = transition(&acked, Action::Resolve, T0 + 2 * MINUTE, "");
    assert_eq!(resolved.obligation, "resolution");
    assert_eq!(resolved.state, "resolved");
    assert_eq!(resolved.history.len(), before + 1);
    assert_eq!(resolved.customer_deadline, acked.customer_deadline);
    assert_eq!(resolved.resolved_at, Some(T0 + 2 * MINUTE));
    let reopened = transition(&resolved, Action::Reopen, T0 + 3 * MINUTE, "");
    assert_eq!(reopened.obligation, "first_response");
    assert_eq!(reopened.state, "idle");
    assert_eq!(reopened.history.len(), before + 2);
    assert_eq!(reopened.customer_deadline, acked.customer_deadline);
    assert_eq!(reopened.reopened_at, Some(T0 + 3 * MINUTE));

    episode = requested();
    let moved = transition(&episode, Action::Reassign, T0 + MINUTE, "other@example.com");
    assert_eq!(moved.state, "requested");
    assert_eq!(moved.owner, "other@example.com");
    assert_eq!(moved.previous_owner, "agent@example.com");
    assert_eq!(moved.ack_due_at, Some(T0 + 6 * MINUTE));
    assert!(moved.history.iter().any(|item| item.event == "superseded"));
    let accepted_episode = transition(&episode, Action::Acknowledge, T0 + MINUTE, "agent@example.com");
    let locked = transition(
        &accepted_episode,
        Action::Reassign,
        T0 + 2 * MINUTE,
        "other@example.com",
    );
    assert_eq!(locked, accepted_episode, "accepted agent cannot be replaced");
    let pending_preview = preview(&episode, T0 + 5 * MINUTE);
    assert!(pending_preview.message_key == "tickets-escalation-overdue" || pending_preview.owner_until_acceptance == "agent@example.com");
    let superseded = transition(&episode, Action::Supersede("manual"), T0 + MINUTE, "");
    assert_eq!(superseded.state, "superseded");
    assert_eq!(superseded.reason, "manual");

    for needle in [
        "ticket-escalation", "role=\"status\"", "aria-live", "data-escalation-state",
        "setAttribute(\"aria-live\", \"polite\")",
    ] {
        require_text(&source, needle, "escalation module render contract");
    }
    for needle in [
        "/api/ui/tickets/", "window.htmx.ajax(\"GET\"", "ticket-escalation-host",
        "tickets-escalation-label", "window.gbT",
    ] {
        require_text(&source, needle, "escalation module wiring");
    }
    require_text(&model, "tickets-escalation-pending", "model exposes pending message key");
    require_no_match(
        &format!("{source}{model}"),
        r#"innerHTML\s*=\s*"[^"]*Escalation preview"#,
        "no hardcoded Escalation preview innerHTML",
    );

    for needle in [
        "min-height: 44px", "min-width: 44px", "box-shadow: var(--id-focus)",
        "overflow-x: hidden", "width: min(27rem, calc(100vw - (var(--id-space-4) * 2)))",
        "@media (max-width: 480px)", "font-family: var(--id-font-sans)",
    ] {
        require_text(&css, needle, "escalation CSS contract");
    }

    require_text(&routes, "\"/api/ui/tickets/:id/escalation\"", "escalation route wired");
    require_text(&routes, "get(handle_escalation_preview)", "preview GET handler wired");
    for needle in [
        "pub(super) async fn handle_escalation_preview",
        "data-escalation-ack-minutes",
        "data-escalation-customer-deadline",
        "data-escalation-owner",
        "data-escalation-fallback-team",
        "tickets-escalation-coverage-unavailable",
        "role=\\\"status\\\" aria-live=\\\"polite\\\"",
        "response_deadline <= resolution_deadline",
        "customer_deadline: resolution_deadline",
    ] {
        require_text(&module, needle, "escalation preview server contract");
    }
    for needle in [
        "tickets-escalation-model.js?v=1",
        "tickets-escalation.js?v=1",
        "tickets-escalation.css?v=1",
        "id=\"ticket-escalation-host\"",
    ] {
        require_text(&page, needle, "tickets page loads escalation assets");
    }

    let keys = [
        "title", "label", "open", "trigger", "trigger-first-response",
        "trigger-resolution", "obligation", "obligation-first-response",
        "obligation-resolution", "owner", "next-owner", "next-team",
        "ack-deadline", "customer-deadline", "fallback", "fallback-note",
        "coverage", "coverage-unavailable", "request", "acknowledge", "refresh",
        "close", "unassigned", "state-idle", "pending", "overdue", "accepted",
        "expired", "superseded", "resolved", "timeline", "event-requested",
        "event-accepted", "event-expired", "event-superseded", "event-resolved",
        "event-reopened",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "suite-tickets-escalation.ftl");
        for key in keys {
            let full = format!("tickets-escalation-{key}");
            require_match(
                &catalog,
                &format!(r"(?m)^{full}\s*=\s*.+"),
                &format!("{locale} missing {full}"),
            );
        }
    }
    let english = locale_catalog("en", "suite-tickets-escalation.ftl");
    let portuguese = locale_catalog("pt-BR", "suite-tickets-escalation.ftl");
    let en_coverage = english
        .lines()
        .find(|line| line.starts_with("tickets-escalation-coverage-unavailable"))
        .and_then(|line| line.split_once('='))
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_default();
    let pt_coverage = portuguese
        .lines()
        .find(|line| line.starts_with("tickets-escalation-coverage-unavailable"))
        .and_then(|line| line.split_once('='))
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_default();
    assert!(
        pt_coverage.chars().count() > en_coverage.chars().count(),
        "pt-BR keeps a long coverage label"
    );
}
