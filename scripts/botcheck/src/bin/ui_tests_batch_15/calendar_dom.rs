use super::*;

// ── #3752 mobile sidebar controller mini-DOM ───────────────────────────────

#[derive(Clone)]
pub(crate) struct DomNode {
    pub(crate) tag: String,
    pub(crate) id: String,
    pub(crate) class_name: String,
    pub(crate) classes: HashSet<String>,
    pub(crate) parent: Option<usize>,
    pub(crate) children: Vec<usize>,
    pub(crate) inert: bool,
    pub(crate) attrs: HashMap<String, String>,
    pub(crate) client_width: i64,
}

impl DomNode {
    pub(crate) fn has_class(&self, class_name: &str) -> bool {
        self.classes.contains(class_name)
    }
}

pub(crate) struct MiniDom {
    pub(crate) nodes: Vec<DomNode>,
    pub(crate) by_id: HashMap<String, usize>,
    pub(crate) active: usize,
    pub(crate) app: usize,
    pub(crate) sidebar: usize,
    pub(crate) header_toggle: usize,
    pub(crate) inside_toggle: usize,
    pub(crate) action_slot: usize,
    pub(crate) actions: usize,
    pub(crate) mini_calendar: usize,
    pub(crate) new_event: usize,
    pub(crate) find_slot: usize,
    pub(crate) escape_bound: bool,
}

pub(crate) struct SidebarCtrl {
    pub(crate) narrow: Option<bool>,
    pub(crate) started: bool,
    pub(crate) last_focus: Option<usize>,
    pub(crate) desktop_collapsed: bool,
    pub(crate) media_matches: bool,
}

impl SidebarCtrl {
    pub(crate) fn new_for_width(width: i64) -> Self {
        Self {
            narrow: None,
            started: false,
            last_focus: None,
            desktop_collapsed: false,
            media_matches: width <= 768,
        }
    }
}

impl MiniDom {
    pub(crate) fn add_node(
        &mut self,
        tag: &str,
        id: &str,
        class_name: &str,
        parent: Option<usize>,
        client_width: i64,
    ) -> usize {
        let index = self.nodes.len();
        let classes: HashSet<String> = class_name
            .split_whitespace()
            .map(str::to_string)
            .collect();
        self.nodes.push(DomNode {
            tag: tag.to_string(),
            id: id.to_string(),
            class_name: class_name.to_string(),
            classes,
            parent,
            children: Vec::new(),
            inert: false,
            attrs: HashMap::new(),
            client_width,
        });
        if let Some(parent_index) = parent {
            self.nodes[parent_index].children.push(index);
        }
        if !id.is_empty() {
            self.by_id.insert(id.to_string(), index);
        }
        index
    }

    pub(crate) fn new_mobile_dom(width: i64) -> Self {
        let mut dom = Self {
            nodes: Vec::new(),
            by_id: HashMap::new(),
            active: 0,
            app: 0,
            sidebar: 0,
            header_toggle: 0,
            inside_toggle: 0,
            action_slot: 0,
            actions: 0,
            mini_calendar: 0,
            new_event: 0,
            find_slot: 0,
            escape_bound: false,
        };
        let body = dom.add_node("body", "", "body", None, 0);
        dom.active = body;
        let app = dom.add_node(
            "div",
            "calendar-app",
            "gb-app calendar-container",
            Some(body),
            width,
        );
        dom.app = app;
        let sidebar = dom.add_node(
            "aside",
            "calendar-sidebar",
            "calendar-sidebar",
            Some(app),
            0,
        );
        dom.sidebar = sidebar;
        let inside_toggle = dom.add_node(
            "button",
            "toggle-cal-sidebar",
            "btn-icon",
            Some(sidebar),
            0,
        );
        dom.inside_toggle = inside_toggle;
        let actions = dom.add_node(
            "div",
            "",
            "sidebar-actions",
            Some(sidebar),
            0,
        );
        dom.actions = actions;
        let new_event = dom.add_node(
            "button",
            "new-event-btn",
            "btn-primary-full",
            Some(actions),
            0,
        );
        dom.new_event = new_event;
        let find_slot = dom.add_node(
            "button",
            "calendar-find-slot",
            "btn-quiet-full",
            Some(actions),
            0,
        );
        dom.find_slot = find_slot;
        let mini_calendar = dom.add_node(
            "div",
            "mini-calendar",
            "mini-calendar",
            Some(sidebar),
            0,
        );
        dom.mini_calendar = mini_calendar;
        let header_toggle = dom.add_node(
            "button",
            "calendar-menu-toggle",
            "btn-icon calendar-menu-toggle",
            Some(app),
            0,
        );
        dom.header_toggle = header_toggle;
        let action_slot = dom.add_node(
            "div",
            "calendar-mobile-action-slot",
            "calendar-mobile-action-slot",
            Some(app),
            0,
        );
        dom.action_slot = action_slot;
        dom
    }

