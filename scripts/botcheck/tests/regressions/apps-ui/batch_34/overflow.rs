use crate::apps_ui::batch_34::folder_root::dom::{Dom, Rect};
use std::collections::BTreeMap;

pub const BTN_CLASS: &str = "toolbar-overflow-btn";
pub const MENU_CLASS: &str = "toolbar-overflow-menu";
pub const ITEM_CLASS: &str = "tb-overflow-item";
pub const GROUP_CLASS: &str = "tb-overflow-group-label";

#[derive(Clone, Debug)]
pub struct OverflowOptions {
    pub app: String,
    pub roots: String,
    pub command_selector: String,
    pub more_key: String,
    pub more_fallback: String,
    pub empty_key: String,
    pub empty_fallback: String,
    pub ensure_position: bool,
    pub groups: bool,
    pub reserve_chevron: bool,
    pub type_panel: bool,
    pub layout: String,
    pub rows: i32,
    pub two_row: bool,
}

impl OverflowOptions {
    pub fn base(
        app: &str,
        roots: &str,
        command_selector: &str,
        more_key: &str,
        more_fallback: &str,
        empty_key: &str,
        empty_fallback: &str,
    ) -> Self {
        Self {
            app: app.to_string(),
            roots: roots.to_string(),
            command_selector: command_selector.to_string(),
            more_key: more_key.to_string(),
            more_fallback: more_fallback.to_string(),
            empty_key: empty_key.to_string(),
            empty_fallback: empty_fallback.to_string(),
            ensure_position: true,
            groups: true,
            reserve_chevron: true,
            type_panel: false,
            layout: app.to_string(),
            rows: 1,
            two_row: false,
        }
    }

    pub fn preset(name: &str) -> Self {
        let mut options = Self::base(
            if name.is_empty() { "toolbar" } else { name },
            "",
            "button, select, input, label, [role='button']",
            "",
            "",
            "",
            "",
        );
        options.layout = if name.is_empty() { "compactRecord".into() } else { name.to_string() };
        options.rows = if name == "twoRowEditor" { 2 } else { 1 };
        options.two_row = name == "twoRowEditor";
        options
    }
}

#[derive(Clone, Debug)]
pub struct Observer {
    pub target: usize,
    pub disconnected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverflowMetrics {
    pub visible: bool,
    pub expanded: bool,
    pub items: usize,
    pub focus_returned: bool,
}

struct EntryAction {
    dest: usize,
    disabled: bool,
    type_control: bool,
}

struct Instance {
    container: usize,
    btn: usize,
    menu: usize,
    options: OverflowOptions,
    overflow_id: String,
    observer: Option<usize>,
    panel_open: bool,
    panel_node: Option<usize>,
    entry_actions: BTreeMap<usize, EntryAction>,
    alive: bool,
}

struct CommandMeta {
    el: usize,
    index: usize,
    id: String,
    label: String,
    group_id: String,
    group_label: String,
    priority: f64,
    shortcut: String,
    checked: bool,
    disabled: bool,
    reason: String,
    permission: String,
    icon: String,
    tag: String,
    source_id: String,
}

pub struct OverflowEnv {
    pub dom: Dom,
    instances: Vec<Instance>,
    container_map: BTreeMap<usize, usize>,
    pub observers: Vec<Observer>,
    t_calls: Vec<String>,
    narrow_match: bool,
    long_label: String,
    instance_count: usize,
    doc_click_bound: bool,
    pub translations: Vec<String>,
}

fn collapse_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn shortcut_text(shortcut: &str) -> String {
    shortcut
        .split_whitespace()
        .filter(|part| !part.is_empty())
        .map(|combo| combo.replace("Control", "Ctrl").replace("Meta", "Cmd"))
        .collect::<Vec<_>>()
        .join(" / ")
}

impl OverflowEnv {
    pub fn new(long_label: &str, narrow_match: bool) -> Self {
        Self {
            dom: Dom::new(),
            instances: Vec::new(),
            container_map: BTreeMap::new(),
            observers: Vec::new(),
            t_calls: Vec::new(),
            narrow_match,
            long_label: long_label.to_string(),
            instance_count: 0,
            doc_click_bound: false,
            translations: Vec::new(),
        }
    }

    pub fn set_narrow(&mut self, narrow: bool) {
        self.narrow_match = narrow;
    }

