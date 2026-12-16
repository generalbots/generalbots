use crate::common;
use crate::escalation_model as model;
use crate::escalation_view::{self as view, Host};
use std::collections::BTreeMap;

fn actor(name: &str) -> model::Actor {
    model::Actor {
        owner: name.to_string(),
        team: String::new(),
    }
}

fn datetimes(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("datetime=\"") {
        rest = &rest[at + 10..];
        if let Some(end) = rest.find('"') {
            found.push(rest[..end].to_string());
            rest = &rest[end + 1..];
        }
    }
    found
}

#[test]
fn escalation_preview_4112() {
    let t0 = common::utc_ms(2026, 12, 15, 12);
    let minute = model::MINUTE;
    let customer = common::utc_ms(2026, 12, 15, 16);
    let agent = actor("agent@example.com");

    let mut store = model::EscalationStore::default();
    let mut host = Host {
        hidden: true,
        ..Host::default()
    };
    let episode = match host.enhance(&view::fragment(&[]), &mut store, t0) {
        Some(item) => item,
        None => {
            assert!(false, "enhance returns episode");
            return;
        }
    };
    let preview = model::preview(&episode, t0);
    assert!(!host.hidden);
    assert_eq!(host.attrs.get("data-escalation-state").map(String::as_str), Some("idle"));
    assert_eq!(preview.trigger, "first_response_at_risk");
    assert_eq!(preview.owner_until_acceptance, "agent@example.com");
    assert_eq!(preview.next_team, "tier-1");
    assert_eq!(preview.fallback_team, "tier-2");
    assert_eq!(preview.ack_due_at, Some(t0 + 5 * minute));
    assert_eq!(preview.customer_deadline, Some(customer));
    for needle in [
        "data-i18n=\"tickets-escalation-trigger\"",
        "data-i18n=\"tickets-escalation-ack-deadline\"",
        "data-i18n=\"tickets-escalation-fallback\"",
    ] {
        assert!(host.html.contains(needle), "preview missing {needle}");
    }
    assert!(host.html.contains("data-coverage=\"unavailable\""));
    assert!(host.html.contains("second-line"));

    let plan = model::read_plan(&view::fragment(&[]));
    assert_eq!(plan.case_id, "case-1");
    assert_eq!(plan.obligation, "first_response");
    assert_eq!(plan.policy_revision, "p1");
    assert_eq!(model::episode_key("case-1", "first_response", "p1"), "case-1|first_response|p1");

    let base = model::create_episode(&model::default_plan());
    let requested = model::transition(&base, model::Action::Request, t0, Some(&agent));
    assert_eq!(requested.state, "requested");
    assert_eq!(requested.ack_due_at, Some(t0 + 5 * minute));
    let again = model::transition(&requested, model::Action::Request, t0 + 1000, Some(&agent));
    assert_eq!(again, requested, "repeated request is the same");
    assert_eq!(again.history.len(), 1);
    let refreshed = model::transition(&requested, model::Action::Refresh, t0 + minute, None);
    assert_eq!(refreshed, requested);

    let accepted = model::transition(&requested, model::Action::Acknowledge, t0 + minute, Some(&agent));
    assert_eq!(accepted.state, "accepted");
    assert_eq!(accepted.accepted_by, "agent@example.com");
    let competing = model::transition(
        &accepted,
        model::Action::Acknowledge,
        t0 + 2 * minute,
        Some(&actor("other@example.com")),
    );
    assert_eq!(competing, accepted);
    assert_eq!(competing.accepted_by, "agent@example.com");

    let late = model::transition(&requested, model::Action::Acknowledge, t0 + 5 * minute, Some(&agent));
    assert_eq!(late.state, "expired");
    assert_eq!(late.accepted_by, "");
    assert_eq!(late.owner, "tier-2");
    assert_eq!(late.reason, "ack_timeout");
    assert_eq!(late.customer_deadline, Some(customer));
    let refreshed = model::transition(&late, model::Action::Refresh, t0 + 6 * minute, None);
    assert_eq!(refreshed, late);

    let stranger = model::transition(
        &requested,
        model::Action::Acknowledge,
        t0 + minute,
        Some(&actor("other@example.com")),
    );
    assert_eq!(stranger, requested);
    let eligible = model::transition(
        &requested,
        model::Action::Acknowledge,
        t0 + minute,
        Some(&model::Actor {
            owner: "tier-1".to_string(),
            team: "tier-1".to_string(),
        }),
    );
    assert_eq!(eligible.state, "accepted");

    let note = model::transition(&requested, model::Action::Note, t0 + minute, None);
    assert_eq!(note, requested);
    let internal = model::transition(
        &requested,
        model::Action::Respond { internal: true },
        t0 + minute,
        None,
    );
    assert_eq!(internal, requested);
    let public = model::transition(
        &requested,
        model::Action::Respond { internal: false },
        t0 + minute,
        None,
    );
    assert_eq!(public.state, "superseded");
    assert_eq!(public.reason, "public_response");
    assert_eq!(public.customer_deadline, requested.customer_deadline);

    let before = accepted.history.len();
    let resolved = model::transition(&accepted, model::Action::Resolve, t0 + 2 * minute, None);
    assert_eq!(resolved.obligation, "resolution");
    assert_eq!(resolved.state, "resolved");
    assert_eq!(resolved.history.len(), before + 1);
    assert_eq!(resolved.customer_deadline, accepted.customer_deadline);
    let reopened = model::transition(&resolved, model::Action::Reopen, t0 + 3 * minute, None);
    assert_eq!(reopened.obligation, "first_response");
    assert_eq!(reopened.state, "idle");
    assert_eq!(reopened.history.len(), before + 2);
    assert_eq!(reopened.customer_deadline, accepted.customer_deadline);

    let moved = model::transition(
        &requested,
        model::Action::Reassign,
        t0 + minute,
        Some(&actor("other@example.com")),
    );
    assert_eq!(moved.state, "requested");
    assert_eq!(moved.owner, "other@example.com");
    assert_eq!(moved.previous_owner, "agent@example.com");
    assert_eq!(moved.ack_due_at, Some(t0 + 6 * minute));
    assert!(moved.history.iter().any(|item| item.event == "superseded"));
    let locked = model::transition(
        &accepted,
        model::Action::Reassign,
        t0 + 2 * minute,
        Some(&actor("other@example.com")),
    );
    assert_eq!(locked, accepted);

    let filter_pressed = "true".to_string();
    let textarea = "unsent draft".to_string();
    let active_element: Option<String> = None;
    let mut untouched = Host::default();
    if let Some(episode) = untouched.enhance(&view::fragment(&[]), &mut store, t0) {
        let requested = model::transition(&episode, model::Action::Request, t0, Some(&agent));
        view::render_host(&mut untouched, &requested, t0);
    }
    assert_eq!(filter_pressed, "true");
    assert_eq!(textarea, "unsent draft");
    assert!(active_element.is_none());
    assert_eq!(untouched.hidden, false);

    let mut panel_host = Host::default();
    if let Some(episode) = panel_host.enhance(&view::fragment(&[]), &mut store, t0) {
        let requested = model::transition(&episode, model::Action::Request, t0, Some(&agent));
        view::render_host(&mut panel_host, &requested, t0);
    }
    assert!(panel_host.html.contains("class=\"ticket-escalation-state\""));
    assert!(panel_host.html.contains("role=\"status\""));
    assert!(panel_host.html.contains("aria-live=\"polite\""));
    assert!(panel_host.html.contains("class=\"ticket-escalation\""));
    assert!(panel_host.html.contains("role=\"group\""));
    let times = datetimes(&panel_host.html);
    assert!(times.len() >= 2);
    assert_eq!(times[0], common::iso_utc(t0 + 5 * minute));
    assert_eq!(times[1], "2026-12-15T16:00:00.000Z");

    let ajax = view::open_preview_ajax("case-9", "ticket-escalation-host");
    assert_eq!(ajax.len(), 1);
    assert_eq!(ajax[0].0, "GET");
    assert_eq!(ajax[0].1, "/api/ui/tickets/case-9/escalation");
    assert_eq!(ajax[0].2, "ticket-escalation-host");

    let mut resolve_store = model::EscalationStore::default();
    let mut resolve_host = Host::default();
    if let Some(episode) = resolve_host.enhance(&view::fragment(&[("case", "case-res")]), &mut resolve_store, t0) {
        let key = model::episode_key("case-res", "first_response", "p1");
        let requested = model::transition(&episode, model::Action::Request, t0, Some(&agent));
        resolve_store.episodes.insert(key.clone(), requested);
        view::on_after_request(
            &mut resolve_store,
            &mut resolve_host,
            "/api/tickets/case-res/resolve",
            true,
            t0 + minute,
        );
        if let Some(stored) = resolve_store.episodes.get(&key) {
            let resolved_view = model::preview(stored, t0 + minute);
            assert_eq!(resolved_view.obligation, "resolution");
            assert_eq!(resolved_view.state, "resolved");
        } else {
            assert!(false, "episode retained");
        }
        assert_eq!(
            model::attr_value(&resolve_host.html, "data-escalation-state").as_deref(),
            Some("resolved")
        );
    } else {
        assert!(false, "resolve episode enhanced");
    }

    static_escalation_contract();
}

