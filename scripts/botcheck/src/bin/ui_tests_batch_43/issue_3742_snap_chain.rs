use super::support::OrAssert;
use super::support::{require_text, suite};
use super::window_model::{bounds_rect, css_length, Manager, Style};

fn floating() -> Style {
    Style {
        left: "110px".into(),
        top: "70px".into(),
        width: "800px".into(),
        height: "640px".into(),
        border_radius: "12px".into(),
        ..Style::default()
    }
}

fn scenario(width: i64, height: i64, taskbar_top: Option<i64>) -> Manager {
    let mut manager = Manager::new(width, height);
    manager.workspace = Some(bounds_rect(0.0, 0.0, width as f64, height as f64));
    manager.taskbar_top = taskbar_top;
    manager.app_minimums = true;
    manager.add_window("docs", floating());
    manager.active_window_id = Some("docs".into());
    manager
}

fn resolve(manager: &Manager, name: &str) -> (i64, i64, i64, i64) {
    let rect = manager
        .resolve_snap_rect(name, Some("docs"))
        .unwrap_or_else(|| { assert!(false, "{name} must resolve"); loop {} });
    (rect.left, rect.top, rect.width, rect.height)
}

fn style_rect(manager: &Manager) -> (f64, f64, f64, f64) {
    let win = manager.win("docs").or_assert("docs window");
    (
        css_length(&win.style.left),
        css_length(&win.style.top),
        css_length(&win.style.width),
        css_length(&win.style.height),
    )
}

fn assert_rect(manager: &Manager, expected: (i64, i64, i64, i64), label: &str) {
    let got = style_rect(manager);
    assert_eq!(got.0, expected.0 as f64, "{label} left");
    assert_eq!(got.1, expected.1 as f64, "{label} top");
    assert_eq!(got.2, expected.2 as f64, "{label} width");
    assert_eq!(got.3, expected.3 as f64, "{label} height");
}

fn press(manager: &mut Manager, key: &str, shift: bool) -> bool {
    let layout = match (key, shift) {
        ("ArrowLeft", true) => "third-left",
        ("ArrowRight", true) => "third-right",
        ("ArrowUp", true) => "top",
        ("ArrowDown", true) => "bottom",
        ("ArrowLeft", false) => "left",
        ("ArrowRight", false) => "right",
        ("ArrowUp", false) => "full",
        ("ArrowDown", false) => "bottom",
        _ => return false,
    };
    let Some(id) = manager.active_window_id.clone() else {
        return false;
    };
    manager.snap_window(&id, layout, None)
}

#[test]
fn shipped_rects_keep_right_third_distinct_and_four_pixel_insets() {
    let manager = scenario(1440, 900, None);
    let right = resolve(&manager, "third-right");
    let two = resolve(&manager, "two-thirds");
    let third = resolve(&manager, "third-left");
    assert_eq!(right, (964, 4, 472, 892));
    assert_eq!(two, (484, 4, 952, 892));
    assert_eq!(third, (4, 4, 472, 892));
    assert!(right.0 != two.0 && right.2 != two.2);
    assert!(right.0 >= two.0 && right.0 + right.2 <= two.0 + two.2);
    assert_eq!(right.1, 4, "right third top inset");
    assert_eq!(1440 - (right.0 + right.2), 4, "right third right inset");
    assert_eq!(900 - (right.1 + right.3), 4, "right third bottom inset");
    assert_eq!(two.0 - (third.0 + third.2), 8, "only gutter between thirds");
}

#[test]
fn taskbar_shrinks_snap_and_keeps_four_pixel_gap() {
    let manager = scenario(1440, 900, Some(870));
    let right = resolve(&manager, "third-right");
    assert_eq!(right.0, 964);
    assert_eq!(right.2, 472);
    assert_eq!(right.1, 4);
    assert_eq!(right.3, 862);
    assert_eq!(right.1 + right.3, 866);
}

