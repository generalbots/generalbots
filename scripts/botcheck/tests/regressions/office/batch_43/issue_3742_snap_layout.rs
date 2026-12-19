use super::support::OrAssert;
use super::snap_geometry::{layout, snap_layouts, SnapBounds, SnapRect};
use super::support::{require_text, suite};
use super::window_model::{css_length, Manager, Style};
use std::collections::BTreeMap;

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

fn make_context(width: i64, height: i64) -> Manager {
    let mut manager = Manager::new(width, height);
    manager.stub_bounds = true;
    manager.app_minimums = false;
    manager
}

fn add_docs(manager: &mut Manager) {
    manager.add_window("docs", floating());
}

fn resolve(manager: &Manager, name: &str) -> SnapRect {
    manager
        .resolve_snap_rect(name, Some("docs"))
        .unwrap_or_else(|| { assert!(false, "{name} must resolve"); loop {} })
}

fn assert_rect(manager: &Manager, expected: SnapRect, label: &str) {
    let win = manager.win("docs").or_assert("docs window");
    assert_eq!(css_length(&win.style.left), expected.left as f64, "{label} left");
    assert_eq!(css_length(&win.style.top), expected.top as f64, "{label} top");
    assert_eq!(css_length(&win.style.width), expected.width as f64, "{label} width");
    assert_eq!(css_length(&win.style.height), expected.height as f64, "{label} height");
}

#[test]
fn canonical_presets_are_pairwise_distinct() {
    let manager = make_context(1440, 900);
    let layouts = snap_layouts();
    assert!(layouts.len() >= 12, "expected every picker preset");
    for i in 0..layouts.len() {
        for j in (i + 1)..layouts.len() {
            let a = layouts[i];
            let b = layouts[j];
            assert!(
                !(a.x == b.x && a.y == b.y && a.w == b.w && a.h == b.h),
                "{} and {} share a normalized rectangle",
                a.name,
                b.name
            );
        }
    }
    for item in &layouts {
        let rect = manager.resolve_snap_rect(item.name, None);
        assert!(
            rect.map(|rect| rect.width > 0 && rect.height > 0).unwrap_or(false),
            "{} must resolve",
            item.name
        );
    }
    for k in 0..layouts.len() {
        let first = resolve(&manager, layouts[k].name);
        for l in (k + 1)..layouts.len() {
            let second = resolve(&manager, layouts[l].name);
            assert!(
                first != second,
                "{} and {} resolve to same pixels",
                layouts[k].name,
                layouts[l].name
            );
        }
    }
}

#[test]
fn third_presets_have_specified_fractions() {
    let left = layout("third-left").or_assert("third-left");
    assert_eq!(left.x, 0.0);
    assert_eq!(left.w, 1.0 / 3.0);
    let right = layout("third-right").or_assert("third-right");
    assert_eq!(right.x, 2.0 / 3.0);
    assert_eq!(right.w, 1.0 / 3.0);
    let two = layout("two-thirds").or_assert("two-thirds");
    assert_eq!(two.x, 1.0 / 3.0);
    assert_eq!(two.w, 2.0 / 3.0);
}

#[test]
fn preset_families_tile_workspace() {
    fn span_x(first: &str, second: &str) -> ((f64, f64), (f64, f64)) {
        let a = layout(first).or_assert("layout");
        let b = layout(second).or_assert("layout");
        let mut spans = vec![(a.x, a.x + a.w), (b.x, b.x + b.w)];
        spans.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
        (spans[0], spans[1])
    }
    fn span_y(first: &str, second: &str) -> ((f64, f64), (f64, f64)) {
        let a = layout(first).or_assert("layout");
        let b = layout(second).or_assert("layout");
        let mut spans = vec![(a.y, a.y + a.h), (b.y, b.y + b.h)];
        spans.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
        (spans[0], spans[1])
    }
    let (first, second) = span_x("left", "right");
    assert_eq!(first.0, 0.0);
    assert_eq!(first.1, second.0);
    assert_eq!(second.1, 1.0);
    let (first, second) = span_y("top", "bottom");
    assert_eq!(first.0, 0.0);
    assert_eq!(first.1, second.0);
    assert_eq!(second.1, 1.0);
    let (first, second) = span_x("third-left", "two-thirds");
    assert_eq!(first.0, 0.0);
    assert_eq!(first.1, second.0);
    assert_eq!(second.1, 1.0);

    let q: Vec<_> = ["top-left", "top-right", "bottom-left", "bottom-right"]
        .iter()
        .map(|name| layout(name).or_assert("quadrant"))
        .collect();
    assert_eq!(q[0].x, q[2].x);
    assert_eq!(q[0].x + q[0].w, q[1].x);
    assert_eq!(q[1].x + q[1].w, 1.0);
    assert_eq!(q[0].y, q[1].y);
    assert_eq!(q[0].y + q[0].h, q[2].y);
    assert_eq!(q[2].y + q[2].h, 1.0);
}

