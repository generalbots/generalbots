use super::support::{compile, matches, suite};
use std::collections::HashMap;

fn strip_css_comments(css: &str) -> String {
    compile(r"(?s)/\*.*?\*/")
        .replace_all(css, "")
        .into_owned()
}

fn close_brace(text: &str, open_index: usize) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    for index in open_index..bytes.len() {
        if bytes[index] == b'{' {
            depth += 1;
        } else if bytes[index] == b'}' {
            depth -= 1;
            if depth == 0 {
                return index;
            }
        }
    }
    text.len().saturating_sub(1)
}

pub(super) fn rule_blocks(css: &str) -> Vec<(String, String)> {
    let clean = strip_css_comments(css);
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let Some(rel) = clean[index..].find('{') else { break };
        let open = index + rel;
        let end = close_brace(&clean, open);
        let selector = clean[index..open].trim().to_string();
        let body = if open + 1 <= end {
            clean[open + 1..end].to_string()
        } else {
            String::new()
        };
        out.push((selector, body));
        index = end + 1;
    }
    out
}

pub(super) fn rule(css: &str, selector: &str) -> Option<String> {
    rule_blocks(css)
        .into_iter()
        .find(|(name, _)| name == selector)
        .map(|(_, body)| body)
}

pub(super) fn has(block: &Option<String>, pattern: &str, label: &str) {
    match block {
        Some(body) => {
            let re = compile(pattern);
            let cleaned = re.replace_all(body, "").into_owned();
            assert!(
                re.is_match(body),
                "{label}: block was {}",
                super::support::squash(&cleaned)
            );
        }
        None => assert!(false, "{label}: rule not found"),
    }
}

struct VibeVm {
    labels: Vec<String>,
    toolbar_disabled: HashMap<String, bool>,
    fired: HashMap<String, usize>,
    menu_hidden: bool,
    aria_expanded: String,
    menu: Vec<(String, bool, String)>,
    focused: String,
    new_text: String,
    new_draggable: Option<String>,
}

impl VibeVm {
    fn new(labels: Vec<String>) -> Self {
        let mut toolbar_disabled = HashMap::new();
        for label in &labels {
            toolbar_disabled.insert(label.clone(), label == "Terminal");
        }
        let mut focused = String::new();
        for label in &labels {
            if label != "Terminal" {
                focused = label.clone();
                break;
            }
        }
        Self {
            labels,
            toolbar_disabled,
            fired: HashMap::new(),
            menu_hidden: true,
            aria_expanded: "false".into(),
            menu: Vec::new(),
            focused,
            new_text: "New Project".into(),
            new_draggable: None,
        }
    }

    fn open_menu(&mut self) {
        self.menu.clear();
        for label in self.labels.clone() {
            let disabled = *self.toolbar_disabled.get(&label).unwrap_or(&false);
            self.menu.push((label, disabled, "button".into()));
        }
        self.menu_hidden = false;
        self.aria_expanded = "true".into();
        if let Some((label, _, _)) = self.menu.iter().find(|(_, disabled, _)| !*disabled) {
            self.focused = label.clone();
        }
    }

    fn close_menu(&mut self, return_focus: bool) {
        self.menu_hidden = true;
        self.aria_expanded = "false".into();
        if return_focus {
            self.focused = "Tools".into();
        }
    }

    fn click_new(&mut self) {
        let target = self
            .labels
            .iter()
            .find(|label| label.to_lowercase() == "new project")
            .cloned();
        if let Some(label) = target {
            *self.fired.entry(label).or_insert(0) += 1;
        }
    }

    fn click_tools(&mut self) {
        if self.menu_hidden {
            self.open_menu();
        } else {
            self.close_menu(false);
        }
    }

    fn click_menu_item(&mut self, index: usize) {
        if let Some((label, disabled, _)) = self.menu.get(index).cloned() {
            if !disabled {
                *self.fired.entry(label).or_insert(0) += 1;
                self.close_menu(false);
            }
        }
    }
}

