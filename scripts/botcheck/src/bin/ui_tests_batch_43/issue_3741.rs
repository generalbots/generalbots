use super::support::OrAssert;
use super::compact_run::set_style;
use super::compact_types::{rect_of, Run};
use super::support::{matches, require_match, require_text, suite};
use std::collections::BTreeMap;

#[test]
fn phone_starts_single_app_with_switcher_and_widening_restores_rects() {
    let bounds = rect_of(0.0, 56.0, 390.0, 720.0);
    let mut run = Run::new(390.0, 844.0, bounds, &["drive", "docs"]);
    assert_eq!(run.windows.len(), 2, "both windows remain in manager");
    assert!(run.el("drive").is_some() && run.el("docs").is_some(), "both elements exist");
    assert!(run.is_compact_layout(), "390px enters compact layout");
    assert_eq!(run.dataset_gb_layout.as_deref(), Some("single"));
    let shown = run.visible();
    assert_eq!(shown.len(), 1, "exactly one app active: {shown:?}");
    let parked_id = run
        .windows
        .iter()
        .find(|rec| rec.id != shown[0])
        .map(|rec| rec.id.clone())
        .or_assert("parked window");
    let parked = run.el(&parked_id).or_assert("parked element");
    assert_eq!(parked.style.display, "none", "parked app display none");
    assert!(parked.classes.contains("gb-window-parked"), "parked class");
    assert_eq!(parked.aria_hidden.as_deref(), Some("true"), "parked aria-hidden");
    assert!(parked.inert, "parked app inert");
    let buttons = run.switcher_buttons();
    assert_eq!(buttons.len(), 2, "switcher lists both apps");
    assert!(buttons.iter().any(|button| button.selected), "active app selected");

    let saved = run.compact.as_ref().or_assert("compact state").styles.clone();
    run.resize(1280.0, 900.0, 0.0, 0.0);
    run.sync_compact_layout();
    assert!(!run.is_compact_layout(), "1280px leaves compact layout");
    assert_eq!(run.visible().len(), 2, "both apps visible again");
    run.assert_visible_style("drive", &saved["drive"], "390 to 1280");
    run.assert_visible_style("docs", &saved["docs"], "390 to 1280");
}

#[test]
fn switcher_moves_active_app_without_destroying_windows() {
    let bounds = rect_of(0.0, 56.0, 390.0, 720.0);
    let mut run = Run::new(390.0, 844.0, bounds, &["mail", "xrm"]);
    let first = run.visible()[0].clone();
    let other = run
        .switcher_buttons()
        .iter()
        .find(|button| button.app_id != first)
        .cloned()
        .or_assert("parked app switcher button");
    let other_id = other.app_id;
    assert!(run.activate_compact_window(&other_id), "switcher activates parked app");
    assert!(run.is_compact_layout(), "switcher keeps compact mode");
    assert_eq!(run.visible()[0], other_id, "clicked app becomes only active app");
    assert_eq!(run.windows.len(), 2, "switching did not destroy other app");
    assert_eq!(run.el(&first).or_assert("first").style.display, "none", "previous app parked");
    assert!(
        run.switcher_buttons()
            .iter()
            .find(|button| button.app_id == other_id)
            .map(|button| button.selected)
            .unwrap_or(false),
        "switcher marks new app"
    );
    run.toggle_minimize(&first);
    assert_eq!(run.visible()[0], first, "taskbar/dock brings parked app back");
    assert_eq!(run.el(&other_id).or_assert("other").style.display, "none", "previous app parked again");
}

#[test]
fn desktop_split_shrinks_at_390_and_restores_saved_rects_and_sides() {
    let bounds = rect_of(0.0, 0.0, 1000.0, 900.0);
    let mut run = Run::new(1280.0, 900.0, bounds, &["mail", "docs"]);
    set_style(&mut run, "mail", "4px", "4px", "492px", "884px");
    set_style(&mut run, "docs", "504px", "4px", "492px", "884px");
    let mut saved = BTreeMap::new();
    for (index, id) in ["mail", "docs"].iter().enumerate() {
        let el = run.els.get_mut(*id).or_assert("window element");
        saved.insert((*id).to_string(), el.style.clone());
        if let Some(rec) = run.windows.iter_mut().find(|rec| rec.id == *id) {
            rec.snap_layout = Some(if index == 1 { "right" } else { "left" }.into());
        }
    }
    assert!(!run.is_compact_layout(), "1280px keeps two-pane split");

    run.resize(390.0, 844.0, 0.0, 56.0);
    run.sync_compact_layout();
    assert!(run.is_compact_layout(), "split no longer fits at 390px");
    assert_eq!(run.visible().len(), 1, "one pane stays active");
    assert_eq!(run.switcher_buttons().len(), 2, "switcher offers parked pane");
    assert_eq!(run.windows.len(), 2, "parked pane not destroyed");

    run.resize(1280.0, 900.0, 0.0, 0.0);
    run.sync_compact_layout();
    assert!(!run.is_compact_layout(), "1280px leaves compact layout");
    assert_eq!(run.dataset_gb_layout, None, "single-layout marker removed");
    assert!(run.switcher.is_none(), "switcher removed");
    run.assert_visible_style("mail", &saved["mail"], "widened split");
    run.assert_visible_style("docs", &saved["docs"], "widened split");
    assert_eq!(run.windows.len(), 2, "same two apps restored");
    assert_eq!(
        run.window_rec("mail").and_then(|rec| rec.snap_layout.as_deref()),
        Some("left")
    );
    assert_eq!(
        run.window_rec("docs").and_then(|rec| rec.snap_layout.as_deref()),
        Some("right")
    );
}

#[test]
fn desktop_layout_ships_compact_css_and_module() {
    let desktop = suite("desktop.html");
    let css = suite("js/multitasking.css");
    require_text(&desktop, "09_compact_split.js", "desktop loads compact split module");
    require_match(
        &css,
        r#"\[data-gb-layout="single"\]\s*:is\(\.window-resize-grip"#,
        "single layout hides resize/snap controls",
    );
    assert!(
        matches(&css, r"(?s)\.gb-app-switcher\s*\{.*?position:\s*fixed.*?bottom:\s*calc\("),
        "switcher pinned inside viewport above taskbar"
    );
    assert!(
        matches(&css, r"(?s)\.gb-app-switcher-btn\s*\{.*?min-height:\s*44px"),
        "switcher keeps 44px targets"
    );
    let registry = suite("js/window-manager/01_registry.js");
    require_text(&registry, "LAYOUT_LIMITS", "registry publishes layout limits");
    require_text(&registry, "minPaneWidth", "registry publishes split minimums");
}