#[test]
fn keyboard_presets_dispatch_distinct_shipped_rects() {
    let mut manager = scenario(1440, 900, None);
    let source = suite("js/snap-assist.js");
    require_text(
        &source,
        r#"document.addEventListener("keydown", onKeyDown)"#,
        "snap-assist registers keydown listener",
    );
    assert!(press(&mut manager, "ArrowRight", true));
    assert_eq!(manager.win("docs").and_then(|win| win.snap_layout.as_deref()), Some("third-right"));
    assert_rect(&manager, (964, 4, 472, 892), "keyboard right third");
    assert!(press(&mut manager, "ArrowLeft", true));
    assert_eq!(manager.win("docs").and_then(|win| win.snap_layout.as_deref()), Some("third-left"));
    assert_rect(&manager, (4, 4, 472, 892), "keyboard left third");
    assert!(press(&mut manager, "ArrowRight", false));
    assert_eq!(manager.win("docs").and_then(|win| win.snap_layout.as_deref()), Some("right"));
    assert_rect(&manager, (724, 4, 712, 892), "keyboard right half");
    assert_ne!(
        manager.win("docs").and_then(|win| win.snap_layout.as_deref()),
        Some("two-thirds")
    );
}

#[test]
fn restore_returns_pre_snap_rect_and_radius_after_several_snaps() {
    let mut manager = scenario(1440, 900, None);
    assert!(manager.snap_window("docs", "third-right", None));
    {
        let win = manager.win("docs").or_assert("docs");
        assert_eq!(win.style.border_radius, "0", "snapped radius");
        assert_eq!(win.snap_layout.as_deref(), Some("third-right"));
    }
    manager.snap_window("docs", "third-left", None);
    manager.snap_window("docs", "two-thirds", None);
    manager.snap_window("docs", "right", None);
    {
        let win = manager.win("docs").or_assert("docs");
        let saved = win.floating_state.as_ref().or_assert("floating snapshot");
        assert_eq!(saved.left, "110px");
        assert_eq!(saved.width, "800px");
        assert_eq!(saved.border_radius, "12px");
    }
    manager.restore_window("docs");
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.style.left, "110px");
    assert_eq!(win.style.top, "70px");
    assert_eq!(win.style.width, "800px");
    assert_eq!(win.style.height, "640px");
    assert_eq!(win.style.border_radius, "12px");
    assert_eq!(win.snap_layout, None);
    assert!(win.floating_state.is_none());
}

#[test]
fn restore_returns_saved_rect_after_viewport_resize_and_reflow() {
    let mut manager = scenario(1440, 900, None);
    assert!(manager.snap_window("docs", "third-right", None));
    manager.resize(1024, 768);
    manager.reflow_snapped_windows();
    assert_rect(&manager, (660, 4, 360, 760), "reflowed right third");
    assert_eq!(
        manager.win("docs").and_then(|win| win.floating_state.as_ref()).map(|saved| saved.left.as_str()),
        Some("110px"),
        "reflow must not overwrite snapshot"
    );
    manager.restore_window("docs");
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.style.left, "110px");
    assert_eq!(win.style.top, "70px");
    assert_eq!(win.style.width, "800px");
    assert_eq!(win.style.height, "640px");
    assert_eq!(win.style.border_radius, "12px");
}

#[test]
fn phone_sheet_keeps_fraction_and_restores_desktop_radius() {
    let mut manager = scenario(1440, 900, None);
    assert!(manager.snap_window("docs", "third-right", None));
    manager.resize(390, 844);
    manager.clamp_window_into_view("docs");
    manager.reflow_snapped_windows();
    assert!(manager.win("docs").or_assert("docs").has_class("gb-window-sheet"));
    assert_eq!(
        manager
            .win("docs")
            .and_then(|win| win.floating_state.as_ref())
            .map(|saved| saved.width.as_str()),
        Some("800px"),
        "sheet preserves floating snapshot"
    );
    manager.restore_window("docs");
    assert!(manager.win("docs").or_assert("docs").has_class("gb-window-sheet"));
    manager.resize(1440, 900);
    manager.clamp_window_into_view("docs");
    assert_rect(&manager, (110, 70, 800, 640), "desktop restore");
    assert_eq!(manager.win("docs").or_assert("docs").style.border_radius, "12px");
}

