use crate::apps_ui::batch_34::folder_root::dom::Dom;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameContract {
    pub inset: i32,
    pub gap: i32,
    pub rail_width: i32,
    pub rail_collapsed: i32,
    pub compact_at: i32,
}

pub fn contract() -> FrameContract {
    FrameContract { inset: 6, gap: 6, rail_width: 264, rail_collapsed: 48, compact_at: 900 }
}

pub fn is_compact_width(width: f64) -> bool {
    width > 0.0 && width <= contract().compact_at as f64
}

#[derive(Clone, Default)]
pub struct AdoptOptions {
    pub rail: String,
    pub header: Option<String>,
    pub header_fallback: bool,
    pub content: Option<String>,
    pub commands: Option<String>,
    pub persist: Option<String>,
    pub items: Option<Vec<usize>>,
    pub activate: bool,
}

impl AdoptOptions {
    pub fn new(rail: &str) -> Self {
        Self { rail: rail.to_string(), ..Self::default() }
    }
}

struct Adoption {
    root: usize,
    rail: usize,
    header: Option<usize>,
    select: usize,
    toggle: usize,
    items: Vec<usize>,
    persist: String,
    compact: bool,
    collapsed: bool,
    owned_header: bool,
    owned_select: bool,
    owned_toggle: bool,
    activate: bool,
}

pub struct FrameEnv {
    pub dom: Dom,
    storage: BTreeMap<String, String>,
    adoptions: Vec<Adoption>,
    root_map: BTreeMap<usize, usize>,
    pub activation_log: Vec<String>,
    pub translations: Vec<String>,
}