    pub(crate) fn node(&self, index: usize) -> &DomNode {
        &self.nodes[index]
    }

    pub(crate) fn node_mut(&mut self, index: usize) -> &mut DomNode {
        &mut self.nodes[index]
    }

    pub(crate) fn id(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    pub(crate) fn toggle_class(&mut self, index: usize, class_name: &str, present: bool) {
        if present {
            self.nodes[index].classes.insert(class_name.to_string());
        } else {
            self.nodes[index].classes.remove(class_name);
        }
    }

    pub(crate) fn add_class(&mut self, index: usize, class_name: &str) {
        self.toggle_class(index, class_name, true);
    }

    pub(crate) fn remove_class(&mut self, index: usize, class_name: &str) {
        self.toggle_class(index, class_name, false);
    }

    pub(crate) fn has_class(&self, index: usize, class_name: &str) -> bool {
        self.nodes[index].has_class(class_name)
    }

    pub(crate) fn set_attr(&mut self, index: usize, name: &str, value: &str) {
        self.nodes[index]
            .attrs
            .insert(name.to_string(), value.to_string());
    }

    pub(crate) fn get_attr(&self, index: usize, name: &str) -> Option<String> {
        self.nodes[index].attrs.get(name).cloned()
    }

    pub(crate) fn remove_child(&mut self, parent: usize, child: usize) {
        self.nodes[parent].children.retain(|item| *item != child);
    }

    pub(crate) fn append_child(&mut self, parent: usize, child: usize) {
        if let Some(old_parent) = self.nodes[child].parent {
            self.remove_child(old_parent, child);
        }
        self.nodes[child].parent = Some(parent);
        if !self.nodes[parent].children.contains(&child) {
            self.nodes[parent].children.push(child);
        }
    }

    pub(crate) fn insert_before(&mut self, parent: usize, child: usize, before: Option<usize>) {
        if let Some(old_parent) = self.nodes[child].parent {
            self.remove_child(old_parent, child);
        }
        self.nodes[child].parent = Some(parent);
        if let Some(before_index) = before {
            if let Some(position) = self.nodes[parent]
                .children
                .iter()
                .position(|item| *item == before_index)
            {
                self.nodes[parent].children.insert(position, child);
                return;
            }
        }
        self.nodes[parent].children.insert(0, child);
    }

    pub(crate) fn contains(&self, ancestor: usize, descendant: usize) -> bool {
        let mut current = self.nodes[descendant].parent;
        while let Some(index) = current {
            if index == ancestor {
                return true;
            }
            current = self.nodes[index].parent;
        }
        false
    }

    pub(crate) fn closest_with_class(&self, mut index: usize, class_name: &str) -> Option<usize> {
        loop {
            if self.nodes[index].has_class(class_name) {
                return Some(index);
            }
            match self.nodes[index].parent {
                Some(parent) => index = parent,
                None => return None,
            }
        }
    }

    pub(crate) fn focus(&mut self, index: usize) {
        self.active = index;
    }

    pub(crate) fn first_focusable_inside(&self, root: usize) -> Option<usize> {
        for child in &self.nodes[root].children {
            if self.is_focusable(*child) {
                return Some(*child);
            }
            if let Some(found) = self.first_focusable_inside(*child) {
                return Some(found);
            }
        }
        None
    }

    pub(crate) fn is_focusable(&self, index: usize) -> bool {
        let node = &self.nodes[index];
        matches!(node.tag.as_str(), "button" | "input" | "select" | "textarea")
            || node.attrs.contains_key("href")
    }

    pub(crate) fn is_narrow(&self, media_matches: bool) -> bool {
        if media_matches {
            return true;
        }
        if self.closest_with_class(self.app, "gb-window-narrow").is_some() {
            return true;
        }
        self.nodes[self.app].client_width > 0 && self.nodes[self.app].client_width <= 768
    }

    pub(crate) fn is_open(&self, ctrl: &SidebarCtrl) -> bool {
        if ctrl.narrow == Some(true) {
            self.has_class(self.sidebar, "open")
        } else {
            !self.has_class(self.sidebar, "collapsed")
        }
    }

    pub(crate) fn sync_state(&mut self, ctrl: &SidebarCtrl) {
        let open = self.is_open(ctrl);
        let expanded = if open { "true" } else { "false" };
        self.set_attr(self.header_toggle, "aria-expanded", expanded);
        self.set_attr(self.inside_toggle, "aria-expanded", expanded);
        if ctrl.narrow == Some(true) {
            self.nodes[self.sidebar].inert = !open;
        } else {
            self.nodes[self.sidebar].inert = false;
        }
    }

    pub(crate) fn move_actions(&mut self, compact: bool) {
        let actions = self.actions;
        let actions_parent = self.nodes[actions].parent;
        if compact && actions_parent != Some(self.action_slot) {
            self.append_child(self.action_slot, actions);
        } else if !compact && actions_parent != Some(self.sidebar) {
            let mini_parent = self.nodes[self.mini_calendar].parent;
            if mini_parent == Some(self.sidebar) {
                self.insert_before(self.sidebar, actions, Some(self.mini_calendar));
            } else {
                self.insert_before(self.sidebar, actions, None);
            }
        }
    }

    pub(crate) fn sync_layout(&mut self, ctrl: &mut SidebarCtrl) {
        let next = self.is_narrow(ctrl.media_matches);
        if ctrl.narrow == Some(next) && ctrl.started {
            self.move_actions(next);
            self.sync_state(ctrl);
            return;
        }
        if ctrl.narrow == Some(false) && next {
            ctrl.desktop_collapsed = self.has_class(self.sidebar, "collapsed");
        }
        ctrl.narrow = Some(next);
        ctrl.started = true;
        self.toggle_class(self.app, "calendar-compact", next);
        self.move_actions(next);
        if next {
            self.remove_class(self.sidebar, "collapsed");
            self.remove_class(self.sidebar, "open");
        } else {
            self.remove_class(self.sidebar, "open");
            self.toggle_class(self.sidebar, "collapsed", ctrl.desktop_collapsed);
        }
        self.sync_state(ctrl);
    }

    pub(crate) fn focus_drawer(&mut self) {
        if let Some(first) = self.first_focusable_inside(self.sidebar) {
            self.focus(first);
        }
    }

    pub(crate) fn set_drawer(&mut self, ctrl: &mut SidebarCtrl, open: bool, restore_focus: bool) -> bool {
        if ctrl.narrow != Some(true) {
            return false;
        }
        let was_open = self.has_class(self.sidebar, "open");
        if open == was_open {
            self.sync_state(ctrl);
            return was_open;
        }
        if open {
            ctrl.last_focus = Some(self.active);
        }
        self.toggle_class(self.sidebar, "open", open);
        self.sync_state(ctrl);
        if open {
            self.focus_drawer();
        } else if restore_focus {
            if let Some(last) = ctrl.last_focus {
                self.focus(last);
            }
        }
        open
    }

    pub(crate) fn toggle_sidebar(&mut self, ctrl: &mut SidebarCtrl) -> bool {
        if ctrl.narrow == Some(true) {
            let open = self.has_class(self.sidebar, "open");
            return self.set_drawer(ctrl, !open, true);
        }
        let collapsed = self.has_class(self.sidebar, "collapsed");
        self.toggle_class(self.sidebar, "collapsed", !collapsed);
        self.sync_state(ctrl);
        !self.has_class(self.sidebar, "collapsed")
    }

    pub(crate) fn click_header_toggle(&mut self, ctrl: &mut SidebarCtrl) {
        self.toggle_sidebar(ctrl);
    }

    pub(crate) fn dispatch_escape(&mut self, ctrl: &mut SidebarCtrl) {
        if !self.escape_bound {
            return;
        }
        let narrow = ctrl.narrow == Some(true);
        let open = self.has_class(self.sidebar, "open");
        if narrow && open {
            self.set_drawer(ctrl, false, true);
        }
    }

    pub(crate) fn install_controller(&mut self, ctrl: &mut SidebarCtrl) {
        self.escape_bound = true;
        self.sync_layout(ctrl);
    }
}

pub(crate) fn normalized_templates(raw: &str) -> String {
    raw.replace("\\\"", "\"")
}