#[test]
fn shipped_clamp_keeps_snap_authoritative_and_recovers_stale_snap() {
    let mut manager = scenario(1440, 900, None);
    assert!(manager.snap_window("docs", "third-right", None));
    manager.clamp_window_into_view("docs");
    assert_rect(&manager, (964, 4, 472, 892), "authoritative snap");

    manager.resize(1024, 768);
    assert!(!manager.snap_inside_workspace("docs"), "stale snap outside workspace");
    manager.clamp_window_into_view("docs");
    let clamped = style_rect(&manager);
    assert!(clamped.0 >= 8.0 && clamped.1 >= 8.0, "stale snap clamped inside margin");
    assert!(
        clamped.0 + clamped.2 <= 1024.0 - 8.0 && clamped.1 + clamped.3 <= 760.0,
        "stale snap fits shrunken workspace"
    );
    assert_eq!(
        manager.win("docs").and_then(|win| win.snap_layout.as_deref()),
        Some("third-right")
    );

    manager.reflow_snapped_windows();
    assert_rect(&manager, (660, 4, 360, 760), "reflow after clamp");
    {
        let win = manager.win("docs").or_assert("docs");
        assert_eq!(win.style.max_height, "", "reflow drops clamp height cap");
        assert_eq!(win.style.max_width, "", "reflow drops clamp width cap");
    }
    manager.restore_window("docs");
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.style.left, "110px");
    assert_eq!(win.style.height, "640px");
    assert_eq!(win.style.max_height, "", "restore drops clamp height cap");
}

#[test]
fn restore_clamps_saved_rect_into_smaller_viewport() {
    let mut manager = scenario(1440, 900, Some(870));
    {
        let win = manager.win_mut("docs").or_assert("docs");
        win.style.left = "284px".into();
        win.style.top = "150px".into();
        win.style.width = "1240px".into();
        win.style.height = "820px".into();
    }
    assert!(manager.snap_window("docs", "right", None));
    assert_eq!(
        manager
            .win("docs")
            .and_then(|win| win.floating_state.as_ref())
            .map(|saved| saved.width.as_str()),
        Some("1240px"),
        "wide snapshot kept"
    );
    manager.resize(1000, 700);
    manager.restore_window("docs");
    let restored = style_rect(&manager);
    assert!(restored.0 >= 8.0, "restored left keeps gutter: {}", restored.0);
    assert!(restored.1 >= 8.0, "restored top keeps gutter: {}", restored.1);
    assert!(restored.0 + restored.2 <= 992.0, "restored right stays inside viewport");
    assert!(restored.1 + restored.3 <= 692.0, "restored bottom stays inside viewport");
    assert!(restored.2 <= 984.0, "restored width clamped");
    assert!(restored.3 <= 684.0, "restored height clamped");
    assert_eq!(manager.win("docs").and_then(|win| win.snap_layout.as_deref()), None);
}

#[test]
fn leaving_maximized_reclamps_previous_rect_into_current_workspace() {
    let mut manager = scenario(1600, 1000, None);
    {
        let win = manager.win_mut("docs").or_assert("docs");
        win.style.left = "200px".into();
        win.style.top = "120px".into();
        win.style.width = "1240px".into();
        win.style.height = "820px".into();
    }
    manager.toggle_maximize("docs");
    assert!(manager.win("docs").or_assert("docs").has_class("window-maximized-target"));
    manager.resize(1000, 700);
    manager.toggle_maximize("docs");
    assert!(!manager.win("docs").or_assert("docs").has_class("window-maximized-target"));
    let restored = style_rect(&manager);
    assert!(
        restored.0 >= 8.0 && restored.1 >= 8.0,
        "unmaximized origin keeps gutter: {},{}",
        restored.0,
        restored.1
    );
    assert!(restored.0 + restored.2 <= 992.0, "unmaximized right inside viewport");
    assert!(restored.1 + restored.3 <= 692.0, "unmaximized bottom inside viewport");
}