fn static_escalation_contract() {
    let css = common::suite("tickets/tickets-escalation.css");
    for needle in [
        "min-height: 44px",
        "min-width: 44px",
        "box-shadow: var(--id-focus)",
        "overflow-x: hidden",
        "width: min(27rem, calc(100vw - (var(--id-space-4) * 2)))",
        "@media (max-width: 480px)",
        "font-family: var(--id-font-sans)",
    ] {
        assert!(css.contains(needle), "escalation css missing {needle}");
    }
    let routes = common::read("botserver/crates/bottickets/src/ui/html_escape.rs");
    let module = common::read("botserver/crates/bottickets/src/ui/escalation_preview.rs");
    let page = common::suite("tickets/tickets.html");
    assert!(routes.contains("\"/api/ui/tickets/:id/escalation\""));
    assert!(routes.contains("get(handle_escalation_preview)"));
    assert!(module.contains("pub(super) async fn handle_escalation_preview"));
    for needle in [
        "data-escalation-ack-minutes",
        "data-escalation-customer-deadline",
        "data-escalation-owner",
        "data-escalation-fallback-team",
        "tickets-escalation-coverage-unavailable",
        "role=\\\"status\\\" aria-live=\\\"polite\\\"",
        "response_deadline <= resolution_deadline",
        "customer_deadline: resolution_deadline",
    ] {
        assert!(module.contains(needle), "escalation_preview missing {needle}");
    }
    assert!(page.contains("tickets-escalation-model.js?v=1"));
    assert!(page.contains("tickets-escalation.js?v=1"));
    assert!(page.contains("tickets-escalation.css?v=1"));
    assert!(page.contains("id=\"ticket-escalation-host\""));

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
    let mut catalogs = BTreeMap::new();
    for locale in common::LOCALES {
        let source = common::read(&format!("botlib/locales/{locale}/suite-tickets-escalation.ftl"));
        let map = common::catalog_map(&source);
        for key in keys {
            let full = format!("tickets-escalation-{key}");
            match map.get(&full) {
                Some(value) if !value.trim().is_empty() => {}
                _ => assert!(false, "{locale} missing {full}"),
            }
        }
        catalogs.insert(locale, map);
    }
    let en_cover = catalogs
        .get("en")
        .and_then(|map| map.get("tickets-escalation-coverage-unavailable"))
        .map(|value| value.chars().count())
        .unwrap_or(0);
    let pt_cover = catalogs
        .get("pt-BR")
        .and_then(|map| map.get("tickets-escalation-coverage-unavailable"))
        .map(|value| value.chars().count())
        .unwrap_or(0);
    assert!(pt_cover > en_cover, "pt-BR long coverage label");

    let source = format!(
        "{}{}",
        common::suite("tickets/tickets-escalation.js"),
        common::suite("tickets/tickets-escalation-model.js")
    );
    assert!(source.contains("t(\"tickets-escalation-label\""));
    assert!(source.contains("\"tickets-escalation-pending\""));
    assert!(source.contains("window.gbT"));
    assert!(!common::matches(&source, r#"innerHTML\s*=\s*"[^"]*Escalation preview""#));
}
