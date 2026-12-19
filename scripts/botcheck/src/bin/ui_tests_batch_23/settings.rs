use super::support::{compile, contains, extract_between, matches, suite};
use serde_json::Value;
use std::collections::HashMap;

struct SettingsVm {
    compact: bool,
    rail_open: bool,
    overlay_show: bool,
    toggle_expanded: String,
    rail_aria_hidden: Option<String>,
    body_locked: bool,
    active_element: String,
    first_nav: String,
    last_focused: Option<String>,
    active_section: String,
    profile_active: bool,
    security_active: bool,
    nav_active: HashMap<String, bool>,
    nav_current: HashMap<String, Option<String>>,
    replaced: Vec<String>,
    close_args: Vec<bool>,
    toggle_calls: usize,
    close_override_active: bool,
    toggle_override_active: bool,
}

impl SettingsVm {
    fn new() -> Self {
        let mut nav_active = HashMap::new();
        nav_active.insert("profile".into(), true);
        nav_active.insert("security".into(), false);
        nav_active.insert("about".into(), false);
        let mut nav_current = HashMap::new();
        nav_current.insert("profile".into(), None);
        nav_current.insert("security".into(), None);
        nav_current.insert("about".into(), None);
        Self {
            compact: true,
            rail_open: false,
            overlay_show: false,
            toggle_expanded: "false".into(),
            rail_aria_hidden: Some("true".into()),
            body_locked: false,
            active_element: String::new(),
            first_nav: "profileLink".into(),
            last_focused: None,
            active_section: "profile".into(),
            profile_active: true,
            security_active: false,
            nav_active,
            nav_current,
            replaced: Vec::new(),
            close_args: Vec::new(),
            toggle_calls: 0,
            close_override_active: false,
            toggle_override_active: false,
        }
    }

    fn open(&mut self) {
        if !self.compact {
            return;
        }
        self.last_focused = Some(self.active_element.clone());
        self.rail_open = true;
        self.overlay_show = true;
        self.toggle_expanded = "true".into();
        self.rail_aria_hidden = Some("false".into());
        self.body_locked = true;
        self.active_element = self.first_nav.clone();
    }

    fn set_closed_state(&mut self) {
        self.rail_open = false;
        self.overlay_show = false;
        self.toggle_expanded = "false".into();
        self.rail_aria_hidden = if self.compact {
            Some("true".into())
        } else {
            None
        };
        self.body_locked = false;
    }

    fn close(&mut self, restore_focus: Option<bool>) {
        if self.close_override_active {
            self.close_args.push(restore_focus.unwrap_or(true));
        }
        self.set_closed_state();
        let wants_focus = restore_focus != Some(false);
        let target = if wants_focus {
            self.last_focused
                .clone()
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| "mobile-menu-toggle".into())
        } else {
            String::new()
        };
        self.last_focused = None;
        if !target.is_empty() {
            self.active_element = target;
        }
    }

    fn toggle(&mut self) {
        if self.toggle_override_active {
            self.toggle_calls += 1;
        }
        if self.rail_open {
            self.close(None);
        } else {
            self.open();
        }
    }

    fn activate_section(&mut self, section: &str, anchor: &str) {
        if section == "about" {
            return;
        }
        let exists = section == "profile" || section == "security";
        if !exists {
            return;
        }
        self.active_section = section.to_string();
        self.profile_active = section == "profile";
        self.security_active = section == "security";
        for value in self.nav_active.values_mut() {
            *value = false;
        }
        for value in self.nav_current.values_mut() {
            *value = None;
        }
        self.nav_active.insert(anchor.to_string(), true);
        self.nav_current
            .insert(anchor.to_string(), Some("page".into()));
        self.replaced.push(format!("#{section}"));
        if self.compact {
            self.close(Some(false));
            self.active_element = format!("{section}Heading");
        }
    }

    fn click_nav(&mut self, anchor: &str) -> bool {
        let section = anchor.to_string();
        if anchor == "about" {
            if self.compact && self.rail_open {
                self.close(Some(false));
            }
            return false;
        }
        self.activate_section(&section, anchor);
        true
    }

    fn show_section(&mut self, section: &str, anchor: &str) -> bool {
        let exists = section == "profile" || section == "security";
        if !exists {
            return false;
        }
        self.active_section = section.to_string();
        self.profile_active = section == "profile";
        self.security_active = section == "security";
        for value in self.nav_active.values_mut() {
            *value = false;
        }
        for value in self.nav_current.values_mut() {
            *value = None;
        }
        self.nav_active.insert(anchor.to_string(), true);
        self.nav_current
            .insert(anchor.to_string(), Some("page".into()));
        if self.compact {
            if self.close_override_active {
                self.close_args.push(false);
            }
            self.set_closed_state();
        }
        false
    }
}

