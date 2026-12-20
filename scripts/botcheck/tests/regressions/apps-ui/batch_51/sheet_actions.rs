//! Rust port of `issue_3802_sheet_advanced_actions_offline.js`.
//!
//! #3802 — the five Advanced Actions cards are JS-dispatched with one scoped
//! POST each, announced errors with Retry, per-window dialog hosts, and the
//! #3803 inspector mounts the same panel through `SheetAdvancedPanel.mount`.

use super::common::{read_repo, Checks};
use super::sheet_actions_model::{endpoint, Env, Area, ALL_ACTIONS, CARDS};
use serde_json::Value;

const MODALS_REL: &str = "botserver/crates/botsheet/src/ui_fragments/modals.rs";
const REGISTRY_REL: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/00_registry.js";
const PANELS_REL: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js";
const LOADER_REL: &str = "botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js";
const CSS_REL: &str = "botui/ui/suite/sheet/css/00_base.css";

fn advanced_fragment(source: &str) -> &str {
    match source.find("pub async fn handle_advanced_ranges_panel") {
        Some(at) => &source[at..],
        None => "",
    }
}

fn calls_to(env: &Env, url: &str) -> usize {
    env.calls.iter().filter(|call| call.url == url).count()
}

fn body_id(call: &super::sheet_actions_model::Call) -> Option<&str> {
    call.body
        .as_ref()
        .and_then(|body| body.get("id"))
        .and_then(Value::as_str)
}

fn body_worksheet(call: &super::sheet_actions_model::Call) -> Option<i64> {
    call.body
        .as_ref()
        .and_then(|body| body.get("worksheet_index"))
        .and_then(Value::as_i64)
}