    fn gb_t(&mut self, key: &str, fallback: &str) -> String {
        self.t_calls.push(key.to_string());
        if key == "long-command" {
            return self.long_label.clone();
        }
        if fallback.is_empty() {
            key.to_string()
        } else {
            fallback.to_string()
        }
    }

    pub fn t_calls(&self) -> &[String] {
        &self.t_calls
    }

    fn text_of(&self, el: usize) -> String {
        collapse_ws(&self.dom.text_content(el))
    }

    fn label_for(&mut self, el: usize) -> String {
        for name in ["aria-label", "title", "data-gb-field"] {
            if let Some(value) = self.dom.attr(el, name) {
                let text = collapse_ws(value);
                if !text.is_empty() {
                    return text;
                }
            }
        }
        for name in ["data-i18n-aria-label", "data-i18n-title", "data-i18n"] {
            if let Some(key) = self.dom.attr(el, name).map(|v| collapse_ws(v)) {
                if !key.is_empty() {
                    let translated = self.gb_t(&key, "");
                    if !translated.is_empty() && translated != key {
                        return collapse_ws(&translated);
                    }
                }
            }
        }
        self.text_of(el)
    }

    fn tag_of(&self, el: usize) -> String {
        self.dom.nodes[el].tag.clone()
    }

    fn inside_search(&self, el: usize) -> bool {
        let mut cursor = Some(el);
        while let Some(id) = cursor {
            if self.dom.has_class(id, "grid-search") {
                return true;
            }
            if self.dom.attr(id, "role") == Some("search") {
                return true;
            }
            if self.dom.attr(id, "data-gb-primary") == Some("true") {
                return true;
            }
            if self.dom.nodes[id].tag == "input"
                && self.dom.attr(id, "type").map(|v| v.eq_ignore_ascii_case("search")).unwrap_or(false)
            {
                return true;
            }
            cursor = self.dom.nodes[id].parent;
        }
        false
    }

    fn is_storage_field(&self, el: usize) -> bool {
        self.dom.nodes[el].tag == "input"
            && self
                .dom
                .attr(el, "type")
                .map(|value| value.eq_ignore_ascii_case("hidden"))
                .unwrap_or(false)
    }

    fn actionable_elements(&self, source: usize, selector: &str) -> Vec<usize> {
        self.dom
            .query_all(source, selector)
            .into_iter()
            .filter(|&el| {
                if self.dom.nodes[el].hidden || self.is_storage_field(el) {
                    return false;
                }
                if self.dom.has_class(el, BTN_CLASS) {
                    return false;
                }
                !self.inside_search(el)
            })
            .collect()
    }

    fn group_of(&mut self, el: usize) -> (String, String) {
        let mut cursor = Some(el);
        while let Some(id) = cursor {
            if let Some(group) = self.dom.attr(id, "data-command-group").filter(|v| !v.is_empty()) {
                let group = group.to_string();
                let label = self
                    .dom
                    .attr(id, "data-command-group-label")
                    .unwrap_or("")
                    .to_string();
                return (group, label);
            }
            if self.dom.has_class(id, "toolbar-group") {
                if let Some(key) = self.dom.attr(id, "data-i18n-aria-label").map(|v| v.to_string()) {
                    let fallback = self.dom.attr(id, "aria-label").unwrap_or("").to_string();
                    let label = self.gb_t(&key, &fallback);
                    return (key, label);
                }
            }
            cursor = self.dom.nodes[id].parent;
        }
        (String::new(), String::new())
    }