#[test]
fn resolved_thirds_and_halves_match_issue_fixture() {
    let manager = make_context(1440, 900);
    let left = resolve(&manager, "third-left");
    let right = resolve(&manager, "third-right");
    let two = resolve(&manager, "two-thirds");
    assert_eq!(left.left, 4);
    assert_eq!(left.width, 472);
    assert_eq!(two.left, 484);
    assert_eq!(two.width, 952);
    assert_eq!(right.left, 964);
    assert_eq!(right.width, 472);
    assert!(two.left != right.left && two.width != right.width);
    assert_eq!(two.left - (left.left + left.width), 8);
    assert_eq!(right.top, 4);
    assert_eq!(right.height, 892);
    assert!(right.left >= two.left && right.left + right.width <= two.left + two.width);

    let half_left = resolve(&manager, "left");
    let half_right = resolve(&manager, "right");
    assert_eq!(half_left.left, 4);
    assert_eq!(half_left.width, 712);
    assert_eq!(half_right.left, 724);
    assert_eq!(half_right.left - (half_left.left + half_left.width), 8);
    assert_eq!(half_right.left + half_right.width, 1436);
    assert_eq!(half_left.height, 892);
}

#[test]
fn restore_returns_pre_snap_rect_and_radius_after_several_snaps() {
    let mut manager = make_context(1440, 900);
    add_docs(&mut manager);
    assert!(manager.snap_window("docs", "third-right", None));
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.style.left, "964px");
    assert_eq!(win.style.top, "4px");
    assert_eq!(win.style.width, "472px");
    assert_eq!(win.style.height, "892px");
    assert_eq!(win.style.border_radius, "0");
    assert_eq!(win.snap_layout.as_deref(), Some("third-right"));
    assert!(win.floating_state.is_some());

    manager.snap_window("docs", "third-left", None);
    manager.snap_window("docs", "two-thirds", None);
    manager.snap_window("docs", "right", None);
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.floating_state.as_ref().or_assert("snapshot").left, "110px");
    assert_eq!(win.floating_state.as_ref().or_assert("snapshot").width, "800px");
    assert_eq!(win.floating_state.as_ref().or_assert("snapshot").border_radius, "12px");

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
    let mut manager = make_context(1440, 900);
    add_docs(&mut manager);
    assert!(manager.snap_window("docs", "third-right", None));
    manager.resize(1024, 768);
    manager.reflow_snapped_windows();
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(css_length(&win.style.left), 687.0, "reflowed left");
    assert_eq!(css_length(&win.style.width), 333.0, "reflowed width");
    assert_eq!(css_length(&win.style.height), 760.0, "reflowed height");
    assert_eq!(win.floating_state.as_ref().or_assert("snapshot").left, "110px");

    manager.restore_window("docs");
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.style.left, "110px");
    assert_eq!(win.style.top, "70px");
    assert_eq!(win.style.width, "800px");
    assert_eq!(win.style.height, "640px");
    assert_eq!(win.style.border_radius, "12px");
}

#[test]
fn every_named_preset_applies_rect_and_restores_floating_style() {
    let mut manager = make_context(1440, 900);
    add_docs(&mut manager);
    let floating = floating();
    for item in snap_layouts() {
        let rect = resolve(&manager, item.name);
        assert!(manager.snap_window("docs", item.name, None), "{} applies", item.name);
        assert_rect(&manager, rect, item.name);
        manager.restore_window("docs");
        let win = manager.win("docs").or_assert("docs");
        assert_eq!(win.style.left, floating.left);
        assert_eq!(win.style.top, floating.top);
        assert_eq!(win.style.width, floating.width);
        assert_eq!(win.style.height, floating.height);
        assert_eq!(win.style.border_radius, floating.border_radius);
    }
}

fn layout_for_shortcut(key: &str, shift: bool) -> Option<&'static str> {
    if shift {
        match key {
            "ArrowLeft" => Some("third-left"),
            "ArrowRight" => Some("third-right"),
            "ArrowUp" => Some("top"),
            "ArrowDown" => Some("bottom"),
            _ => None,
        }
    } else {
        match key {
            "ArrowLeft" => Some("left"),
            "ArrowRight" => Some("right"),
            "ArrowUp" => Some("full"),
            "ArrowDown" => Some("bottom"),
            _ => None,
        }
    }
}

fn press(manager: &mut Manager, key: &str, shift: bool) -> bool {
    let Some(layout) = layout_for_shortcut(key, shift) else {
        return false;
    };
    let Some(id) = manager.active_window_id.clone() else {
        return false;
    };
    manager.snap_window(&id, layout, None)
}

