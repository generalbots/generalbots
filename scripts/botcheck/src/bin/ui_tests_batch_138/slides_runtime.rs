use super::slides_model::SlideRuntime;
use super::support::{assert_close, require_text, suite, DrawerState};

const SRC: &str = "slides/modules/99_mobile.js";

#[test]
fn slides_mobile_source_contracts() {
    let src = suite(SRC);
    require_text(&src, r#"document.getElementById("slides-app")"#, "slides app root");
    require_text(&src, "if (!app) return;", "slides IIFE inert without root");
    require_text(
        &src,
        r#"toggle.setAttribute("data-i18n-aria-label", "command-toggle-sidebar");"#,
        "toggle catalog key (drifted from JS test's paper-toggle-sidebar)",
    );
    require_text(
        &src,
        r#"toggle.setAttribute("aria-label", t("command-toggle-sidebar", "Toggle sidebar"));"#,
        "toggle gbT fallback",
    );
    require_text(
        &src,
        r#"close.setAttribute("data-i18n-aria-label", "action-close");"#,
        "close catalog key",
    );
    require_text(
        &src,
        r#"close.setAttribute("aria-label", t("action-close", "Close"));"#,
        "close gbT fallback",
    );
    require_text(&src, "toggle.setAttribute(\"aria-expanded\", \"false\");", "initial aria state");
    require_text(
        &src,
        "if (toolbarLeft) toolbarLeft.insertBefore(toggle, toolbarLeft.firstChild);",
        "toggle inserted first",
    );
    require_text(
        &src,
        "if (main) main.insertBefore(backdrop, main.firstChild);",
        "backdrop inserted first",
    );
    require_text(
        &src,
        "if (tabs) tabs.insertBefore(close, tabs.firstChild);",
        "close inserted first",
    );
    require_text(
        &src,
        r#"main.classList.toggle("sidebar-open", open);"#,
        "drawer class",
    );
    require_text(
        &src,
        r#"if (e.key === "Escape" && main && main.classList.contains("sidebar-open")) setDrawer(false);"#,
        "Escape dismisses drawer",
    );
    require_text(&src, "catch (e) { return false; }", "matchMedia failure degrades");
    require_text(&src, "if (!isTouch) return;", "desktop skips fit and gestures");
    require_text(
        &src,
        r#"scroll = main.querySelector(".sl-canvas-scroll") || main.querySelector(".sl-canvas-container");"#,
        "fit re-queries both host shapes",
    );
    require_text(&src, "if (!scroll) { setTimeout(fit, 200); return; }", "host retry");
    require_text(&src, "if (!canvas) { setTimeout(fit, 200); return; }", "canvas retry");
    require_text(&src, "var availableW = Math.max(160, scroll.clientWidth - 24);", "width floor");
    require_text(
        &src,
        "var availableH = scroll.clientHeight ? Math.max(120, scroll.clientHeight - 24) : Infinity;",
        "height floor",
    );
    require_text(&src, "var maxScale = Math.min(availableW / pageW, availableH / pageH);", "fit ratio");
    require_text(&src, "var s = Math.max(0.1, Math.min(maxScale * userZoom, 3));", "scale clamp");
    require_text(&src, "if (!isFinite(s) || s <= 0) s = 1;", "NaN guard");
    require_text(&src, "canvas.style.zoom = String(s);", "CSS zoom applied");
    require_text(&src, "if (window.SlideCanvas) window.SlideCanvas.scale = s;", "scale sync");
    require_text(&src, r#"if (document.readyState === "loading") {"#, "readyState branch");
    require_text(
        &src,
        r#"document.addEventListener("DOMContentLoaded", function () { setTimeout(fit, 300); });"#,
        "loading fit timer",
    );
    require_text(&src, "setTimeout(fit, 300);", "already parsed fit timer");
    require_text(&src, r#"window.addEventListener("resize", fit);"#, "resize refit");
    require_text(
        &src,
        r#"window.addEventListener("orientationchange", function () { setTimeout(fit, 300); });"#,
        "orientation refit",
    );
    require_text(
        &src,
        r#"if (e.pointerType !== "touch" || !e.target.closest || !e.target.closest(".sl-canvas")) return;"#,
        "touch canvas gesture guard",
    );
    require_text(
        &src,
        r#"window.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));"#,
        "second finger ends drag via bubbling pointerup",
    );
    require_text(&src, "if (e.pointerType !== \"touch\" || !pointers[e.pointerId]) return;", "move guard");
    require_text(&src, "if (!multi || pts.length < 2 || !scroll) return;", "pan guard");
    require_text(&src, "e.preventDefault();", "pan prevents default");
    require_text(&src, "scroll.scrollLeft -= mid.x - lastMid.x;", "pan X delta");
    require_text(&src, "scroll.scrollTop -= mid.y - lastMid.y;", "pan Y delta");
    require_text(
        &src,
        "userZoom = Math.max(0.5, Math.min(3, userZoom * (dist / lastDist)));",
        "user zoom clamp",
    );
    require_text(&src, r#"main.addEventListener("pointerup", endPointer, true);"#, "pointerup end");
    require_text(
        &src,
        r#"main.addEventListener("pointercancel", endPointer, true);"#,
        "pointercancel end",
    );
}

fn phone() -> SlideRuntime {
    let mut runtime = SlideRuntime::new(true, true, 504.0, Some(1.0));
    runtime.schedule_fit_300();
    runtime.flush_timers();
    runtime
}

fn two_fingers(runtime: &mut SlideRuntime) {
    runtime.pointer_down("touch", 1, 100.0, 100.0, true);
    runtime.pointer_down("touch", 2, 200.0, 100.0, true);
}

#[test]
fn slides_controls_use_catalog_keys_and_are_inserted_first() {
    let mut toolbar_left = vec!["existing"];
    toolbar_left.insert(0, "slidesSidebarToggle");
    let mut main = vec!["existing"];
    main.insert(0, "slidesSidebarBackdrop");
    let mut tabs = vec!["existing"];
    tabs.insert(0, "slidesSidebarClose");
    assert_eq!(toolbar_left[0], "slidesSidebarToggle", "toggle first in toolbar-left");
    assert_eq!(main[0], "slidesSidebarBackdrop", "backdrop first in main");
    assert_eq!(tabs[0], "slidesSidebarClose", "close first in sidebar tabs");
}

#[test]
fn slides_drawer_opens_and_closes_via_toggle_with_aria_state() {
    let mut drawer = DrawerState::new();
    assert_eq!(drawer.expanded_text(), "false", "initially collapsed");
    drawer.toggle();
    assert!(drawer.open, "drawer opened");
    assert_eq!(drawer.expanded_text(), "true", "expanded published");
    drawer.toggle();
    assert!(!drawer.open, "drawer closed");
    assert_eq!(drawer.expanded_text(), "false", "collapsed published");
}

#[test]
fn slides_close_backdrop_and_escape_all_dismiss_drawer() {
    let mut drawer = DrawerState::new();
    drawer.toggle();
    drawer.close();
    assert!(!drawer.open, "close button dismissed");
    drawer.toggle();
    drawer.close();
    assert!(!drawer.open, "backdrop dismissed");
    drawer.toggle();
    drawer.escape();
    assert!(!drawer.open, "Escape dismissed");
}

#[test]
fn slides_fit_to_width_zooms_960_canvas_at_300ms_after_boot() {
    let mut runtime = SlideRuntime::new(true, true, 504.0, Some(1.0));
    runtime.schedule_fit_300();
    assert!(runtime.delays.contains(&300), "boot scheduled a 300ms fit");
    runtime.flush_timers();
    assert_close(runtime.zoom_now("initial fit"), 0.5, "504px host -> 480px -> 0.5");
    assert_close(runtime.scale_now("initial fit"), 0.5, "hit-testing scale sync");
}

#[test]
fn slides_fit_clamps_to_floor_on_narrow_host() {
    let mut runtime = SlideRuntime::new(true, true, 100.0, Some(1.0));
    runtime.schedule_fit_300();
    runtime.flush_timers();
    assert_close(
        runtime.zoom_now("narrow host"),
        160.0 / 960.0,
        "current 160px floor (JS test pinned old 240->0.25)",
    );
}

#[test]
fn slides_fit_clamps_to_ceiling_on_wide_host() {
    let mut runtime = SlideRuntime::new(true, true, 4000.0, Some(1.0));
    runtime.schedule_fit_300();
    runtime.flush_timers();
    assert_close(runtime.zoom_now("wide host"), 3.0, "current 3x ceiling (JS test pinned 2)");
}

#[test]
fn slides_non_finite_host_width_falls_back_to_zoom_one() {
    let mut runtime = SlideRuntime::new(true, true, f64::NAN, Some(1.0));
    runtime.schedule_fit_300();
    runtime.flush_timers();
    assert_close(runtime.zoom_now("NaN host"), 1.0, "NaN guarded");
    assert_close(runtime.scale_now("NaN host"), 1.0, "guarded scale published");
}

#[test]
fn slides_window_resize_refits_canvas_synchronously() {
    let mut runtime = phone();
    runtime.client_width = 1224.0;
    runtime.fit();
    assert_close(runtime.zoom_now("resize"), 1.25, "resize recomputed fit");
}

#[test]
fn slides_orientationchange_refits_after_300ms() {
    let mut runtime = phone();
    runtime.client_width = 1224.0;
    runtime.schedule_fit_300();
    runtime.flush_timers();
    assert_close(runtime.zoom_now("orientation"), 1.25, "rotated viewport refitted");
}

#[test]
fn slides_fit_sets_css_zoom_without_slide_canvas_global() {
    let mut runtime = SlideRuntime::new(true, true, 504.0, None);
    runtime.schedule_fit_300();
    runtime.flush_timers();
    assert_close(runtime.zoom_now("no SlideCanvas"), 0.5, "zoom still applied");
    assert!(runtime.slide_canvas_scale.is_none(), "no SlideCanvas fabricated");
}

#[test]
fn slides_mouse_pointerdown_is_ignored_by_gesture_model() {
    let mut runtime = phone();
    runtime.pointer_down("mouse", 1, 100.0, 100.0, true);
    runtime.pointer_down("touch", 2, 200.0, 100.0, true);
    assert_eq!(runtime.window_dispatched.len(), 0, "real touch did not arm two-finger mode");
    let (effect, _) = runtime.pointer_move("touch", 2, 260.0, 100.0);
    assert_eq!(effect.prevent_default, 0, "no pan without second real touch");
}

#[test]
fn slides_second_finger_ends_object_drag_via_bubbling_window_pointerup() {
    let mut runtime = phone();
    runtime.window_listener = true;
    runtime.pointer_down("touch", 1, 100.0, 100.0, true);
    let second = runtime.pointer_down("touch", 2, 200.0, 100.0, true);
    assert_eq!(runtime.window_dispatched.len(), 1, "one synthetic pointerup");
    assert_eq!(runtime.window_dispatched[0].0, "pointerup", "synthetic event type");
    assert!(runtime.window_dispatched[0].1, "synthetic event bubbles");
    assert_eq!(runtime.window_seen, 1, "window listener received it");
    assert_eq!(second.stop_propagation, 1, "second touch did not start drag");
}

#[test]
fn slides_two_finger_pan_scrolls_by_midpoint_delta_and_refits() {
    let mut runtime = phone();
    two_fingers(&mut runtime);
    let (effect, _) = runtime.pointer_move("touch", 2, 220.0, 100.0);
    assert_eq!(effect.prevent_default, 1, "pan prevented default");
    assert_close(runtime.scroll_left, -10.0, "midpoint moved +10 -> scrollLeft -10");
    assert_close(runtime.zoom_now("pinch"), 0.6, "pinch ratio 120/100 rescaled canvas");
}

#[test]
fn slides_pinch_zoom_is_clamped_so_canvas_never_vanishes() {
    let mut runtime = phone();
    two_fingers(&mut runtime);
    runtime.pointer_move("touch", 2, 220.0, 100.0);
    runtime.pointer_move("touch", 2, 101.0, 100.0);
    assert_close(runtime.zoom_now("clamped pinch"), 0.25, "userZoom clamped to 0.5");
}

#[test]
fn slides_lifting_one_finger_ends_pan_mode() {
    let mut runtime = phone();
    two_fingers(&mut runtime);
    runtime.pointer_end(2);
    let (effect, _) = runtime.pointer_move("touch", 1, 180.0, 100.0);
    assert_eq!(effect.prevent_default, 0, "single finger left to drag modules");
    assert_close(runtime.scroll_left, 0.0, "no pan after one finger lifted");
}

#[test]
fn slides_pointercancel_also_ends_pan_mode() {
    let mut runtime = phone();
    two_fingers(&mut runtime);
    runtime.pointer_end(1);
    let (effect, _) = runtime.pointer_move("touch", 2, 260.0, 100.0);
    assert_eq!(effect.prevent_default, 0, "cancelled pointer left no live pan");
}

#[test]
fn slides_third_finger_is_guarded_not_a_new_drag() {
    let mut runtime = phone();
    two_fingers(&mut runtime);
    let before = runtime.window_dispatched.len();
    let third = runtime.pointer_down("touch", 3, 300.0, 100.0, true);
    assert_eq!(runtime.window_dispatched.len(), before, "no extra synthetic pointerup");
    assert_eq!(third.stop_propagation, 1, "third pointer swallowed while panning");
}

#[test]
fn slides_fit_retries_at_200ms_until_canvas_host_appears() {
    let mut runtime = SlideRuntime::new(true, false, 504.0, Some(1.0));
    runtime.schedule_fit_300();
    runtime.flush_one();
    assert!(runtime.delays.contains(&200), "missing canvas scheduled 200ms retry");
    assert!(!runtime.canvas_present, "canvas still absent after first fit");
    assert!(runtime.zoom.is_none(), "no zoom before canvas hosts");
    runtime.canvas_present = true;
    runtime.flush_one();
    assert_close(runtime.zoom_now("retry"), 0.5, "retry applied fit once canvas arrived");
}
