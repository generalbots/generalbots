use super::suggestions_model::{
    Api, Edit, Limits, Outcome, PendingToken, RequestCall, Surface, KINDS, STORAGE_KEY,
};
use super::support::{
    check, check_eq, read_rel, regex, require_locale_key, require_match, require_text, repo_root,
    suite,
};
use std::cell::RefCell;
use std::rc::Rc;

fn complete(call: RequestCall, label: &str) -> Result<Outcome, String> {
    match call {
        RequestCall::Completed(outcome) => Ok(outcome),
        RequestCall::Pending(_) => Err(format!("{label}: expected completed outcome")),
    }
}

fn pending(call: RequestCall, label: &str) -> Result<PendingToken, String> {
    match call {
        RequestCall::Pending(token) => Ok(token),
        RequestCall::Completed(outcome) => Err(format!(
            "{label}: expected pending request, got {}",
            outcome.status
        )),
    }
}

fn fast_limits() -> Limits {
    Limits {
        min_interval_ms: 0.0,
        ..Limits::default()
    }
}

fn surface(api: &mut Api, id: &str, limits: Limits, user: &str, now: f64) -> Surface {
    api.create_surface(id, user, "chip", "en", limits, now, None)
}

#[test]
fn static_shell_entity_css_and_locale_contract() -> Result<(), String> {
    let root = repo_root();
    let desktop = read_rel(&root, "botui/ui/suite/desktop.html")?;
    let chat = read_rel(&root, "botui/ui/suite/partials/chat.html")?;
    let shared_at = desktop
        .find("/suite/js/inline-suggestions.js")
        .map(|i| i as isize)
        .unwrap_or(-1);
    let entity_at = desktop
        .find("/suite/js/entity-chat.js")
        .map(|i| i as isize)
        .unwrap_or(-1);
    check(shared_at != -1, "desktop loads the controller")?;
    check(shared_at < entity_at, "desktop loads it before entity-chat")?;
    let chat_shared = chat
        .find("/suite/js/inline-suggestions.js")
        .map(|i| i as isize)
        .unwrap_or(-1);
    let chat_entity = chat
        .find("/suite/js/entity-chat.js")
        .map(|i| i as isize)
        .unwrap_or(-1);
    check(chat_shared != -1, "the chat fragment loads it")?;
    check(chat_shared < chat_entity, "the chat fragment loads it before entity-chat")?;

    let entity = read_rel(&root, "botui/ui/suite/js/entity-chat.js")?;
    for needle in [
        "GBInlineSuggestions",
        "createSurface",
        "surface.request",
        "inline-suggestions-turn-off",
        "inline-suggestions-retry",
        "inline-suggestions-undo",
        "recordUndo",
        "gb-contextual-suggestion-control",
        "data-suggestion-kind",
        "requestScope",
    ] {
        require_text(&entity, needle, &format!("entity-chat is missing {needle}"))?;
    }
    require_text(
        &entity,
        "contextualActive.surface.cancel(\"superseded\")",
        "a new activation cancels the previous surface",
    )?;

    let css = read_rel(&root, "botui/ui/suite/css/entity-chat.css")?;
    let rule_re = regex(r"(?s)\.gb-contextual-suggestion-control\s*\{([^}]*)\}")?;
    let rule = match rule_re.captures(&css) {
        Some(captures) => captures.get(1).map(|part| part.as_str().to_string()),
        None => None,
    };
    let rule = match rule {
        Some(value) => value,
        None => return Err("the shared control is styled".to_string()),
    };
    require_match(&rule, r"var\(--border, var\(--id-line\)\)", "border uses the identity line token")?;
    require_match(&rule, r"var\(--id-radius-pill\)", "radius uses the identity token")?;
    require_match(&rule, r"var\(--id-muted\)", "inactive controls use the muted token")?;
    require_text(&css, ".gb-contextual-suggestion-control:focus-visible", "controls have a focus state")?;
    require_text(&css, "var(--id-accent-soft)", "the hover state uses the accent token")?;

    for key in [
        "inline-suggestions-dismiss",
        "inline-suggestions-retry",
        "inline-suggestions-undo",
        "inline-suggestions-turn-off",
        "inline-suggestions-turn-on",
        "inline-suggestions-off",
        "inline-suggestions-applied",
        "inline-suggestions-undone",
        "inline-suggestions-wait",
    ] {
        require_locale_key(&root, "botlib/locales/{locale}/inline-suggestions.ftl", key)?;
    }
    let _module = suite(&root, "js/inline-suggestions.js")?;
    Ok(())
}

