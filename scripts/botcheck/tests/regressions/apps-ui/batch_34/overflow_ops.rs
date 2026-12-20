impl OverflowEnv {
    fn open_type_panel(&mut self, instance_id: usize, source: usize) {
        self.close_type_panel(instance_id, false);
        let label = self.label_for(source);
        let tag = self.tag_of(source);
        let panel = self.dom.create("div");
        self.dom.set_class_name(panel, "sheet-type-panel");
        self.dom.set_attr(panel, "role", "group");
        self.dom.set_attr(panel, "aria-label", &label);
        let heading = self.dom.create("div");
        self.dom.set_class_name(heading, "sheet-type-label");
        self.dom.set_text(heading, &label);
        self.dom.append(panel, heading);
        let source_value = self.dom.nodes[source].value.clone();
        let editor = if tag == "select" {
            let editor = self.dom.create("select");
            self.dom.set_class_name(editor, "sheet-type-editor");
            self.dom.set_attr(editor, "aria-label", &label);
            self.dom.nodes[editor].value = source_value;
            self.dom.append(panel, editor);
            editor
        } else {
            let editor = self.dom.create("input");
            self.dom.set_class_name(editor, "sheet-type-editor");
            self.dom.set_attr(editor, "type", "text");
            self.dom.set_attr(editor, "inputmode", "decimal");
            self.dom.set_attr(editor, "aria-label", &label);
            self.dom.nodes[editor].value = source_value;
            self.dom.append(panel, editor);
            let apply = self.dom.create("button");
            self.dom.set_attr(apply, "type", "button");
            self.dom.set_class_name(apply, "sheet-type-apply");
            let apply_text = self.gb_t("action-apply", "Apply");
            self.dom.set_text(apply, &apply_text);
            self.dom.append(panel, apply);
            editor
        };
        let cancel = self.dom.create("button");
        self.dom.set_attr(cancel, "type", "button");
        self.dom.set_class_name(cancel, "sheet-type-cancel");
        let cancel_text = self.gb_t("action-cancel", "Cancel");
        self.dom.set_text(cancel, &cancel_text);
        self.dom.append(panel, cancel);
        let status = self.dom.create("div");
        self.dom.set_class_name(status, "sheet-type-status");
        self.dom.set_attr(status, "role", "status");
        self.dom.set_attr(status, "aria-live", "polite");
        self.dom.append(panel, status);
        let menu = self.instances[instance_id].menu;
        let first_child = self.dom.nodes[menu].children.first().copied();
        self.dom.insert_before(menu, panel, first_child);
        self.instances[instance_id].panel_open = true;
        self.instances[instance_id].panel_node = Some(panel);
        self.dom.focus(editor);
    }

    fn build_menu(&mut self, instance_id: usize) {
        let menu = self.instances[instance_id].menu;
        let options = self.instances[instance_id].options.clone();
        let container = self.instances[instance_id].container;
        let btn = self.instances[instance_id].btn;
        let children = self.dom.nodes[menu].children.clone();
        for child in children {
            self.dom.detach(child);
        }
        self.instances[instance_id].panel_open = false;
        self.instances[instance_id].panel_node = None;
        self.instances[instance_id].entry_actions.clear();
        let btn_visible = self.instances[instance_id].alive && self.dom.has_class(btn, "visible");
        let reserved_right = if options.reserve_chevron && btn_visible {
            self.dom.nodes[btn].rect.width + 8.0
        } else {
            0.0
        };
        let sources = self.sources_for(container, &options);
        let mut candidates: Vec<CommandMeta> = Vec::new();
        let mut order = 0usize;
        for source in sources {
            let elements = self.actionable_elements(source, &options.command_selector);
            for el in elements {
                if source != container || !self.is_fully_visible(container, el, reserved_right) {
                    let meta = self.meta_of(el, order);
                    order += 1;
                    if !meta.label.is_empty() && self.permitted(el) {
                        candidates.push(meta);
                    }
                }
            }
        }
        candidates.sort_by(|a, b| {
            a.priority
                .partial_cmp(&b.priority)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.index.cmp(&b.index))
        });
        let mut rendered = 0usize;
        let mut last_group: Option<String> = None;
        for meta in candidates {
            if options.groups
                && !meta.group_id.is_empty()
                && !meta.group_label.is_empty()
                && last_group.as_deref() != Some(meta.group_id.as_str())
            {
                let heading = self.dom.create("div");
                self.dom.set_class_name(heading, GROUP_CLASS);
                self.dom.set_attr(heading, "role", "presentation");
                self.dom.set_text(heading, &meta.group_label);
                self.dom.append(menu, heading);
                last_group = Some(meta.group_id.clone());
            }
            self.build_entry(instance_id, &meta, rendered);
            rendered += 1;
        }
        if rendered == 0 {
            let empty = self.dom.create("div");
            self.dom.set_class_name(empty, ITEM_CLASS);
            let text = self.gb_t(&options.empty_key, &options.empty_fallback);
            self.dom.set_text(empty, &text);
            self.dom.set_attr(empty, "aria-disabled", "true");
            self.dom.append(menu, empty);
        }
    }

    fn build_entry(&mut self, instance_id: usize, meta: &CommandMeta, rendered: usize) {
        let menu = self.instances[instance_id].menu;
        let options = self.instances[instance_id].options.clone();
        let entry = self.dom.create("button");
        self.dom.set_attr(entry, "type", "button");
        self.dom.set_class_name(entry, ITEM_CLASS);
        let menu_id = self.dom.nodes[menu].id.clone();
        let base = if menu_id.is_empty() { "tb-overflow-menu".to_string() } else { menu_id };
        self.dom.set_id(entry, &format!("{base}-item-{rendered}"));
        self.dom.set_attr(entry, "role", if meta.checked { "menuitemcheckbox" } else { "menuitem" });
        self.dom.nodes[entry].tab_index = -1;
        self.dom.set_attr(entry, "data-command-id", &meta.id);
        self.dom.set_attr(entry, "data-command-label", &meta.label);
        self.dom.set_attr(entry, "data-command-priority", &format!("{}", meta.priority));
        if !meta.group_id.is_empty() {
            self.dom.set_attr(entry, "data-command-group", &meta.group_id);
        }
        if !meta.shortcut.is_empty() {
            self.dom.set_attr(entry, "aria-keyshortcuts", &meta.shortcut);
        }
        self.dom.set_attr(entry, "data-source-tag", &meta.tag);
        self.dom.set_attr(entry, "data-source-id", &meta.source_id);
        if meta.checked {
            self.dom.set_attr(entry, "aria-checked", "true");
        }
        if !meta.icon.is_empty() {
            let icon = self.dom.create("span");
            self.dom.set_class_name(icon, "tb-overflow-icon");
            self.dom.set_attr(icon, "data-icon", &meta.icon);
            self.dom.set_attr(icon, "aria-hidden", "true");
            self.dom.append(entry, icon);
        }
        let label = self.dom.create("span");
        self.dom.set_class_name(label, "tb-overflow-label");
        self.dom.set_text(label, &meta.label);
        self.dom.append(entry, label);
        if meta.checked {
            let check = self.dom.create("span");
            self.dom.set_class_name(check, "tb-overflow-check");
            self.dom.set_attr(check, "aria-hidden", "true");
            self.dom.set_text(check, "✓");
            self.dom.append(entry, check);
        }
        if !meta.shortcut.is_empty() {
            let keys = self.dom.create("kbd");
            self.dom.set_class_name(keys, "tb-overflow-shortcut");
            self.dom.set_text(keys, &shortcut_text(&meta.shortcut));
            self.dom.set_attr(keys, "aria-hidden", "true");
            self.dom.append(entry, keys);
        }
        if meta.disabled {
            self.dom.set_attr(entry, "aria-disabled", "true");
            self.dom.add_class(entry, "tb-overflow-disabled");
            let title = format!("{} — {}", meta.label, meta.reason);
            self.dom.set_attr(entry, "title", &title);
            let reason = self.dom.create("span");
            self.dom.set_class_name(reason, "tb-overflow-reason");
            self.dom.set_text(reason, &meta.reason);
            self.dom.append(entry, reason);
        }
        let type_control = options.type_panel
            && (self.dom.nodes[meta.el].id == "fontFamilySelect" || self.dom.nodes[meta.el].id == "fontSizeInput");
        self.instances[instance_id].entry_actions.insert(
            entry,
            EntryAction { dest: meta.el, disabled: meta.disabled, type_control },
        );
        self.dom.append(menu, entry);
    }

    fn update(&mut self, instance_id: usize) {
        let container = self.instances[instance_id].container;
        let options = self.instances[instance_id].options.clone();
        let btn = self.instances[instance_id].btn;
        let menu = self.instances[instance_id].menu;
        let sources = self.sources_for(container, &options);
        let eligible = sources
            .iter()
            .any(|&source| !self.actionable_elements(source, &options.command_selector).is_empty());
        let overflow = eligible
            && (self.dom.nodes[container].scroll_width > self.dom.nodes[container].client_width + 1.0
                || sources.len() > 1);
        self.dom.toggle_class(btn, "visible", Some(overflow));
        if !overflow {
            self.close_menu(instance_id, false);
        }
        let _ = menu;
    }

    fn ensure_overflow(&mut self, container: usize, options: &OverflowOptions) -> Result<(), String> {
        if self.container_map.contains_key(&container) {
            return Ok(());
        }
        self.instance_count += 1;
        let base = if !self.dom.nodes[container].id.is_empty() {
            self.dom.nodes[container].id.clone()
        } else if !options.app.is_empty() {
            options.app.clone()
        } else {
            "toolbar".to_string()
        };
        let overflow_id = format!("{base}-{}", self.instance_count);
        let btn = self.dom.create("button");
        self.dom.set_attr(btn, "type", "button");
        self.dom.set_id(btn, &format!("toolbar-overflow-btn-{overflow_id}"));
        self.dom.set_class_name(btn, BTN_CLASS);
        let more_label = self.gb_t(&options.more_key, &options.more_fallback);
        self.dom.set_attr(btn, "aria-label", &more_label);
        self.dom.set_attr(btn, "title", &more_label);
        self.dom.set_attr(btn, "aria-haspopup", "menu");
        self.dom.set_attr(btn, "aria-expanded", "false");
        self.dom.nodes[btn].inner_html = "chevron".into();
        let menu = self.dom.create("div");
        self.dom.set_id(menu, &format!("toolbar-overflow-menu-{overflow_id}"));
        self.dom.set_class_name(menu, MENU_CLASS);
        self.dom.nodes[menu].hidden = true;
        self.dom.set_attr(menu, "role", "menu");
        self.dom.set_attr(menu, "aria-label", &more_label);
        let menu_id = self.dom.nodes[menu].id.clone();
        self.dom.set_attr(btn, "aria-controls", &menu_id);
        self.dom.set_attr(btn, "aria-owns", &menu_id);
        let body = self.dom.body;
        self.dom.append(body, menu);
        self.dom.append(container, btn);
        let observer_index = self.observers.len();
        self.observers.push(Observer { target: container, disconnected: false });
        let instance_id = self.instances.len();
        self.instances.push(Instance {
            container,
            btn,
            menu,
            options: options.clone(),
            overflow_id,
            observer: Some(observer_index),
            panel_open: false,
            panel_node: None,
            entry_actions: BTreeMap::new(),
            alive: true,
        });
        self.container_map.insert(container, instance_id);
        if !self.doc_click_bound {
            self.doc_click_bound = true;
        }
        self.update(instance_id);
        Ok(())
    }

    pub fn init(&mut self, options: &OverflowOptions) -> Result<usize, String> {
        if options.roots.is_empty() || options.command_selector.is_empty() {
            return Ok(0);
        }
        let roots = self.dom.doc_query_all(&options.roots);
        let mut count = 0;
        for container in roots {
            if self.container_map.contains_key(&container) {
                continue;
            }
            self.ensure_overflow(container, options)?;
            count += 1;
        }
        Ok(count)
    }

    pub fn instance_for(&self, container: usize) -> Option<usize> {
        self.container_map.get(&container).copied()
    }

    pub fn btn_for(&self, container: usize) -> Option<usize> {
        self.instance_for(container).map(|id| self.instances[id].btn)
    }

    pub fn menu_for(&self, container: usize) -> Option<usize> {
        self.instance_for(container).map(|id| self.instances[id].menu)
    }

    pub fn entries_for_menu(&self, menu: usize) -> Vec<usize> {
        self.menu_entries(menu)
    }

    pub fn btn_visible(&self, container: usize) -> bool {
        self.btn_for(container)
            .map(|btn| self.dom.has_class(btn, "visible"))
            .unwrap_or(false)
    }

    pub fn btn_click(&mut self, container: usize) -> Result<(), String> {
        let instance_id = self.instance_for(container).ok_or_else(|| "overflow instance missing".to_string())?;
        let menu = self.instances[instance_id].menu;
        let btn = self.instances[instance_id].btn;
        let open = !self.dom.nodes[menu].hidden;
        self.close_all(Some(menu));
        if open {
            self.close_menu(instance_id, false);
            return Ok(());
        }
        self.build_menu(instance_id);
        self.dom.nodes[menu].hidden = false;
        self.dom.set_attr(btn, "aria-expanded", "true");
        self.focus_entry(menu, 0);
        Ok(())
    }

    pub fn entry_click(&mut self, entry: usize) -> Result<(), String> {
        let mut found: Option<(usize, usize, bool, bool, bool)> = None;
        for (inst_id, instance) in self.instances.iter().enumerate() {
            if let Some(action) = instance.entry_actions.get(&entry) {
                found = Some((inst_id, action.dest, action.disabled, action.type_control, instance.options.type_panel));
                break;
            }
        }
        let (inst_id, dest, disabled, type_control, type_panel) =
            found.ok_or_else(|| "entry action missing".to_string())?;
        if disabled {
            return Ok(());
        }
        if type_control && type_panel {
            self.open_type_panel(inst_id, dest);
            return Ok(());
        }
        self.close_all(None);
        let tag = self.tag_of(dest);
        if tag == "select" {
            self.dom.focus(dest);
        } else if tag == "input" || tag == "label" {
            self.dom.focus(dest);
            self.dom.click(dest);
        } else {
            self.dom.click(dest);
        }
        Ok(())
    }

    pub fn menu_keydown(&mut self, container: usize, key: &str) -> Result<(), String> {
        let instance_id = self.instance_for(container).ok_or_else(|| "overflow instance missing".to_string())?;
        let menu = self.instances[instance_id].menu;
        let entries = self.menu_entries(menu);
        let current = self
            .dom
            .active_element
            .and_then(|active| entries.iter().position(|&entry| entry == active))
            .map(|pos| pos as i64)
            .unwrap_or(-1);
        let len = entries.len() as i64;
        let next = match key {
            "ArrowDown" => if current < 0 { 0 } else { current + 1 },
            "ArrowUp" => if current < 0 { len - 1 } else { current - 1 },
            "Home" => 0,
            "End" => len - 1,
            "Escape" => {
                if self.instances[instance_id].panel_open {
                    self.close_type_panel(instance_id, true);
                } else {
                    self.close_menu(instance_id, true);
                }
                return Ok(());
            }
            "Tab" => {
                self.close_menu(instance_id, true);
                return Ok(());
            }
            _ => return Ok(()),
        };
        if entries.is_empty() {
            return Ok(());
        }
        self.focus_entry(menu, next);
        Ok(())
    }

    pub fn doc_click(&mut self) -> Result<(), String> {
        self.close_all(None);
        Ok(())
    }

    pub fn destroy(&mut self, container: usize) -> bool {
        let instance_id = match self.container_map.remove(&container) {
            Some(id) => id,
            None => return false,
        };
        self.close_menu(instance_id, false);
        if let Some(observer) = self.instances[instance_id].observer {
            if let Some(item) = self.observers.get_mut(observer) {
                item.disconnected = true;
            }
        }
        let menu = self.instances[instance_id].menu;
        let btn = self.instances[instance_id].btn;
        self.dom.detach(menu);
        self.dom.detach(btn);
        self.instances[instance_id].alive = false;
        true
    }

    pub fn metrics(&self, container: usize) -> Option<OverflowMetrics> {
        let id = self.container_map.get(&container).copied()?;
        let instance = &self.instances[id];
        let visible = self.dom.has_class(instance.btn, "visible");
        let expanded = self.dom.attr(instance.btn, "aria-expanded") == Some("true");
        let items = self.menu_entries(instance.menu).len();
        let focus_returned = self.dom.active_element == Some(instance.btn);
        Some(OverflowMetrics { visible, expanded, items, focus_returned })
    }

    pub fn menu_is_open(&self, container: usize) -> bool {
        self.menu_for(container)
            .map(|menu| self.dom.nodes[menu].hidden == false)
            .unwrap_or(false)
    }

    pub fn set_rect(&mut self, el: usize, rect: Rect) {
        self.dom.nodes[el].rect = rect;
    }

    pub fn set_scroll(&mut self, el: usize, scroll: f64, client: f64) {
        self.dom.nodes[el].scroll_width = scroll;
        self.dom.nodes[el].client_width = client;
    }
}
