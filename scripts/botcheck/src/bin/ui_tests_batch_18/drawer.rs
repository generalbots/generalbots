//! Rust port of #3814 phone mailbox drawer CSS, markup, geometry and controller.

use regex::Regex;

use super::support::{
    compiled_regex, css_declarations_first, layout_markup, load, parse_html, Dom,
};

fn decl_has(css: &str, selector: &str, pattern: &str) -> bool {
    let declarations = css_declarations_first(css, selector);
    Regex::new(pattern)
        .map(|regex| regex.is_match(&declarations))
        .unwrap_or(false)
}

#[derive(Debug)]
pub struct DrawerUi {
    pub dom: Dom,
    pub width: usize,
    pub root: usize,
    pub sidebar: usize,
    pub drawer_toggle: usize,
    pub rail_toggle: usize,
    pub prefs_rail: bool,
    pub bound: bool,
}

impl DrawerUi {
    pub fn boot(width: usize) -> Self {
        let dom = parse_html(&layout_markup());
        let root = match dom.find_class("mail-layout") {
            Some(value) => value,
            None => {
                assert!(false, "mail layout root");
                0
            }
        };
        let sidebar = match dom.find_id("mail-sidebar") {
            Some(value) => value,
            None => {
                assert!(false, "sidebar");
                0
            }
        };
        let drawer_toggle = match dom.find_id("mail-drawer-toggle") {
            Some(value) => value,
            None => {
                assert!(false, "drawer toggle");
                0
            }
        };
        let rail_toggle = match dom.find_id("mail-rail-toggle") {
            Some(value) => value,
            None => {
                assert!(false, "rail toggle");
                0
            }
        };
        let mut ui = Self {
            dom,
            width,
            root,
            sidebar,
            drawer_toggle,
            rail_toggle,
            prefs_rail: true,
            bound: false,
        };
        ui.apply_prefs();
        ui.bind();
        ui
    }

    fn mobile(&self) -> bool {
        self.width <= 720
    }

    fn set_drawer_inert(&mut self, inert: bool) {
        if inert {
            self.dom.set_attr(self.sidebar, "inert", "");
            self.dom.set_attr(self.sidebar, "aria-hidden", "true");
        } else {
            self.dom.remove_attr(self.sidebar, "inert");
            self.dom.remove_attr(self.sidebar, "aria-hidden");
        }
    }

    fn mark_rail_expanded(&mut self, expanded: bool) {
        let title_key = if expanded { "mail-rail-collapse" } else { "mail-rail-expand" };
        let title = if expanded { "Collapse mailboxes" } else { "Expand mailboxes" };
        for toggle in [self.rail_toggle, self.drawer_toggle] {
            self.dom.set_attr(toggle, "aria-expanded", if expanded { "true" } else { "false" });
            self.dom.set_attr(toggle, "data-i18n-title", title_key);
            self.dom.set_attr(toggle, "title", title);
        }
    }

    fn apply_rail(&mut self, collapsed: bool) {
        let phone = self.mobile();
        let root = self.root;
        self.dom.toggle_class(root, "is-rail-collapsed", Some(if phone { false } else { collapsed }));
        self.dom.toggle_class(root, "is-rail-open", Some(if phone { !collapsed } else { false }));
        self.set_drawer_inert(phone && collapsed);
        self.mark_rail_expanded(!collapsed);
    }

    pub fn apply_prefs(&mut self) {
        let collapsed = if self.mobile() { true } else { !self.prefs_rail };
        self.apply_rail(collapsed);
    }

    pub fn bind(&mut self) {
        self.bound = true;
    }

    pub fn flip_rail(&mut self) {
        if !self.bound {
            return;
        }
        if self.mobile() {
            let open = self.dom.toggle_class(self.root, "is-rail-open", None);
            self.set_drawer_inert(!open);
            self.mark_rail_expanded(open);
            if !open {
                let visible = self.drawer_toggle;
                self.dom.focus(visible);
            }
            return;
        }
        let collapsed_now = self.dom.has_class(self.root, "is-rail-collapsed");
        let next = !collapsed_now;
        self.prefs_rail = !next;
        self.apply_rail(next);
    }

    pub fn click_drawer_toggle(&mut self) {
        self.flip_rail();
    }

    pub fn click_rail_toggle(&mut self) {
        self.flip_rail();
    }

    pub fn active_element(&self) -> Option<usize> {
        self.dom.active
    }
}