#[test]
fn kinds_sanitizing_and_typed_hints() -> Result<(), String> {
    let mut sorted = KINDS.to_vec();
    sorted.sort_unstable();
    check_eq(sorted, vec!["chip", "continuation", "preview"], "one controller exposes the three kinds")?;

    let values = Api::normalize_suggestions(
        &[
            "  Expand <b>this</b>  ",
            "Expand b this /b",
            " Expand <b>this</b> ",
            "",
            "One more",
        ],
        6,
    );
    check_eq(values.len(), 2, "duplicates and empty values are dropped")?;
    check_eq(values[0].as_str(), "Expand b this /b", "markup characters are removed")?;
    let bad = regex(r"[<>\u{0000}-\u{001f}]")?;
    check(values.iter().all(|value| !bad.is_match(value)), "no markup or control characters")?;

    let chip = match Api::validate_hint("chip", "Short", None) {
        Some(value) => value,
        None => return Err("chip hint should validate".to_string()),
    };
    check_eq(chip.text.as_str(), "Short", "a typed chip hint keeps its text")?;
    check(Api::validate_hint("execute", "rm -rf", None).is_none(), "unknown kinds are rejected")?;
    check(
        Api::validate_hint("chip", "x", Some(&["continuation"])).is_none(),
        "disallowed kinds are rejected",
    )?;
    let preview = match Api::validate_hint("preview", "<b>x</b>", None) {
        Some(value) => value,
        None => return Err("preview hint should validate".to_string()),
    };
    check_eq(preview.text.as_str(), "b x /b", "markup is stripped from hint text")?;
    Ok(())
}

#[test]
fn request_superseding_and_hidden_tabs() -> Result<(), String> {
    let mut api = Api::new();
    let mut primary = surface(&mut api, "one", fast_limits(), "local", 0.0);
    let first = pending(primary.request_deferred("first"), "first on one")?;
    let second = complete(primary.request_text("second", "second text"), "second on one")?;
    check_eq(second.status.as_str(), "ok", "the newer request succeeds")?;
    check_eq(second.value.as_str(), "second text", "the newer value is returned")?;
    let stale = primary.resolve_text(&first, "first text");
    check_eq(stale.status.as_str(), "stale", "the superseded answer is discarded")?;

    let mut api = Api::new();
    let mut a = surface(&mut api, "a", fast_limits(), "local", 0.0);
    let mut b = surface(&mut api, "b", fast_limits(), "local", 0.0);
    let first = pending(a.request_deferred("a"), "first on a")?;
    let second = complete(b.request_text("b", "b"), "request on b")?;
    check_eq(second.status.as_str(), "ok", "the second focused surface succeeds")?;
    let stale = a.resolve_text(&first, "a");
    check_eq(stale.status.as_str(), "stale", "the first surface answer is discarded")?;

    let mut api = Api::new();
    let mut window_one = surface(&mut api, "entity-chat:docs", fast_limits(), "local", 0.0);
    let mut window_two = surface(&mut api, "entity-chat:docs", fast_limits(), "local", 0.0);
    let first = pending(window_one.request_deferred("window one"), "window one")?;
    let second = complete(window_two.request_text("window two", "two"), "window two")?;
    check_eq(second.status.as_str(), "ok", "the second window succeeds")?;
    let stale = window_one.resolve_text(&first, "one");
    check_eq(stale.status.as_str(), "stale", "the older window's answer is discarded")?;

    let mut api = Api::new();
    api.set_hidden(true);
    let mut hidden = surface(&mut api, "hidden", fast_limits(), "local", 0.0);
    let outcome = complete(hidden.request_text("x", "x"), "hidden tab")?;
    check_eq(outcome.status.as_str(), "hidden", "hidden tabs start no request")
}

#[test]
fn budgets_backoff_and_bounds() -> Result<(), String> {
    let mut api = Api::new();
    let limits = Limits {
        min_interval_ms: 0.0,
        requests_per_minute: 2,
        requests_per_session: 10,
        ..Limits::default()
    };
    let mut budget = surface(&mut api, "budget", limits, "local", 0.0);
    check_eq(complete(budget.request_text("1", "a"), "budget one")?.status.as_str(), "ok", "first request")?;
    check_eq(complete(budget.request_text("2", "b"), "budget two")?.status.as_str(), "ok", "second request")?;
    check_eq(complete(budget.request_text("3", "c"), "budget three")?.status.as_str(), "budget", "minute budget stops")?;
    budget.set_now(60001.0);
    check_eq(complete(budget.request_text("4", "d"), "budget four")?.status.as_str(), "ok", "budget recovers")?;

    let mut api = Api::new();
    let limits = Limits {
        min_interval_ms: 0.0,
        requests_per_minute: 1,
        ..Limits::default()
    };
    let mut docs = surface(&mut api, "entity-chat:docs", limits.clone(), "person-1", 0.0);
    let mut sheet = surface(&mut api, "entity-chat:sheet", limits, "person-1", 0.0);
    check_eq(complete(docs.request_text("one", "a"), "shared docs")?.status.as_str(), "ok", "docs request")?;
    check_eq(
        complete(sheet.request_text("two", "b"), "shared sheet")?.status.as_str(),
        "budget",
        "two app surfaces share the same per-user budget",
    )?;

    let mut api = Api::new();
    let limits = Limits {
        min_interval_ms: 0.0,
        backoff_ms: 100.0,
        max_backoff_ms: 1000.0,
        ..Limits::default()
    };
    let mut backoff = surface(&mut api, "backoff", limits, "local", 0.0);
    let failed = complete(backoff.request_error("x"), "failing request")?;
    check_eq(failed.status.as_str(), "error", "a failed request reports error")?;
    check_eq(backoff.budget_failures(), 1, "the failure is counted")?;
    check_eq(
        complete(backoff.request_text("x", "ok"), "backoff request")?.status.as_str(),
        "backoff",
        "the surface backs off before retrying",
    )?;
    backoff.set_now(101.0);
    check_eq(
        complete(backoff.request_text("x", "ok"), "recovered request")?.status.as_str(),
        "ok",
        "the backoff recovers",
    )?;
    check_eq(backoff.budget_failures(), 0, "a success resets the error count")?;

    let mut api = Api::new();
    let limits = Limits {
        min_interval_ms: 0.0,
        max_input: 240,
        max_output: 20,
        ..Limits::default()
    };
    let mut bounds = surface(&mut api, "bounds", limits, "local", 0.0);
    let long_prompt = "y".repeat(500);
    let long_answer = "z".repeat(500);
    let result = complete(bounds.request_text(&long_prompt, &long_answer), "bounded request")?;
    check_eq(
        bounds.last_provider_input.chars().count(),
        240,
        "the provider receives a bounded prefix",
    )?;
    check_eq(result.value.chars().count(), 20, "the returned continuation is bounded")?;

    let mut api = Api::new();
    let mut list = surface(&mut api, "list", fast_limits(), "local", 0.0);
    let listed = complete(
        list.request_list(
            "context",
            vec![
                " one ".to_string(),
                "one".to_string(),
                "<b>two</b>".to_string(),
                String::new(),
            ],
        ),
        "list output",
    )?;
    check_eq(listed.status.as_str(), "ok", "list output succeeds")?;
    check_eq(
        listed.values.join("|"),
        "one|b two /b".to_string(),
        "list output is validated as typed suggestions",
    )
}

