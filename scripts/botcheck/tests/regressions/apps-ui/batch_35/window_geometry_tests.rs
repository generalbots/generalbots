use super::*;

const EPSILON: f64 = 0.5;

fn assert_inside(env: &Env, id: &str, workspace: Rect, label: &str) {
    let rect = env.rect_for(&format!("window-{id}"));
    assert!(rect.left >= workspace.left - EPSILON, "{label} left starts before workspace");
    assert!(rect.top >= workspace.top - EPSILON, "{label} top starts above workspace");
    assert!(rect.right <= workspace.right + EPSILON, "{label} right exceeds workspace right");
    assert!(rect.bottom <= workspace.bottom + EPSILON, "{label} bottom exceeds workspace bottom");
}

fn assert_rect(env: &Env, id: &str, expected: &[(&str, f64)], label: &str) {
    let rect = env.rect_for(&format!("window-{id}"));
    for (key, value) in expected {
        let actual = match *key {
            "left" => rect.left,
            "top" => rect.top,
            "right" => rect.right,
            "bottom" => rect.bottom,
            "width" => rect.width,
            "height" => rect.height,
            _ => continue,
        };
        assert!((actual - *value).abs() <= EPSILON, "{label} {key}: expected {value}, got {actual}");
    }
}

fn live_env(taskbar: bool, inset: Option<Workspace>) -> Env {
    let workspace = inset.unwrap_or(Workspace {
        rect: rect_of(48.0, 0.0, 1232.0, 800.0),
        client_left: 0.0,
        client_top: 0.0,
        client_width: 1232.0,
        client_height: 800.0,
    });
    Env::new(Viewport { width: 1280.0, height: 800.0 }, workspace, taskbar)
}

fn direct(env: &mut Env, id: &str) {
    env.open(id, WindowOptions::default());
}

#[test]
fn workspace_keeps_sheet_and_xrm_inside_at_1280x900() {
    let viewport = Viewport { width: 1280.0, height: 900.0 };
    let ws = rect_of(0.0, 0.0, 1000.0, 900.0);
    for id in ["sheet", "xrm"] {
        let workspace = Workspace { rect: ws, client_left: 0.0, client_top: 0.0, client_width: 1000.0, client_height: 900.0 };
        let mut env = Env::new(viewport, workspace, false);
        direct(&mut env, id);
        assert_inside(&env, id, ws, &format!("{id} at 1280x900"));
    }
}

#[test]
fn compact_viewport_keeps_windows_inside_with_sheet_layout() {
    let viewport = Viewport { width: 390.0, height: 844.0 };
    let ws = rect_of(0.0, 56.0, 390.0, 720.0);
    for id in ["sheet", "xrm"] {
        let workspace = Workspace { rect: ws, client_left: 0.0, client_top: 0.0, client_width: 390.0, client_height: 720.0 };
        let mut env = Env::new(viewport, workspace, false);
        direct(&mut env, id);
        assert_inside(&env, id, ws, &format!("{id} at 390x844"));
        assert!(env.windows.get(id).is_some_and(|window| window.sheet), "{id} compact sheet layout");
    }
}

#[test]
fn clamp_shrinks_oversized_window_and_reanchors() {
    let ws = rect_of(0.0, 0.0, 1000.0, 900.0);
    let workspace = Workspace { rect: ws, client_left: 0.0, client_top: 0.0, client_width: 1000.0, client_height: 900.0 };
    let mut env = Env::new(Viewport { width: 1280.0, height: 900.0 }, workspace, false);
    direct(&mut env, "xrm");
    if let Some(window) = env.windows.get_mut("xrm") {
        window.style.width = "1240px".to_string();
        window.style.height = "820px".to_string();
        window.style.left = "180px".to_string();
        window.style.top = "120px".to_string();
    }
    env.clamp_window("xrm");
    let rect = env.rect_for("window-xrm");
    assert_inside(&env, "xrm", ws, "clamped XRM");
    assert!(rect.width <= 1000.0 - 16.0, "XRM clamped to workspace width");
    assert!(rect.right < 1200.0, "XRM no longer reaches viewport edge");
}

#[test]
fn live_menu_sheet_without_explicit_size_matches_animated_open() {
    let workspace = rect_of(48.0, 0.0, 1232.0, 800.0);
    let mut env = live_env(true, None);
    env.animating = true;
    env.open("sheet", WindowOptions::default());
    env.animating = false;
    assert_rect(
        &env,
        "sheet",
        &[("left", 56.0), ("top", 17.0), ("right", 1272.0), ("bottom", 763.0), ("width", 1216.0), ("height", 746.0)],
        "animated menu Sheet",
    );
    assert_inside(&env, "sheet", workspace, "animated menu Sheet");
}

#[test]
fn live_menu_sheet_on_maximized_chat_lands_inside_workspace() {
    let workspace = rect_of(48.0, 0.0, 1232.0, 800.0);
    let mut env = live_env(true, None);
    env.animating = true;
    env.maximize_chat();
    env.open("sheet", WindowOptions { width: Some(1240.0), height: Some(704.0), ..WindowOptions::default() });
    env.animating = false;
    assert_rect(
        &env,
        "sheet",
        &[("left", 56.0), ("top", 59.0), ("right", 1272.0), ("bottom", 763.0), ("width", 1216.0), ("height", 704.0)],
        "menu Sheet",
    );
    assert_inside(&env, "sheet", workspace, "menu Sheet");
}