pub fn check() -> Result<(), String> {
    let modals = read_repo(MODALS_REL)?;
    let registry = read_repo(REGISTRY_REL)?;
    let panels = read_repo(PANELS_REL)?;
    let loader = read_repo(LOADER_REL)?;
    let css = read_repo(CSS_REL)?;
    let mut checks = Checks::new();

    let fragment = advanced_fragment(&modals);
    checks.check(!fragment.is_empty(), "the advanced-ranges handler must exist");
    for action in CARDS {
        checks.contains(
            fragment,
            &format!("data-sheet-action=\"{action}\""),
            format!("{action} card is missing from the advanced fragment"),
        );
        checks.contains(
            &registry,
            &format!("\"{action}\": \"/suite/sheet/modals/{action}\""),
            format!("{action} has no scoped endpoint"),
        );
        checks.check(
            endpoint(action).map(|value| value.to_string())
                == Some(format!("/suite/sheet/modals/{action}")),
            format!("{action} has no scoped endpoint in the Rust model"),
        );
    }
    checks.contains(fragment, "data-sheet-action-status", "status region missing");
    checks.matches(fragment, r#"role="status""#, "status region must be a status");
    checks.matches(fragment, r#"aria-live="polite""#, "status region must be announced");
    checks.contains(fragment, "class=\"ss-action-grid\"", "named action grid missing");
    checks.rejects(fragment, r"hx-post=", "cards must not register a second HTMX dispatcher");
    checks.matches(
        &css,
        r"(?s)\.ss-action-grid.*grid-template-columns",
        "responsive grid layout missing",
    );
    checks.contains(&panels, "SheetAdvancedPanel.mount(host, html)", "the panel refresher must mount through the shared helper");
    checks.contains(&loader, "panel.mount(body, html)", "the inspector loader must mount fragments through SheetAdvancedPanel");

    let mut env = Env::new("sheet-3802", 2);
    env.mount(0, Area::Content);

    for action in CARDS {
        env.mount(0, Area::Content);
        let before = env.calls.len();
        let dispatched = env.dispatch_card(0, Area::Content, action);
        env.settle();
        checks.check(dispatched, format!("card {action} was not dispatched"));
        checks.check(
            env.calls.len() == before + 1,
            format!("card {action} did not send exactly one request"),
        );
        if let Some(call) = env.calls.last() {
            checks.check(
                call.url == format!("/suite/sheet/modals/{action}"),
                format!("wrong endpoint for {action}: {}", call.url),
            );
            checks.check(call.method == "POST", format!("{action} must POST"));
            checks.check(body_id(call) == Some("sheet-3802"), format!("{action} must send the live sheet id"));
            checks.check(body_worksheet(call) == Some(0), format!("{action} must send the live worksheet"));
        } else {
            checks.check(false, format!("{action} left no request"));
        }
        checks.check(
            env.windows[0].modal_html.contains("ss-test-dialog"),
            format!("{action} opened no dialog"),
        );
        checks.check(
            env.status(0, Area::Content).trim().is_empty(),
            format!("{action} left a stale reason"),
        );
    }

    for _ in 0..5 {
        env.mount(0, Area::Content);
    }
    let before = env.calls.len();
    env.dispatch_card(0, Area::Content, "find-replace");
    env.settle();
    checks.check(
        env.calls.len() == before + 1,
        "a refresh registered a duplicate dispatcher",
    );

    for action in CARDS {
        env.mount(0, Area::Content);
        env.fail_next();
        let before = env.calls.len();
        env.dispatch_card(0, Area::Content, action);
        env.settle();
        checks.check(
            env.calls.len() == before + 1,
            format!("{action} retried silently"),
        );
        let status = env.status(0, Area::Content).to_string();
        checks.check(!status.trim().is_empty(), format!("{action} failed without a visible reason"));
        checks.check(status.contains("offline"), format!("{action} reason does not name the failure: {status}"));
        checks.check(
            env.retry_action(0, Area::Content).as_deref() == Some(action),
            format!("{action} has no Retry control"),
        );
    }

    env.mount(0, Area::Content);
    env.set_modal_html(0, "<div id=\"unchanged\"></div>");
    env.fail_next();
    env.dispatch_card(0, Area::Content, "chart");
    env.settle();
    let status = env.status(0, Area::Content).to_string();
    checks.check(status.contains("offline"), "failure reason missing");
    checks.check(
        env.windows[0].modal_html.contains("unchanged"),
        "a failed load replaced the open dialog",
    );
    checks.check(
        env.retry_action(0, Area::Content).as_deref() == Some("chart"),
        "Retry control missing",
    );
    let before = env.calls.len();
    let retried = env.click_retry(0, Area::Content);
    env.settle();
    checks.check(retried, "Retry control was not clickable");
    checks.check(env.calls.len() == before + 1, "Retry did not send exactly one request");
    if let Some(call) = env.calls.last() {
        checks.check(call.url == "/suite/sheet/modals/chart", "Retry changed the action");
    }
    checks.check(
        env.windows[0].modal_html.contains("ss-test-dialog"),
        "Retry opened no dialog",
    );
    checks.check(
        env.status(0, Area::Content).trim().is_empty(),
        "Retry left the failure reason visible",
    );

    env.mount(0, Area::Content);
    env.http_status(503);
    env.dispatch_card(0, Area::Content, "print-preview");
    env.settle();
    checks.check(
        env.status(0, Area::Content).contains("HTTP 503"),
        "HTTP failure reason missing",
    );
    checks.check(
        env.retry_action(0, Area::Content).as_deref() == Some("print-preview"),
        "HTTP failure has no Retry",
    );

    env.mount(0, Area::Content);
    env.mount(1, Area::Content);
    env.clear_modal(0);
    env.clear_modal(1);
    let before = env.calls.len();
    env.dispatch_card(1, Area::Content, "data-validation");
    env.settle();
    checks.check(env.calls.len() == before + 1, "second window sent no request");
    checks.check(
        env.windows[1].modal_html.contains("ss-test-dialog"),
        "second window did not open its own dialog",
    );
    checks.check(env.windows[0].modal_html.is_empty(), "second window wrote into the first window");

    env.mount(0, Area::Content);
    env.add_card(0, Area::Content, "not-available", "Unavailable tool");
    let before = env.calls.len();
    env.dispatch_card(0, Area::Content, "not-available");
    env.settle();
    checks.check(env.calls.len() == before, "an unavailable card sent a request");
    let status = env.status(0, Area::Content).to_string();
    checks.check(status.contains("Not available"), "unavailable card gave no reason");
    checks.check(status.contains("Unavailable tool"), "unavailable reason omits the card name");

    env.mount(0, Area::Content);
    let grid_before = env.content_html(0).to_string();
    env.open_drawer_advanced(0);
    env.settle();
    checks.check(
        env.windows[0].drawer_body.html.contains("ss-advanced-actions"),
        "the advanced panel did not mount in the inspector",
    );
    checks.check(env.bound(0, Area::Drawer), "#sheet-panel-drawer-body has no delegated card dispatcher");
    checks.check(
        env.content_html(0) == grid_before,
        "the inspector replaced the grid content",
    );
    for action in ALL_ACTIONS {
        let count = env
            .windows[0]
            .drawer_body
            .actions
            .iter()
            .filter(|name| name.as_str() == action)
            .count();
        checks.check(count == 1, format!("{action} card is missing from the inspector"));
    }

    for action in ALL_ACTIONS {
        env.clear_modal(0);
        let url = format!("/suite/sheet/modals/{action}");
        let before = calls_to(&env, &url);
        env.dispatch_card(0, Area::Drawer, action);
        env.settle();
        let after = calls_to(&env, &url);
        checks.check(
            after == before + 1,
            format!("{action} did not send exactly one modal request"),
        );
        if let Some(call) = env.calls.last() {
            checks.check(call.method == "POST", format!("{action} must POST"));
            checks.check(
                body_id(call) == Some("sheet-3802"),
                format!("{action} must send the live sheet id"),
            );
        }
        checks.check(
            env.modal_dialog_count(0) == 1,
            format!("{action} did not open exactly one modal"),
        );
    }

    let before = env.calls.len();
    env.dispatch_card(0, Area::Drawer, "chart");
    env.dispatch_card(0, Area::Drawer, "chart");
    env.settle();
    checks.check(env.calls.len() == before + 1, "a double click sent two requests");

    for _ in 0..3 {
        env.open_drawer_advanced(0);
        env.settle();
    }
    checks.check(env.bound(0, Area::Drawer), "the dispatcher was lost on remount");
    checks.check(
        env.listeners(0, Area::Drawer) == 1,
        "a remount installed a second delegated listener",
    );
    env.clear_modal(0);
    let before = env.calls.len();
    env.dispatch_card(0, Area::Drawer, "chart");
    env.settle();
    checks.check(
        env.calls.len() == before + 1,
        "a remount registered a duplicate dispatcher",
    );

    env.close_drawer(0);
    env.settle();
    checks.check(!env.bound(0, Area::Drawer), "the dispatcher survived close");
    checks.check(
        super::common::strip_tags(&env.windows[0].drawer_body.html).trim().is_empty(),
        "the closed inspector kept its panel",
    );
    env.set_raw_panel(0, Area::Drawer, &ALL_ACTIONS);
    let before = env.calls.len();
    env.dispatch_card(0, Area::Drawer, "find-replace");
    env.settle();
    checks.check(env.calls.len() == before, "a click still dispatched after close");

    env.open_drawer_advanced(0);
    env.settle();
    checks.check(env.bound(0, Area::Drawer), "reopen did not restore the dispatcher");
    checks.check(
        env.listeners(0, Area::Drawer) == 1,
        "reopen left more than one delegated listener",
    );
    env.clear_modal(0);
    let before = env.calls.len();
    env.dispatch_card(0, Area::Drawer, "ai");
    env.settle();
    checks.check(
        env.calls.len() == before + 1,
        "reopen produced a duplicate or missing request",
    );
    checks.check(
        env.modal_dialog_count(0) == 1,
        "reopen did not open exactly one modal",
    );

    checks.finish("issue_3802_sheet_advanced_actions")
}