    fn meta_of(&mut self, el: usize, index: usize) -> CommandMeta {
        let id = self
            .dom
            .attr(el, "data-gb-command")
            .or_else(|| self.dom.attr(el, "data-command-id"))
            .map(|v| v.to_string())
            .unwrap_or_else(|| self.dom.nodes[el].id.clone());
        let priority = match self.dom.attr(el, "data-command-priority") {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(100.0 + index as f64),
            _ => 100.0 + index as f64,
        };
        let checked = self.dom.attr(el, "data-gb-checked") == Some("true")
            || self.dom.attr(el, "aria-pressed") == Some("true")
            || self.dom.attr(el, "aria-checked") == Some("true")
            || self.dom.nodes[el].checked;
        let disabled = self.dom.nodes[el].disabled || self.dom.attr(el, "aria-disabled") == Some("true");
        let mut reason = String::new();
        if disabled {
            let recorded = self
                .dom
                .attr(el, "data-command-disabled-reason")
                .or_else(|| self.dom.attr(el, "data-disabled-reason"))
                .or_else(|| self.dom.attr(el, "data-gb-mobile-disabled-reason"))
                .map(|v| v.to_string());
            reason = match recorded {
                Some(value) => value,
                None => self.gb_t("status-unavailable", "Unavailable"),
            };
        }
        let shortcut = self
            .dom
            .attr(el, "data-gb-shortcut")
            .or_else(|| self.dom.attr(el, "data-command-shortcut"))
            .or_else(|| self.dom.attr(el, "aria-keyshortcuts"))
            .unwrap_or("")
            .to_string();
        let permission = self.dom.attr(el, "data-gb-permission").unwrap_or("").to_string();
        let icon = self.dom.attr(el, "data-gb-icon").unwrap_or("").to_string();
        let label = self.label_for(el);
        let (group_id, group_label) = self.group_of(el);
        let tag = self.tag_of(el);
        let source_id = if self.dom.nodes[el].id.is_empty() {
            self.dom.attr(el, "data-gb-color-for").unwrap_or("").to_string()
        } else {
            self.dom.nodes[el].id.clone()
        };
        CommandMeta {
            el, index, id, label, group_id, group_label, priority, shortcut,
            checked, disabled, reason, permission, icon, tag, source_id,
        }
    }

    fn permitted(&mut self, el: usize) -> bool {
        let permission = self.dom.attr(el, "data-gb-permission").unwrap_or("").to_string();
        if permission.is_empty() {
            return true;
        }
        self.translations.push(permission.clone());
        permission != "admin"
    }

    fn extra_roots(&self, container: usize, options: &OverflowOptions) -> Vec<usize> {
        if options.app != "sheet" || !self.dom.has_class(container, "sheet-toolbar-row-main") || !self.narrow_match {
            return Vec::new();
        }
        self.dom
            .doc_query("#sheet-app .sheet-toolbar-row-format")
            .into_iter()
            .collect()
    }

    fn sources_for(&self, container: usize, options: &OverflowOptions) -> Vec<usize> {
        let mut sources = vec![container];
        for extra in self.extra_roots(container, options) {
            if !sources.contains(&extra) {
                sources.push(extra);
            }
        }
        sources
    }

    fn menu_entries(&self, menu: usize) -> Vec<usize> {
        self.dom.query_all(menu, ".tb-overflow-item[role=\"menuitem\"], .tb-overflow-item[role=\"menuitemcheckbox\"]")
    }

    fn close_type_panel(&mut self, instance_id: usize, focus_button: bool) {
        let panel = self.instances[instance_id].panel_node.take();
        if let Some(panel) = panel {
            self.dom.detach(panel);
        }
        self.instances[instance_id].panel_open = false;
        if focus_button {
            let btn = self.instances[instance_id].btn;
            self.dom.focus(btn);
        }
    }

    fn close_menu(&mut self, instance_id: usize, focus_button: bool) {
        let options = self.instances[instance_id].options.clone();
        if options.type_panel {
            self.close_type_panel(instance_id, false);
        }
        let menu = self.instances[instance_id].menu;
        self.dom.nodes[menu].hidden = true;
        let btn = self.instances[instance_id].btn;
        self.dom.set_attr(btn, "aria-expanded", "false");
        if focus_button {
            self.dom.focus(btn);
        }
    }

    fn close_all(&mut self, except_menu: Option<usize>) {
        let ids: Vec<usize> = self
            .instances
            .iter()
            .enumerate()
            .filter(|(_, inst)| inst.alive && Some(inst.menu) != except_menu)
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            self.close_menu(id, false);
        }
    }

    fn focus_entry(&mut self, menu: usize, index: i64) {
        let entries = self.menu_entries(menu);
        if entries.is_empty() {
            return;
        }
        let len = entries.len() as i64;
        let idx = ((index % len) + len) % len;
        let target = entries[idx as usize];
        self.dom.focus(target);
    }

    fn is_fully_visible(&self, container: usize, el: usize, reserved_right: f64) -> bool {
        let c = self.dom.nodes[container].rect;
        let r = self.dom.nodes[el].rect;
        r.left >= c.left - 1.0 && r.right <= c.right + 1.0 - reserved_right
    }
}

include!("overflow_ops.rs");