#[test]
fn two_menu_windows_are_both_clamped() {
    let workspace = rect_of(48.0, 0.0, 1232.0, 800.0);
    let mut env = live_env(true, None);
    env.animating = true;
    env.maximize_chat();
    let opts = || WindowOptions { width: Some(1240.0), height: Some(704.0), ..WindowOptions::default() };
    env.open("sheet", opts());
    env.open("xrm", opts());
    env.animating = false;
    for id in ["sheet", "xrm"] {
        assert_rect(
            &env,
            id,
            &[("left", 56.0), ("top", 59.0), ("right", 1272.0), ("bottom", 763.0), ("width", 1216.0), ("height", 704.0)],
            id,
        );
        assert_inside(&env, id, workspace, id);
    }
}

#[test]
fn workspace_inset_sizes_from_client_box() {
    let workspace = rect_of(48.0, 0.0, 1232.0, 800.0);
    let inset = Workspace { rect: workspace, client_left: 10.0, client_top: 10.0, client_width: 1212.0, client_height: 780.0 };
    let mut env = live_env(false, Some(inset));
    env.open("sheet", WindowOptions::default());
    assert_rect(&env, "sheet", &[("left", 66.0), ("right", 1262.0), ("width", 1196.0), ("height", 746.0)], "inset menu Sheet");
    assert_inside(&env, "sheet", workspace, "inset menu Sheet");
}

#[test]
fn snapped_window_ends_inside_workspace() {
    let workspace = rect_of(48.0, 0.0, 1232.0, 800.0);
    let mut env = live_env(false, None);
    direct(&mut env, "xrm");
    env.snap_right("xrm");
    assert_rect(
        &env,
        "xrm",
        &[("left", 668.0), ("top", 4.0), ("right", 1276.0), ("bottom", 750.0), ("width", 608.0), ("height", 746.0)],
        "snapped XRM",
    );
    assert_inside(&env, "xrm", workspace, "snapped XRM");
}

#[test]
fn live_1363x936_issue_rectangles_end_inside_workspace() {
    let viewport = Viewport { width: 1363.0, height: 936.0 };
    let ws = rect_of(0.0, 0.0, 1363.0, 936.0);
    let workspace = Workspace { rect: ws, client_left: 0.0, client_top: 0.0, client_width: 1363.0, client_height: 936.0 };
    let mut env = Env::new(viewport, workspace, true);
    env.animating = true;
    env.maximize_chat();
    let specs = [
        ("xrm", 284.0, 150.0, 1240.0, 820.0),
        ("mail", 312.0, 178.0, 1280.0, 800.0),
        ("docs", 340.0, 206.0, 1180.0, 800.0),
    ];
    for &(id, left, top, width, height) in &specs {
        env.open(id, WindowOptions { left: Some(left), top: Some(top), width: Some(width), height: Some(height) });
    }
    env.animating = false;
    for &(id, _, _, width, height) in &specs {
        let rect = env.rect_for(&format!("window-{id}"));
        assert_inside(&env, id, ws, id);
        assert!((rect.width - width).abs() <= EPSILON, "{id} keeps width");
        assert!((rect.height - height).abs() <= EPSILON, "{id} keeps height");
        assert!(rect.left >= 8.0 - EPSILON, "{id} left gutter");
        assert!(rect.right <= 1363.0 - 8.0 + EPSILON, "{id} right gutter");
        assert!(rect.top >= 8.0 - EPSILON, "{id} top gutter");
        assert!(rect.bottom <= 936.0 - 29.0 - 8.0 + EPSILON, "{id} footer above taskbar");
    }
    assert_rect(&env, "xrm", &[("left", 115.0), ("top", 79.0), ("right", 1355.0), ("bottom", 899.0)], "XRM at 1363x936");
    assert_rect(&env, "mail", &[("left", 75.0), ("top", 99.0), ("right", 1355.0), ("bottom", 899.0)], "Mail at 1363x936");
    assert_rect(&env, "docs", &[("left", 175.0), ("top", 99.0), ("right", 1355.0), ("bottom", 899.0)], "Docs at 1363x936");
}

#[test]
fn clamp_keeps_valid_user_rectangle() {
    let ws = rect_of(0.0, 0.0, 1363.0, 936.0);
    let workspace = Workspace { rect: ws, client_left: 0.0, client_top: 0.0, client_width: 1363.0, client_height: 936.0 };
    let mut env = Env::new(Viewport { width: 1363.0, height: 936.0 }, workspace, true);
    env.open("xrm", WindowOptions { left: Some(40.0), top: Some(50.0), width: Some(900.0), height: Some(600.0) });
    assert_rect(
        &env,
        "xrm",
        &[("left", 40.0), ("top", 50.0), ("right", 940.0), ("bottom", 650.0), ("width", 900.0), ("height", 600.0)],
        "valid user rectangle",
    );
    assert_inside(&env, "xrm", ws, "valid user rectangle");
}

#[test]
fn source_contract_uses_workspace_client_box_and_transform_free_metrics() {
    let chrome = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/window-manager/03_window_chrome.js");
    let core = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/window-manager/02_class_core.js");
    assert!(core.contains("workspace.clientWidth || wRect.width"));
    assert!(core.contains("workspace.clientHeight || wRect.height"));
    assert!(chrome.contains("win.offsetWidth || rect.width"));
    assert!(chrome.contains("win.offsetHeight || rect.height"));
    assert!(chrome.contains("if (win.classList.contains(\"window-maximized-target\")) return;"));
    let snap = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/window-manager/03b_snap_geometry.js");
    assert!(snap.contains("var SNAP_GUTTER = 4;"));
    assert!(snap.contains("resolveSnapRect(layout, id)"));
}
