//! Rust port of `issue_3803_sheet_advanced_inspector_offline.js`.
//!
//! #3803 — the sidebar inspector mounts the Advanced Actions fragment through
//! `SheetAdvancedPanel.mount()`, so the six cards send one POST each, remounts
//! keep one dispatcher, and closing releases it.

use super::common::{read_repo, strip_tags, Checks};
use super::sheet_actions_model::{Area, Env, ALL_ACTIONS};
use serde_json::Value;

const LOADER_REL: &str = "botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js";
const REGISTRY_REL: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/00_registry.js";
const MODALS_REL: &str = "botserver/crates/botsheet/src/ui_fragments/modals.rs";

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
    let loader = read_repo(LOADER_REL)?;
    let registry = read_repo(REGISTRY_REL)?;
    let modals = read_repo(MODALS_REL)?;
    let mut checks = Checks::new();

    let at = modals.find("pub async fn handle_advanced_ranges_panel");
    checks.check(at.is_some(), "the advanced-ranges handler must exist");
    let fragment = at.map(|index| &modals[index..]).unwrap_or("");
    for action in ALL_ACTIONS {
        checks.contains(
            fragment,
            &format!("data-sheet-action=\"{action}\""),
            format!("{action} card is missing from the shipped fragment"),
        );
        checks.contains(
            &registry,
            &format!("\"{action}\": \"/suite/sheet/modals/{action}\""),
            format!("{action} has no scoped endpoint"),
        );
    }
    checks.rejects(fragment, r"hx-post=", "cards must not register a second HTMX dispatcher");
    checks.contains(&loader, "panel.mount(body, html)", "the inspector loader must mount fragments through SheetAdvancedPanel");

    let mut env = Env::new("sheet-3803-adv", 1);
    let grid_before = env.content_html(0).to_string();

    env.open_drawer_advanced(0);
    env.settle();
    checks.check(!env.windows[0].drawer_hidden, "the inspector stayed hidden");
    checks.check(
        env.windows[0].drawer_title.contains("Advanced Actions")
            || strip_tags(&env.windows[0].drawer_body.html).contains("Advanced Actions"),
        "the advanced panel did not mount in the drawer",
    );
    checks.check(env.bound(0, Area::Drawer), "#sheet-panel-drawer-body has no delegated card dispatcher");
    checks.check(
        env.content_html(0) == grid_before,
        "the inspector wrote into the grid",
    );
    for action in ALL_ACTIONS {
        let count = env.windows[0]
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
        checks.check(
            calls_to(&env, &url) == before + 1,
            format!("{action} did not send exactly one scoped request"),
        );
        if let Some(call) = env.calls.last() {
            checks.check(call.method == "POST", format!("{action} must POST"));
            checks.check(
                body_id(call) == Some("sheet-3803-adv"),
                format!("{action} must send the live sheet id"),
            );
            checks.check(
                body_worksheet(call) == Some(0),
                format!("{action} must send the live worksheet"),
            );
        } else {
            checks.check(false, format!("{action} left no request"));
        }
        checks.check(
            env.modal_dialog_count(0) == 1,
            format!("{action} did not open exactly one modal"),
        );
    }

    for _ in 0..3 {
        env.open_drawer_advanced(0);
        env.settle();
    }
    checks.check(env.bound(0, Area::Drawer), "a remount lost the dispatcher");
    checks.check(
        env.listeners(0, Area::Drawer) == 1,
        "a remount installed a duplicate dispatcher",
    );
    env.clear_modal(0);
    let before = calls_to(&env, "/suite/sheet/modals/chart");
    env.dispatch_card(0, Area::Drawer, "chart");
    env.settle();
    checks.check(
        calls_to(&env, "/suite/sheet/modals/chart") == before + 1,
        "a remount registered a duplicate dispatcher",
    );

    env.close_drawer(0);
    env.settle();
    checks.check(env.windows[0].drawer_hidden, "the inspector did not close");
    checks.check(!env.bound(0, Area::Drawer), "the dispatcher survived close");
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
    let before = calls_to(&env, "/suite/sheet/modals/ai");
    env.dispatch_card(0, Area::Drawer, "ai");
    env.settle();
    checks.check(
        calls_to(&env, "/suite/sheet/modals/ai") == before + 1,
        "reopen produced a duplicate or missing request",
    );
    checks.check(
        env.modal_dialog_count(0) == 1,
        "reopen did not open exactly one modal",
    );
    checks.check(
        env.content_html(0) == grid_before,
        "the reopened inspector wrote into the grid",
    );

    checks.finish("issue_3803_sheet_advanced_inspector")
}