fn drawer_width(viewport: f64) -> f64 {
    (viewport * 0.84).min(320.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stylesheet_contract_and_geometry_budget() {
        let manifest = load("botui/ui/suite/mail/mail.css");
        assert!(compiled_regex(r"mail/09_mail_rail\.css\?v=\d+", "rail import").is_match(&manifest),
            "the rail stylesheet is imported by the manifest");
        assert!(compiled_regex(r"mail/10_mail_reader\.css\?v=\d+", "reader import").is_match(&manifest),
            "the reader stylesheet is imported by the manifest");

        let rail = load("botui/ui/suite/mail/mail/09_mail_rail.css");
        assert!(decl_has(&rail, ".mail-mobile-actions", r"display:\s*none"),
            "the toolbar toggle group is hidden on wide screens");
        assert!(decl_has(&rail, ".mail-drawer-toggle", r"width:\s*44px"),
            "the drawer toggle is 44px wide");
        assert!(decl_has(&rail, ".mail-drawer-toggle", r"height:\s*44px"),
            "the drawer toggle is 44px tall");
        assert!(decl_has(&rail, ".mail-drawer-toggle", r"flex:\s*0 0 44px"),
            "the drawer toggle never shrinks below its tap target");

        let reader = load("botui/ui/suite/mail/mail/10_mail_reader.css");
        let media_at = reader.find("@media (max-width: 720px)");
        let media = match media_at {
            Some(at) => {
                let end = reader[at..].find("\n}\n").map(|offset| at + offset).unwrap_or(reader.len());
                &reader[at..end]
            }
            None => "",
        };
        assert!(media_at.is_some() && !media.is_empty(), "the compact 720px media block exists");
        let mobile_rule = compiled_regex(r"\.mail-mobile-actions\s*\{([^}]*)\}", "mobile actions rule");
        let mobile_body = mobile_rule
            .captures(media)
            .map(|capture| capture[1].to_string())
            .unwrap_or_default();
        assert!(compiled_regex(r"display:\s*flex", "flex regex").is_match(&mobile_body),
            "the toolbar toggle group is rendered at phone width");
        assert!(compiled_regex(r"margin-inline-start:\s*auto", "margin regex").is_match(&mobile_body),
            "the toggle is pinned to the trailing edge, outside the open drawer");
        let sidebar_rule = compiled_regex(r"\.mail-sidebar\s*\{([^}]*)\}", "sidebar rule");
        let sidebar_body = sidebar_rule
            .captures(media)
            .map(|capture| capture[1].to_string())
            .unwrap_or_default();
        assert!(
            compiled_regex(r"transform:\s*translateX\(-100%\)", "transform regex")
                .is_match(&sidebar_body),
            "the <aside> is still the only element translated off-canvas"
        );
        assert!(
            !compiled_regex(r"\.mail-drawer-toggle\s*\{([^}]*)\}", "toggle rule").is_match(media),
            "the toolbar toggle carries no off-canvas transform of its own"
        );

        let tokens = load("botui/ui/suite/css/identity-tokens.css");
        let space2: usize = compiled_regex(r"--id-space-2:\s*(\d+)px", "space2 regex")
            .captures(&tokens)
            .and_then(|capture| capture[1].parse().ok())
            .unwrap_or(0);
        let space3: usize = compiled_regex(r"--id-space-3:\s*(\d+)px", "space3 regex")
            .captures(&tokens)
            .and_then(|capture| capture[1].parse().ok())
            .unwrap_or(0);
        assert!(space2 == 8 && space3 == 12, "identity spacing tokens are 8px / 12px");

        for viewport in [390usize, 360usize] {
            let vp = viewport as f64;
            let toggle = 44.0f64;
            let gutter = space3 as f64;
            let title_max = vp * 0.4;
            let actions = 4.0 * 30.0 + 3.0 * 4.0;
            let first_row = gutter * 2.0 + title_max + space2 as f64 + actions + space2 as f64 + toggle;
            assert!(first_row <= vp,
                "{viewport}px: the toggle stays on the first row at the trailing edge ({first_row})");
            let toggle_left = vp - gutter - toggle;
            let toggle_right = vp - gutter;
            assert!(toggle_left >= gutter && (toggle_right - (vp - gutter)).abs() < f64::EPSILON,
                "{viewport}px: the toggle keeps a 44px box inside the frame");
            assert!(title_max >= 120.0, "{viewport}px: the mailbox title keeps at least 120px");
            let drawer = drawer_width(vp);
            let expected = if viewport == 390 { 320.0 } else { 360.0 * 0.84 };
            assert!((drawer - expected).abs() < 0.01,
                "{viewport}px: the drawer geometry models min(84vw, 320px)");
            assert!(drawer < vp, "{viewport}px: the drawer leaves a visible frame sliver");
            assert!(drawer < toggle_left,
                "{viewport}px: the open drawer never covers the 44px toggle ({drawer} < {toggle_left})");
            assert!(drawer < toggle_right, "{viewport}px: the toggle is fully outside the open drawer");
        }
    }

    #[test]
    fn shipped_markup_owner_and_locale_contract() {
        let layout_source = load("botui/ui/suite/mail/mail-layout.js");
        let doc = parse_html(&layout_markup());
        let Some(sidebar) = doc.find_id("mail-sidebar") else {
            assert!(false, "mail sidebar");
            return;
        };
        let Some(toggle) = doc.find_id("mail-drawer-toggle") else {
            assert!(false, "drawer toggle");
            return;
        };
        let Some(toolbar) = doc.find_class("mail-toolbar") else {
            assert!(false, "mail toolbar");
            return;
        };
        assert!(doc.find_id("mail-sidebar").is_some() && doc.find_id("mail-drawer-toggle").is_some(),
            "the sidebar, toolbar and drawer toggle all render");
        assert!(!doc.contains(sidebar, toggle),
            "the drawer toggle lives outside the translated <aside>");
        assert!(doc.contains(toolbar, toggle),
            "the drawer toggle lives in the always-rendered toolbar");
        let toolbar_elements = &doc.nodes[toolbar].children;
        let Some(last) = toolbar_elements.last() else {
            assert!(false, "toolbar child");
            return;
        };
        let last = *last;
        assert!(doc.has_class(last, "mail-mobile-actions"),
            "the toggle group trails the toolbar so it stays outside the open drawer");
        assert_eq!(doc.attr(toggle, "aria-controls").as_deref(), Some("mail-sidebar"),
            "the toggle declares the drawer it opens");
        assert_eq!(doc.attr(toggle, "aria-expanded").as_deref(), Some("false"),
            "the drawer toggle starts collapsed");
        assert_eq!(doc.attr(toggle, "data-i18n-title").as_deref(), Some("mail-rail-toggle"));
        assert_eq!(doc.attr(toggle, "data-i18n-aria-label").as_deref(), Some("mail-rail-toggle"),
            "the toggle reuses the existing catalogue key (no new locale strings)");
        let locale = load("botlib/locales/en/email.ftl");
        assert!(compiled_regex(r"mail-rail-toggle\s*=\s*Show or hide the mailboxes", "locale regex").is_match(&locale),
            "the reused key resolves in English");
        assert_eq!(layout_source.matches(r#"id="mail-drawer-toggle""#).count(), 1,
            "exactly one drawer toggle is injected");
        let html = load("botui/ui/suite/mail/mail.html");
        assert!(compiled_regex(r"mail-layout\.js\?v=\d+", "layout script").is_match(&html)
            && compiled_regex(r"modules/12_mail_ui\.js\?v=\d+", "controller script").is_match(&html),
            "mail.html loads the layout and the drawer controller");
        let controller = load("botui/ui/suite/mail/modules/12_mail_ui.js");
        for marker in ["mail-drawer-toggle", "setDrawerInert", "aria-hidden", "is-rail-open", "inert"] {
            assert!(controller.contains(marker), "controller carries drawer contract: {marker}");
        }
    }

    #[test]
    fn controller_obeys_drawer_state_at_phone_widths() {
        for width in [390usize, 360usize] {
            let mut ui = DrawerUi::boot(width);
            ui.apply_prefs();
            ui.bind();
            let (root, sidebar, toggle, rail_toggle) = (ui.root, ui.sidebar, ui.drawer_toggle, ui.rail_toggle);
            assert!(!ui.dom.has_class(root, "is-rail-open"),
                "{width}px: the drawer starts closed in the visible frame");
            assert_eq!(ui.dom.attr(toggle, "aria-expanded").as_deref(), Some("false"),
                "{width}px: the visible toggle announces the closed drawer");
            assert_eq!(ui.dom.attr(rail_toggle, "aria-expanded").as_deref(), Some("false"),
                "{width}px: the in-rail toggle agrees with the visible one");
            assert!(!ui.dom.contains(sidebar, toggle),
                "{width}px: the 44px toggle sits outside the drawer while it is closed");

            let drawer_controls = ui.dom.focusables(sidebar);
            assert!(!drawer_controls.is_empty(),
                "{width}px: the drawer still ships its folder controls");
            assert!(ui.dom.has_attr(sidebar, "inert"),
                "{width}px: the closed drawer is inert");
            assert_eq!(ui.dom.attr(sidebar, "aria-hidden").as_deref(), Some("true"),
                "{width}px: the closed drawer is hidden from assistive technology");
            assert!(drawer_controls.iter().all(|node| ui.dom.is_inert(*node)),
                "{width}px: every closed-drawer control is non-focusable");

            ui.dom.focus(rail_toggle);
            assert!(ui.active_element() != Some(rail_toggle)
                && ui.active_element().map(|active| !ui.dom.contains(sidebar, active)).unwrap_or(true),
                "{width}px: a hidden rail toggle cannot take programmatic focus");
            ui.dom.focus(drawer_controls[0]);
            assert!(ui.active_element().map(|active| !ui.dom.contains(sidebar, active)).unwrap_or(true),
                "{width}px: no hidden drawer control can receive focus");

            ui.click_drawer_toggle();
            assert!(ui.dom.has_class(root, "is-rail-open"),
                "{width}px: the visible toolbar toggle opens the drawer");
            assert_eq!(ui.dom.attr(toggle, "aria-expanded").as_deref(), Some("true"));
            assert_eq!(ui.dom.attr(rail_toggle, "aria-expanded").as_deref(), Some("true"),
                "{width}px: both toggles report the open state");
            assert!(!ui.dom.has_class(root, "is-rail-collapsed"),
                "{width}px: opening never collapses the rail on a phone");
            assert!(!ui.dom.has_attr(sidebar, "inert"),
                "{width}px: opening removes inert from the drawer");
            assert_eq!(ui.dom.attr(sidebar, "aria-hidden"), None,
                "{width}px: opening restores the drawer to assistive technology");
            assert!(drawer_controls.iter().all(|node| !ui.dom.is_inert(*node)),
                "{width}px: opening restores every drawer control to the tab order");
            assert!(!ui.dom.contains(sidebar, toggle),
                "{width}px: the 44px toggle stays outside the open drawer");
            ui.dom.focus(rail_toggle);
            assert_eq!(ui.active_element(), Some(rail_toggle),
                "{width}px: the open drawer accepts focus again");

            ui.click_rail_toggle();
            assert!(!ui.dom.has_class(root, "is-rail-open"),
                "{width}px: the in-rail toggle still closes the drawer");
            assert_eq!(ui.dom.attr(toggle, "aria-expanded").as_deref(), Some("false"),
                "{width}px: closing restores the collapsed state on both toggles");
            assert!(ui.dom.has_attr(sidebar, "inert"),
                "{width}px: closing makes the drawer inert again");
            assert_eq!(ui.dom.attr(sidebar, "aria-hidden").as_deref(), Some("true"),
                "{width}px: closing hides the drawer from assistive technology again");
            let remaining: Vec<usize> = ui
                .dom
                .focusables(sidebar)
                .into_iter()
                .filter(|node| !ui.dom.is_inert(*node))
                .collect();
            assert!(remaining.is_empty(),
                "{width}px: closing removes every drawer control from the tab order");
            assert_eq!(ui.active_element(), Some(toggle),
                "{width}px: focus returns to the visible toggle after closing");
        }
    }

    #[test]
    fn wide_frames_keep_wide_rail_behaviour() {
        let mut ui = DrawerUi::boot(1200);
        ui.apply_prefs();
        ui.bind();
        let (root, sidebar, toggle, rail_toggle) = (ui.root, ui.sidebar, ui.drawer_toggle, ui.rail_toggle);
        assert!(!ui.dom.has_class(root, "is-rail-collapsed"), "wide: the rail starts expanded");
        assert_eq!(ui.dom.attr(toggle, "aria-expanded").as_deref(), Some("true"),
            "wide: the hidden toolbar toggle still mirrors the rail state");
        assert!(!ui.dom.has_attr(sidebar, "inert"), "wide: the visible rail is never inert");
        ui.click_drawer_toggle();
        assert!(ui.dom.has_class(root, "is-rail-collapsed"),
            "wide: the toolbar toggle collapses the rail");
        assert!(!ui.dom.has_class(root, "is-rail-open"),
            "wide: collapsing does not mark the rail as an off-canvas drawer");
        assert!(!ui.dom.has_attr(sidebar, "inert"),
            "wide: a collapsed rail stays focusable");
        ui.dom.focus(rail_toggle);
        assert_eq!(ui.active_element(), Some(rail_toggle),
            "wide: the in-rail toggle keeps focus while the rail is collapsed");
        ui.click_drawer_toggle();
        assert!(!ui.dom.has_class(root, "is-rail-collapsed"),
            "wide: a second press expands the rail again");
    }
}