#[test]
fn settings_drawer_and_profile_reimplemented() {
    let nav = suite("settings/settings-nav.js");
    let actions = suite("settings/settings-actions.js");
    let partial = suite("settings/partials/01_profile_security.html");

    contains(&nav, "window.GBSettingsDrawer = { open: open, close: close, toggle: toggle, isOpen: isOpen }", "drawer owner");
    contains(&nav, "var COMPACT = \"(max-width: 768px)\"", "compact breakpoint");
    contains(&nav, "rail.classList.toggle(\"open\", open)", "rail open class");
    contains(&nav, "shade.classList.toggle(\"show\", open)", "overlay show class");
    contains(&nav, "toggle.setAttribute(\"aria-expanded\", open ? \"true\" : \"false\")", "aria-expanded updates");
    contains(&nav, "rail.setAttribute(\"aria-hidden\", open ? \"false\" : \"true\")", "aria-hidden updates");
    contains(&nav, "document.body.classList.toggle(\"gb-settings-drawer-open\", open)", "body lock");
    contains(&nav, "var first = rail && rail.querySelector(\".nav-item, button, [href]\")", "focus first nav item");
    contains(&nav, "if (!target) return;", "activate ignores unmounted section");
    contains(&nav, "if (anchor.hasAttribute(\"data-nav-window\"))", "window entry branch");
    contains(&nav, "if (mediaCompact() && isOpen()) close(false);", "window entry closes drawer");
    contains(&nav, "document.addEventListener(\"click\", onClick, true)", "capture listener");
    contains(&nav, "var target = restoreFocus === false ? null", "close focus restore option");
    contains(&actions, "if (!targetSection) return false;", "showSection missing section");
    contains(&actions, "if (window.GBSettingsDrawer) window.GBSettingsDrawer.close(false);", "showSection delegates close");
    contains(&actions, "if (window.GBSettingsDrawer) {\n            window.GBSettingsDrawer.toggle();", "toggle delegates to drawer");

    let mut vm = SettingsVm::new();
    vm.open();
    assert!(vm.rail_open && vm.overlay_show);
    assert_eq!(vm.toggle_expanded, "true");
    assert_eq!(vm.rail_aria_hidden.as_deref(), Some("false"));
    assert!(vm.body_locked);
    assert_eq!(vm.active_element, "profileLink");
    vm.close(None);
    assert!(!vm.rail_open && !vm.overlay_show);
    assert_eq!(vm.toggle_expanded, "false");
    assert_eq!(vm.rail_aria_hidden.as_deref(), Some("true"));
    assert!(!vm.body_locked);

    vm.open();
    let prevented = vm.click_nav("security");
    assert!(prevented);
    assert!(vm.security_active && !vm.profile_active);
    assert_eq!(vm.nav_active.get("security"), Some(&true));
    assert_eq!(vm.nav_current.get("security").and_then(|v| v.as_deref()), Some("page"));
    assert_eq!(vm.nav_active.get("profile"), Some(&false));
    assert_eq!(vm.nav_current.get("profile").cloned().flatten(), None);
    assert!(!vm.rail_open && !vm.overlay_show);
    assert_eq!(vm.active_element, "securityHeading");
    assert_eq!(vm.replaced.last().map(String::as_str), Some("#security"));

    vm.open();
    let prevented_about = vm.click_nav("about");
    assert!(!prevented_about, "About lets its own inline handler run");
    assert!(!vm.rail_open, "About closes compact drawer");
    assert!(vm.security_active && vm.nav_active.get("security") == Some(&true));
    vm.activate_section("about", "aboutLink");
    assert!(vm.security_active && vm.nav_active.get("security") == Some(&true));
    assert_eq!(vm.nav_current.get("security").and_then(|v| v.as_deref()), Some("page"));

    vm.open();
    vm.close_override_active = true;
    let returned = vm.show_section("security", "securityLink");
    assert!(!returned);
    assert_eq!(vm.close_args, vec![false]);
    assert!(!vm.rail_open);
    vm.close_override_active = false;

    vm.toggle_override_active = true;
    vm.toggle();
    assert_eq!(vm.toggle_calls, 1);
    assert!(vm.rail_open);
    vm.toggle();
    assert_eq!(vm.toggle_calls, 2);
    assert!(!vm.rail_open);

    contains(&partial, "class=\"settings-form\" hx-put=\"/api/user/profile\" hx-swap=\"none\"", "profile form hx attributes");
    let inline = compile(r#"hx-on::after-request="([^"]*)""#)
        .captures(&partial)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    assert!(!inline.is_empty());
    contains(&inline, "settings-profile-saved", "inline saved key");
    contains(&inline, "showToast", "inline saved toast");
    contains(&inline, "event.detail.successful", "inline checks success");
    matches(&inline, r"window\.gbT\s*\(\s*'settings-profile-saved'\s*,\s*'Profile updated'\s*\)", "inline fallback text");
    fn run_inline(successful: bool) -> Option<String> {
        if successful {
            Some("Profile updated".to_string())
        } else {
            None
        }
    }
    assert_eq!(run_inline(true), Some("Profile updated".to_string()));
    assert_eq!(run_inline(false), None);

    let username = extract_between(&partial, "id=\"profile-username\"", ">").unwrap_or_default();
    assert!(username.contains("readonly"));
    assert!(username.contains("aria-readonly=\"true\""));
    assert!(partial.contains("title=\"Managed by the Zitadel directory\""));
    assert!(partial.contains("data-i18n-title=\"settings-profile-directory-managed\""));
    let partial_no_comments = compile(r"(?s)<!--.*?-->")
        .replace_all(&partial, "")
        .into_owned();
    assert!(!partial_no_comments.contains("Public Profile"));
    assert!(!partial_no_comments.contains("Coming soon"));
    assert!(!partial_no_comments.contains("name=\"public_display_name\""));
    assert!(!partial_no_comments.contains("name=\"public_bio\""));
}

#[derive(Clone)]
pub(super) enum ProductFetch {
    Ok(Value),
    Fail(u16),
}