#[test]
fn shared_preference_undo_dismiss_and_privacy() -> Result<(), String> {
    let mut api = Api::new();
    check(api.is_enabled(), "suggestions start enabled")?;
    api.set_enabled(false, "test");
    check(!api.is_enabled(), "turn off is respected")?;
    check_eq(
        api.store_value(STORAGE_KEY),
        Some("0".to_string()),
        "the shared preference stores off",
    )?;
    let mut off = surface(&mut api, "off", Limits::default(), "local", 0.0);
    check_eq(
        complete(off.request_text("x", "x"), "disabled surface")?.status.as_str(),
        "disabled",
        "a disabled surface makes no request",
    )?;
    api.set_enabled(true, "test");
    check_eq(
        api.store_value(STORAGE_KEY),
        Some("1".to_string()),
        "the shared preference stores on",
    )?;

    let mut api = Api::new();
    let mut undo_surface = surface(&mut api, "undo", Limits::default(), "local", 0.0);
    let value = Rc::new(RefCell::new("before".to_string()));
    let apply_value = Rc::clone(&value);
    let revert_value = Rc::clone(&value);
    let edit = Edit {
        apply: Box::new(move || {
            *apply_value.borrow_mut() = "after".to_string();
            true
        }),
        revert: Box::new(move || {
            *revert_value.borrow_mut() = "before".to_string();
        }),
        label: "question".to_string(),
    };
    check(undo_surface.apply(edit), "apply succeeds")?;
    check_eq(value.borrow().as_str(), "after", "apply changes the value")?;
    check(undo_surface.can_undo(), "apply records one undo")?;
    check(undo_surface.undo(), "undo runs once")?;
    check_eq(value.borrow().as_str(), "before", "undo reverts the value")?;
    check(!undo_surface.can_undo(), "the undo stack does not replay twice")?;
    check(!undo_surface.undo(), "a second undo is a no-op")?;

    let mut dismiss_surface = surface(&mut api, "dismiss", Limits::default(), "local", 0.0);
    let _pending = pending(dismiss_surface.request_deferred("x"), "dismiss request")?;
    check(dismiss_surface.is_active(), "the request is active before dismiss")?;
    check(dismiss_surface.dismiss(), "dismiss cancels the request")?;
    check(!dismiss_surface.is_active(), "dismiss clears active")?;
    check(!dismiss_surface.can_undo(), "dismiss records no edit")?;

    let mut api = Api::new();
    let mut events_surface = surface(&mut api, "events", fast_limits(), "local", 0.0);
    let _ = complete(
        events_surface.request_text("private prompt text", "private output text"),
        "privacy request",
    )?;
    let serialized = serde_json::to_string(&api.events())
        .map_err(|error| format!("cannot serialize events: {error}"))?;
    check(
        !serialized.contains("private prompt text"),
        "the prompt never leaves the surface",
    )?;
    check(
        !serialized.contains("private output text"),
        "the model output never leaves the surface",
    )?;
    check(
        serialized.contains("\"request\""),
        "the request count/status is recorded",
    )?;
    check(
        api.events().iter().any(|event| {
            event
                .get("latencyMs")
                .map(|value| value.is_number())
                .unwrap_or(false)
        }),
        "latency is recorded without the request content",
    )?;
    let _ = suite(&repo_root(), "js/inline-suggestions.js")?;
    Ok(())
}