fn collapse_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl FrameEnv {
    pub fn new() -> Self {
        Self {
            dom: Dom::new(),
            storage: BTreeMap::new(),
            adoptions: Vec::new(),
            root_map: BTreeMap::new(),
            activation_log: Vec::new(),
            translations: Vec::new(),
        }
    }

    fn label_of(&self, item: usize) -> String {
        if let Some(label) = self.dom.query(item, ".gb-frame-label") {
            collapse_ws(&self.dom.text_content(label))
        } else {
            collapse_ws(&self.dom.text_content(item))
        }
    }

    fn view_of(&self, item: usize) -> String {
        if let Some(value) = self.dom.attr(item, "data-gb-view") {
            if !value.is_empty() {
                return value.to_string();
            }
        }
        if let Some(value) = self.dom.attr(item, "data-view") {
            if !value.is_empty() {
                return value.to_string();
            }
        }
        if let Some(value) = self.dom.attr(item, "data-tab") {
            if !value.is_empty() {
                return value.to_string();
            }
        }
        self.dom
            .attr(item, "href")
            .map(|value| value.trim_start_matches('#').to_string())
            .unwrap_or_default()
    }

    fn mark_items(&mut self, items: &[usize]) {
        for &item in items {
            self.dom.add_class(item, "gb-frame-nav-item");
            let label = self.label_of(item);
            if !label.is_empty() && self.dom.attr(item, "title").map(|v| v.is_empty()).unwrap_or(true) {
                self.dom.set_attr(item, "title", &label);
            }
            if !label.is_empty() && self.dom.attr(item, "data-gb-glyph").map(|v| v.is_empty()).unwrap_or(true) {
                let glyph = label.chars().next().map(|ch| ch.to_uppercase().collect::<String>()).unwrap_or_default();
                self.dom.set_attr(item, "data-gb-glyph", &glyph);
            }
            let icon_attr = self.dom.attr(item, "data-gb-icon").map(|v| !v.is_empty()).unwrap_or(false);
            let has_icon = icon_attr || self.dom.query(item, "svg").is_some() || self.dom.query(item, "i").is_some();
            self.dom.add_class(item, if has_icon { "gb-frame-has-icon" } else { "gb-frame-no-icon" });
            if has_icon {
                self.dom.remove_class(item, "gb-frame-no-icon");
            }
        }
    }

    fn render(&mut self, id: usize) {
        let root = self.adoptions[id].root;
        let rail = self.adoptions[id].rail;
        let select = self.adoptions[id].select;
        let toggle = self.adoptions[id].toggle;
        let compact = self.adoptions[id].compact;
        let collapsed = self.adoptions[id].collapsed;
        self.dom.toggle_class(root, "is-compact", Some(compact));
        self.dom.set_attr(root, "data-gb-frame-mode", if compact { "compact" } else { "expanded" });
        self.dom.nodes[rail].hidden = compact;
        self.dom.set_attr(rail, "aria-hidden", if compact { "true" } else { "false" });
        self.dom.toggle_class(rail, "is-collapsed", Some(collapsed));
        self.dom.set_attr(rail, "data-gb-frame-collapsed", if collapsed { "true" } else { "false" });
        self.dom.nodes[select].hidden = !compact;
        self.dom.nodes[select].tab_index = if compact { 0 } else { -1 };
        self.dom.set_attr(select, "aria-hidden", if compact { "false" } else { "true" });
        self.dom.set_attr(toggle, "aria-expanded", if collapsed { "false" } else { "true" });
        let controls = self.dom.nodes[rail].id.clone();
        self.dom.set_attr(toggle, "aria-controls", &controls);
        let label = "Toggle sidebar".to_string();
        self.translations.push("sidebar-toggle".to_string());
        self.dom.set_attr(toggle, "aria-label", &label);
        self.dom.set_attr(toggle, "title", &label);
        self.dom.nodes[toggle].hidden = compact;
    }

    fn ensure_item_titles(&mut self, id: usize) {
        let items = self.adoptions[id].items.clone();
        for item in items {
            let missing = self.dom.attr(item, "title").map(|v| v.is_empty()).unwrap_or(true);
            if missing {
                let label = self.label_of(item);
                self.dom.set_attr(item, "title", &label);
            }
        }
    }

    fn set_collapsed_inner(&mut self, id: usize, collapsed: bool, silent: bool, restore_focus: bool) {
        self.adoptions[id].collapsed = collapsed;
        if collapsed {
            self.ensure_item_titles(id);
        }
        self.render(id);
        let persist = self.adoptions[id].persist.clone();
        if !persist.is_empty() && !silent {
            let key = format!("gb-frame:{persist}:rail-collapsed");
            self.storage.insert(key, if collapsed { "1".into() } else { "0".into() });
        }
        if restore_focus {
            let toggle = self.adoptions[id].toggle;
            self.dom.focus(toggle);
        }
    }

    fn sync_select(&mut self, id: usize) {
        let select = self.adoptions[id].select;
        let items = self.adoptions[id].items.clone();
        let current = items.into_iter().find(|&item| {
            self.dom.has_class(item, "is-active") || self.dom.has_class(item, "active")
        });
        if let Some(item) = current {
            let value = self.view_of(item);
            if !value.is_empty() && self.dom.nodes[select].value != value {
                self.dom.nodes[select].value = value;
            }
        }
    }

    fn measure_inner(&mut self, id: usize) {
        let root = self.adoptions[id].root;
        let mut width = self.dom.nodes[root].rect.width;
        if width == 0.0 {
            width = self.dom.nodes[root].client_width;
        }
        let compact = is_compact_width(width);
        self.adoptions[id].compact = compact;
        self.render(id);
        self.sync_select(id);
    }

    fn destroy(&mut self, id: usize) {
        let (root, owned_toggle, toggle, owned_select, select, owned_header, header) = {
            let adoption = &self.adoptions[id];
            (adoption.root, adoption.owned_toggle, adoption.toggle, adoption.owned_select, adoption.select, adoption.owned_header, adoption.header)
        };
        if owned_toggle {
            self.dom.detach(toggle);
        }
        if owned_select {
            self.dom.detach(select);
        }
        if owned_header {
            if let Some(header) = header {
                if self.dom.nodes[header].children.is_empty() {
                    self.dom.detach(header);
                }
            }
        }
        self.root_map.remove(&root);
    }

    pub fn adopt(&mut self, root: usize, opts: &AdoptOptions) -> Result<Option<usize>, String> {
        let rail = match self.dom.query(root, &opts.rail) {
            Some(rail) => rail,
            None => return Ok(None),
        };
        let existing = self.root_map.get(&root).copied();
        if let Some(existing_id) = existing {
            if self.adoptions[existing_id].rail == rail {
                let items = self.adoptions[existing_id].items.clone();
                self.mark_items(&items);
                self.measure_inner(existing_id);
                return Ok(Some(existing_id));
            }
            self.destroy(existing_id);
        }
        self.dom.add_class(root, "gb-frame");
        self.dom.add_class(rail, "gb-frame-rail");
        let content = opts.content.as_ref().and_then(|selector| self.dom.query(root, selector));
        let mut header = opts.header.as_ref().and_then(|selector| self.dom.query(root, selector));
        if header.is_none() && opts.header_fallback {
            header = self.dom.children_with_class(root, "gb-frame-header").into_iter().next();
        }
        let mut owned_header = false;
        if header.is_none() && opts.header_fallback {
            let created = self.dom.create("header");
            self.dom.set_class_name(created, "gb-frame-header");
            self.dom.set_attr(created, "data-gb-frame-owned", "true");
            if let Some(content) = content {
                if let Some(parent) = self.dom.nodes[content].parent {
                    self.dom.insert_before(parent, created, Some(content));
                } else {
                    self.dom.append(root, created);
                }
            } else {
                self.dom.append(root, created);
            }
            header = Some(created);
            owned_header = true;
        }
        if let Some(header) = header {
            self.dom.add_class(header, "gb-frame-header");
        }
        if let Some(content) = content {
            self.dom.add_class(content, "gb-frame-content");
        }
        if let Some(commands_selector) = &opts.commands {
            if let Some(commands) = self.dom.query(root, commands_selector) {
                if let Some(header) = header {
                    if !self.dom.contains(header, commands) {
                        self.dom.append(header, commands);
                    }
                }
            }
        }
        let items = match &opts.items {
            Some(items) => items.clone(),
            None => self.dom.query_all(rail, ".gb-frame-nav-item"),
        };
        self.mark_items(&items);
        let mut select = self.dom.query(root, ".gb-frame-nav-select");
        let owned_select = select.is_none();
        if select.is_none() {
            let created = self.dom.create("select");
            self.dom.set_class_name(created, "gb-frame-nav-select");
            self.dom.set_attr(created, "aria-label", "Navigation");
            for &item in &items {
                let value = self.view_of(item);
                if value.is_empty() || self.dom.has_attr(item, "data-gb-frame-skip") {
                    continue;
                }
                let option = self.dom.create("option");
                self.dom.nodes[option].value = value;
                let label = self.label_of(item);
                self.dom.set_text(option, &label);
                self.dom.append(created, option);
            }
            if let Some(header) = header {
                self.dom.append(header, created);
            } else {
                self.dom.append(root, created);
            }
            select = Some(created);
        }
        let select = select.ok_or_else(|| "select creation failed".to_string())?;
        self.dom.add_class(select, "gb-frame-nav-select");
        let mut toggle = self.dom.query(root, ".gb-frame-toggle");
        let owned_toggle = toggle.is_none();
        if toggle.is_none() {
            let created = self.dom.create("button");
            self.dom.set_class_name(created, "gb-frame-toggle");
            self.dom.set_attr(created, "type", "button");
            self.dom.nodes[created].inner_html = "<svg width=\"14\" height=\"14\"></svg>".into();
            if let Some(header) = header {
                self.dom.append(header, created);
            } else {
                let first = self.dom.nodes[rail].children.first().copied();
                self.dom.insert_before(rail, created, first);
            }
            let rail_id = self.dom.nodes[rail].id.clone();
            let rail_id = if rail_id.is_empty() {
                let prefix = opts.persist.clone().unwrap_or_else(|| "gb-frame".to_string());
                let generated = format!("{prefix}-rail");
                self.dom.set_id(rail, &generated);
                generated
            } else {
                rail_id
            };
            self.dom.set_attr(created, "aria-controls", &rail_id);
            toggle = Some(created);
        }
        let toggle = toggle.ok_or_else(|| "toggle creation failed".to_string())?;
        self.dom.add_class(root, "gb-frame");
        if !self.dom.has_attr(root, "data-gb-frame") {
            self.dom.set_attr(root, "data-gb-frame", "");
        }
        let persist = opts
            .persist
            .clone()
            .or_else(|| self.dom.attr(root, "data-gb-frame").map(|v| v.to_string()))
            .or_else(|| self.dom.attr(root, "data-gb-app").map(|v| v.to_string()))
            .unwrap_or_default();
        let persisted = if persist.is_empty() {
            false
        } else {
            self.storage
                .get(&format!("gb-frame:{persist}:rail-collapsed"))
                .map(|value| value == "1")
                .unwrap_or(false)
        };
        let id = self.adoptions.len();
        self.adoptions.push(Adoption {
            root,
            rail,
            header,
            select,
            toggle,
            items,
            persist,
            compact: false,
            collapsed: false,
            owned_header,
            owned_select,
            owned_toggle,
            activate: opts.activate,
        });
        self.root_map.insert(root, id);
        self.set_collapsed_inner(id, persisted, true, false);
        self.measure_inner(id);
        Ok(Some(id))
    }

    pub fn toggle_id(&self, id: usize) -> usize { self.adoptions[id].toggle }
    pub fn select_id(&self, id: usize) -> usize { self.adoptions[id].select }
    pub fn rail_id(&self, id: usize) -> usize { self.adoptions[id].rail }
    pub fn header_id(&self, id: usize) -> Option<usize> { self.adoptions[id].header }
    pub fn items(&self, id: usize) -> Vec<usize> { self.adoptions[id].items.clone() }
    pub fn collapsed(&self, id: usize) -> bool { self.adoptions[id].collapsed }
    pub fn compact(&self, id: usize) -> bool { self.adoptions[id].compact }

    pub fn set_collapsed(&mut self, id: usize, collapsed: bool) {
        self.set_collapsed_inner(id, collapsed, false, false);
    }
    pub fn set_compact(&mut self, id: usize, compact: bool) {
        self.adoptions[id].compact = compact;
        self.render(id);
    }
    pub fn measure(&mut self, id: usize) { self.measure_inner(id); }
    pub fn toggle_click(&mut self, id: usize) {
        let collapsed = self.adoptions[id].collapsed;
        self.set_collapsed_inner(id, !collapsed, false, false);
    }
    pub fn keydown_escape(&mut self, id: usize, target: usize) {
        let rail = self.adoptions[id].rail;
        if !self.adoptions[id].collapsed && self.dom.contains(rail, target) {
            self.set_collapsed_inner(id, true, false, true);
        }
    }
    pub fn select_change(&mut self, id: usize, value: &str) {
        let select = self.adoptions[id].select;
        self.dom.nodes[select].value = value.to_string();
        let log = self.adoptions[id].owned_select && self.adoptions[id].activate;
        if log {
            self.activation_log.push(value.to_string());
        }
    }
    pub fn storage_get(&self, key: &str) -> Option<&str> {
        self.storage.get(key).map(|value| value.as_str())
    }
    pub fn root_children(&self, root: usize) -> Vec<usize> {
        self.dom.nodes[root].children.clone()
    }
}