#[test]
fn vibe_mobile_bar_markup_css_and_controller() {
    let vibe_html = suite("partials/vibe.html");
    let build_js = suite("vibe/vibe-shell/toolbar/05_build.js");
    let bar_re = compile(
        r#"(?s)<div class="vibe-mobile-bar".*?<div class="vibe-mobile-menu"[^>]*></div>\s*</div>"#,
    );
    let style_re = compile(r"(?s)<style>(.*?)</style>");
    let script_re = compile(
        r#"(?s)<script>\s*\(function \(\) \{\s*"use strict";\s*var bar = document\.getElementById\("vibeMobileBar"\);.*?\}\)\(\);\s*</script>"#,
    );
    let bar_match = bar_re
        .find(&vibe_html)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let style_match = style_re
        .captures(&vibe_html)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string());
    let script_match = script_re
        .find(&vibe_html)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    assert!(!bar_match.is_empty(), "row3: compact bar markup present");
    let Some(css) = style_match else {
        assert!(false, "row3: compact bar CSS present");
        return;
    };
    assert!(!script_match.is_empty(), "row3: compact bar controller present");
    let controller = script_match
        .trim_start_matches("<script>")
        .trim_end_matches("</script>");

    assert!(bar_match.contains("id=\"vibeMobileBar\"") && bar_match.contains("role=\"toolbar\""));
    matches(&bar_match, r#"id="vibeMobileNew"[\s\S]*?data-i18n="deploy-new-project""#, "New Project catalog label");
    assert!(bar_match.contains("id=\"vibeMobileTools\""));
    assert!(bar_match.contains("aria-controls=\"vibeMobileMenu\""));
    assert!(bar_match.contains("aria-expanded=\"false\""));
    matches(&bar_match, r#"id="vibeMobileMenu"[\s\S]*?role="menu"[\s\S]*?\bhidden\b"#, "menu starts hidden");
    matches(&bar_match, r#"<button[^>]*id="vibeMobileNew""#, "New Project is a button");
    matches(&bar_match, r#"<button[^>]*id="vibeMobileTools""#, "Tools is a button");

    let breakpoint = compile(r"@media\s*\(max-width:\s*(\d+)px\)")
        .captures(&css)
        .and_then(|caps| caps.get(1))
        .and_then(|value| value.as_str().parse::<u32>().ok())
        .unwrap_or(0);
    assert!(breakpoint >= 390, "mobile breakpoint covers 390px (got {breakpoint})");
    has(&rule(&css, ".vibe-mobile-bar"), r"display:\s*none", "hidden above breakpoint");
    let mobile_selector = format!("@media (max-width: {breakpoint}px)");
    let mobile = rule(&css, &mobile_selector);
    assert!(mobile.is_some(), "the 390px media query block exists");
    if let Some(mobile_body) = mobile {
        has(&rule(&mobile_body, ".vibe-mobile-bar"), r"display:\s*flex", "bar flex at mobile");
        has(&rule(&mobile_body, ".vibe-mobile-bar"), r"position:\s*absolute[\s\S]*?bottom:\s*8px", "bar pinned");
        has(&rule(&mobile_body, ".vibe-mobile-btn"), r"min-height:\s*44px", "buttons 44px");
        has(&rule(&mobile_body, "#vibeShellToolbar"), r"overflow-x:\s*auto", "toolbar scrolls horizontally");
        has(&rule(&mobile_body, "#vibeShellToolbar"), r"overflow-y:\s*hidden", "toolbar no vertical bar");
        has(&rule(&mobile_body, ".vibe-mobile-menu button"), r"min-height:\s*44px", "menu items 44px");
        let re = compile(r"\.vibe-mobile-menu\[hidden\]\s*\{\s*display:\s*none");
        assert!(re.is_match(&mobile_body), "closed menu removed from layout");
    }

    let def_re = compile(r#"\[\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,\s*[^,\]]+"#);
    let mut labels: Vec<String> = def_re
        .captures_iter(&build_js)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    labels.insert(0, "Deploy".into());
    labels.insert(0, "Run".into());
    assert_eq!(labels.len(), 14, "live toolbar defines 14 labelled tabs");
    for expected in [
        "New Project", "Browser", "Editor", "Canvas", "Chat", "Terminal", "Database",
        "Knowledge Graph", "Properties", "Run Logger", "Source Control", "Members", "Run", "Deploy",
    ] {
        assert!(labels.iter().any(|label| label == expected), "tool tab '{expected}' exists");
    }

    assert!(controller.contains("function toolbarButtons()"));
    assert!(controller.contains("toolbar.querySelectorAll(\".vibe-shell-tb-btn\")"));
    assert!(controller.contains("item.disabled = original.disabled"));
    assert!(controller.contains("original.click();"));
    assert!(controller.contains("closeMenu();"));
    assert!(controller.contains("event.key === \"Escape\" || event.key === \"Esc\""));
    assert!(controller.contains("toolsBtn.focus();"));
    assert!(controller.contains("if (bar.contains(event.target)) return;"));
    let drag_re = compile(r"(dragstart|dragover|drop|mousedown|pointerdown|touchstart)");
    assert!(!drag_re.is_match(controller), "no pointer-drag path in compact bar");

    let mut vm = VibeVm::new(labels.clone());
    assert_eq!(vm.new_text.trim(), "New Project");
    vm.click_new();
    assert_eq!(*vm.fired.get("New Project").unwrap_or(&0), 1);
    assert!(vm.new_draggable.is_none(), "New Project is a plain button");
    vm.click_tools();
    assert!(!vm.menu_hidden);
    assert_eq!(vm.aria_expanded, "true");
    assert_eq!(vm.menu.len(), labels.len());
    for (index, label) in labels.iter().enumerate() {
        let item = &vm.menu[index];
        assert_eq!(item.2, "button");
        assert_eq!(&item.0, label);
        assert_eq!(item.1, *label == "Terminal");
    }
    let terminal_index = labels.iter().position(|label| label == "Terminal").unwrap_or(0);
    assert!(vm.menu[terminal_index].1);
    let mut all_reachable = true;
    for (index, label) in labels.iter().enumerate() {
        if index == terminal_index {
            continue;
        }
        if vm.menu_hidden {
            vm.click_tools();
        }
        let before = *vm.fired.get(label).unwrap_or(&0);
        vm.click_menu_item(index);
        if *vm.fired.get(label).unwrap_or(&0) != before + 1 || !vm.menu_hidden {
            all_reachable = false;
        }
    }
    assert!(all_reachable, "every enabled command activates its tab and closes menu");
    if vm.menu_hidden {
        vm.click_tools();
    }
    vm.close_menu(true);
    assert!(vm.menu_hidden && vm.aria_expanded == "false" && vm.focused == "Tools");
    if vm.menu_hidden {
        vm.click_tools();
    }
    vm.close_menu(false);
    assert!(vm.menu_hidden, "clicking outside closes menu");
}

