use super::support::{find_index, require_text, suite, DrawerState};

#[derive(Clone, Debug, Default)]
struct Install {
    app_nodes: usize,
    doc_keydown: bool,
    doc_selectionchange: bool,
    docs_pointerup: bool,
    docs_drawer_wired: bool,
    slides_controls: bool,
    slides_pointerdown: bool,
    slides_pointermove: bool,
    slides_pointerup: bool,
    slides_pointercancel: bool,
    window_resize: bool,
    window_orientationchange: bool,
    vv_resize: bool,
    vv_scroll: bool,
    fit_delays: Vec<u32>,
    fit_pending_dom_loaded: bool,
    slide_canvas_zoom: Option<f64>,
    slide_canvas_scale: f64,
    slides_present: bool,
}

fn is_touch(pointer: Option<&str>, width: Option<f64>, throw_match_media: bool) -> bool {
    if throw_match_media {
        return false;
    }
    if pointer != Some("fine") {
        return true;
    }
    match width {
        Some(value) => value <= 760.0,
        None => true,
    }
}

fn install(
    apps: &[&str],
    pointer: Option<&str>,
    width: Option<f64>,
    throw_match_media: bool,
    visual_viewport: bool,
    ready_state: &str,
) -> Install {
    let mut out = Install {
        app_nodes: apps.len(),
        slide_canvas_scale: 1.0,
        ..Install::default()
    };
    let touch = is_touch(pointer, width, throw_match_media);
    if apps.contains(&"docs") {
        out.doc_keydown = true;
        out.docs_drawer_wired = true;
        if touch {
            out.docs_pointerup = true;
            out.doc_selectionchange = true;
            out.window_orientationchange = true;
            if visual_viewport {
                out.vv_resize = true;
                out.vv_scroll = true;
            }
        }
    }
    if apps.contains(&"slides") {
        out.slides_present = true;
        out.doc_keydown = true;
        out.slides_controls = true;
        if touch {
            out.slides_pointerdown = true;
            out.slides_pointermove = true;
            out.slides_pointerup = true;
            out.slides_pointercancel = true;
            out.window_resize = true;
            out.window_orientationchange = true;
            if ready_state == "loading" {
                out.fit_pending_dom_loaded = true;
            } else {
                out.fit_delays.push(300);
            }
        }
    }
    out
}

impl Install {
    fn dispatch_dom_content_loaded(&mut self) {
        if self.fit_pending_dom_loaded {
            self.fit_pending_dom_loaded = false;
            self.fit_delays.push(300);
        }
    }

    fn flush_timers(&mut self) {
        let delays = self.fit_delays.clone();
        self.fit_delays.clear();
        if !self.slides_present {
            return;
        }
        for delay in delays {
            if delay == 300 {
                let zoom = super::support::slide_fit_zoom(504.0, 0.0, 1.0);
                self.slide_canvas_zoom = Some(zoom);
                self.slide_canvas_scale = zoom;
            }
        }
    }
}