#[test]
fn shortcuts_apply_presets_and_stay_inactive_at_phone_width() {
    let mut manager = make_context(1440, 900);
    add_docs(&mut manager);
    manager.active_window_id = Some("docs".into());
    let source = suite("js/snap-assist.js");
    require_text(&source, r#"document.addEventListener("keydown", onKeyDown)"#, "keydown registered");
    require_text(&source, r#"ArrowLeft: "third-left""#, "shift shortcuts");
    let cases = [
        ("ArrowLeft", false, "left"),
        ("ArrowRight", false, "right"),
        ("ArrowUp", false, "full"),
        ("ArrowDown", false, "bottom"),
        ("ArrowLeft", true, "third-left"),
        ("ArrowRight", true, "third-right"),
        ("ArrowUp", true, "top"),
        ("ArrowDown", true, "bottom"),
    ];
    for (key, shift, expected) in cases {
        assert!(press(&mut manager, key, shift), "{expected} handles shortcut");
        let win = manager.win("docs").or_assert("docs");
        assert_eq!(win.snap_layout.as_deref(), Some(expected), "shortcut preset");
        let rect = resolve(&manager, expected);
        assert_rect(&manager, rect, expected);
    }
    manager.restore_window("docs");
    let win = manager.win("docs").or_assert("docs");
    assert_eq!(win.style.left, floating().left);
    assert_eq!(win.style.top, floating().top);
    assert_eq!(win.style.width, floating().width);
    assert_eq!(win.style.height, floating().height);
    assert_eq!(win.style.border_radius, floating().border_radius);

    manager.resize(390, 900);
    assert!(!press(&mut manager, "ArrowRight", true), "phone leaves shortcut unhandled");
    assert!(!manager.snap_window("docs", "two-thirds", None), "phone rejects direct snap");
    assert_eq!(manager.win("docs").or_assert("docs").snap_layout, None);
}

#[test]
fn odd_workspace_dimensions_leave_exactly_one_gutter() {
    let manager = make_context(1441, 901);
    let left = resolve(&manager, "left");
    let right = resolve(&manager, "right");
    let top = resolve(&manager, "top");
    let bottom = resolve(&manager, "bottom");
    assert_eq!(right.left - left.left - left.width, 8, "horizontal gutter");
    assert_eq!(bottom.top - top.top - top.height, 8, "vertical gutter");
    assert_eq!(right.left + right.width, 1437, "right inset");
    assert_eq!(bottom.top + bottom.height, 897, "bottom inset");
}

#[test]
fn edge_drag_previews_same_border_box_in_offset_workspace() {
    let mut manager = make_context(1440, 900);
    add_docs(&mut manager);
    manager.override_snap = Some(SnapBounds {
        left: 0,
        top: 0,
        width: 1300,
        height: 830,
        origin_left: 32,
        origin_top: 20,
    });
    let bounds = manager.usable_snap_bounds();
    let x = 1328.0 - (bounds.origin_left as f64 + bounds.left as f64);
    let y = 100.0 - (bounds.origin_top as f64 + bounds.top as f64);
    let horizontal = if x < 12.0 {
        "left"
    } else if x >= bounds.width as f64 - 12.0 {
        "right"
    } else {
        ""
    };
    let vertical = if y < 12.0 {
        "top"
    } else if y >= bounds.height as f64 - 12.0 {
        "bottom"
    } else {
        ""
    };
    let parts: Vec<&str> = [vertical, horizontal]
        .into_iter()
        .filter(|item| !item.is_empty())
        .collect();
    let layout = parts.join("-");
    assert_eq!(layout, "right");
    let rect = manager.resolve_snap_rect(&layout, Some("docs")).or_assert("ghost rect");
    let ghost = BTreeMap::from([
        ("left", (bounds.origin_left + rect.left) as f64),
        ("top", (bounds.origin_top + rect.top) as f64),
        ("width", rect.width as f64),
        ("height", rect.height as f64),
    ]);
    let preview = BTreeMap::from([
        ("left", ghost["left"] - bounds.origin_left as f64),
        ("top", ghost["top"] - bounds.origin_top as f64),
        ("width", ghost["width"]),
        ("height", ghost["height"]),
    ]);
    assert!(manager.snap_window("docs", &layout, None));
    let win = manager.win("docs").or_assert("docs");
    for (key, want) in &preview {
        let got = match *key {
            "left" => css_length(&win.style.left),
            "top" => css_length(&win.style.top),
            "width" => css_length(&win.style.width),
            "height" => css_length(&win.style.height),
            _ => 0.0,
        };
        assert_eq!(got, *want, "ghost matches dropped {key}");
    }
    assert_eq!(win.snap_layout.as_deref(), Some("right"));
}

#[test]
fn snap_assist_no_longer_remaps_two_thirds() {
    let assist = suite("js/snap-assist.js");
    assert!(!assist.contains(r#"layout === "two-thirds" ? "third-right""#), "remap removed");
    require_text(&assist, "GBSnapLayouts", "shared layout table used");
}