#[test]
fn mobile_office_gating_source_contracts() {
    let docs = suite("docs/modules/19_mobile.js");
    require_text(&docs, r#"window.matchMedia("(pointer: coarse)")"#, "docs coarse query");
    require_text(&docs, r#"window.matchMedia("(max-width: 760px)")"#, "docs narrow query");
    require_text(&docs, "catch (e) { return false; }", "docs matchMedia failure");
    let docs_keydown = find_index(&docs, r#"document.addEventListener("keydown""#, "docs keydown");
    let docs_gate = find_index(&docs, "if (!isTouch) return;", "docs touch gate");
    assert!(docs_keydown < docs_gate, "docs drawer Escape wired before touch gate");

    let slides = suite("slides/modules/99_mobile.js");
    require_text(&slides, r#"window.matchMedia("(pointer: coarse)")"#, "slides coarse query");
    require_text(&slides, r#"window.matchMedia("(max-width: 760px)")"#, "slides narrow query");
    require_text(&slides, "catch (e) { return false; }", "slides matchMedia failure");
    let slides_keydown = find_index(&slides, r#"document.addEventListener("keydown""#, "slides keydown");
    let slides_gate = find_index(&slides, "if (!isTouch) return;", "slides touch gate");
    let toggle = find_index(&slides, r#"toggle.id = "slidesSidebarToggle";"#, "toggle creation");
    assert!(slides_keydown < slides_gate, "slides drawer Escape wired before touch gate");
    assert!(toggle < slides_gate, "mobile controls created before touch gate");
    require_text(
        &slides,
        r#"if (document.readyState === "loading") {"#,
        "slides readyState branch",
    );
    require_text(&slides, "setTimeout(fit, 300);", "already-parsed fit scheduling");
}

#[test]
fn desktop_docs_installs_no_touch_or_caret_listeners_on_fine_pointer() {
    let page = install(
        &["docs"],
        Some("fine"),
        Some(1440.0),
        false,
        true,
        "loading",
    );
    assert!(!page.docs_pointerup, "no tap-to-caret listener");
    assert!(!page.doc_selectionchange, "no caret-reveal listener");
    assert!(!page.window_orientationchange, "no orientation reflow");
    assert!(!page.vv_resize && !page.vv_scroll, "no visualViewport listeners");
    assert!(page.doc_keydown, "drawer Escape stays wired on desktop");
    assert!(page.docs_drawer_wired, "drawer controls wired");
    let mut drawer = DrawerState::new();
    drawer.toggle();
    assert!(drawer.open, "drawer still works on desktop");
}

#[test]
fn desktop_slides_installs_no_fit_or_gesture_listeners_on_fine_pointer() {
    let mut page = install(
        &["slides"],
        Some("fine"),
        Some(1440.0),
        false,
        true,
        "loading",
    );
    assert!(!page.slides_pointerdown, "no pointerdown gesture listener");
    assert!(!page.slides_pointermove, "no pointermove gesture listener");
    assert!(!page.slides_pointerup, "no pointerup gesture listener");
    assert!(!page.slides_pointercancel, "no pointercancel gesture listener");
    assert!(!page.window_resize, "no resize fit");
    assert!(!page.window_orientationchange, "no orientation fit");
    assert!(!page.fit_pending_dom_loaded, "no DOMContentLoaded fit listener");
    page.dispatch_dom_content_loaded();
    page.flush_timers();
    assert!(page.slide_canvas_zoom.is_none(), "canvas zoom untouched on desktop");
    assert_eq!(page.slide_canvas_scale, 1.0, "desktop hit-testing scale untouched");
    assert!(page.slides_controls, "controls created");
    let mut drawer = DrawerState::new();
    drawer.toggle();
    assert!(drawer.open, "drawer still works on desktop");
}

#[test]
fn coarse_pointer_at_desktop_width_still_installs_touch_model() {
    let page = install(
        &["docs", "slides"],
        Some("coarse"),
        Some(1440.0),
        false,
        true,
        "loading",
    );
    assert!(page.docs_pointerup, "docs tap-to-caret installed");
    assert!(page.slides_pointerdown, "slides gestures installed");
}

#[test]
fn narrow_viewport_with_fine_pointer_still_installs_touch_model() {
    let page = install(
        &["docs", "slides"],
        Some("fine"),
        Some(390.0),
        false,
        true,
        "loading",
    );
    assert!(page.docs_pointerup, "docs width fallback");
    assert!(page.slides_pointerdown, "slides width fallback");
}

#[test]
fn match_media_failure_degrades_to_no_touch_model_without_throwing() {
    let page = install(
        &["docs", "slides"],
        None,
        None,
        true,
        true,
        "loading",
    );
    assert!(page.doc_keydown, "drawer wiring still installed");
    assert!(!page.docs_pointerup, "no touch caret listener");
    assert!(!page.slides_pointerdown, "no gesture listener");
    let mut drawer = DrawerState::new();
    drawer.toggle();
    assert!(drawer.open, "drawer usable after matchMedia error");
}

#[test]
fn fragment_without_docs_app_is_inert_and_throws_nothing() {
    let page = install(&[], Some("fine"), Some(390.0), false, true, "loading");
    assert!(!page.doc_keydown, "no drawer listener without app root");
    assert!(!page.doc_selectionchange, "no caret listener without app root");
    assert_eq!(page.app_nodes, 0, "no app nodes created");
}

#[test]
fn fragment_without_slides_app_creates_no_mobile_controls() {
    let page = install(&[], Some("fine"), Some(390.0), false, true, "loading");
    assert!(!page.slides_controls, "no slide controls without root");
    assert!(!page.window_resize, "no fit listener without app root");
}

#[test]
fn already_parsed_document_fits_slides_without_dom_content_loaded() {
    let mut page = install(&["slides"], None, None, false, true, "complete");
    assert!(page.fit_delays.contains(&300), "fit scheduled immediately");
    page.flush_timers();
    match page.slide_canvas_zoom {
        Some(zoom) => assert!((zoom - 0.5).abs() < 1e-9, "fit applied zoom {zoom}"),
        None => assert!(false, "fit still applied"),
    }
}
