impl ThemeRun {
    fn remove_link(&mut self, link_id: usize) {
        if let Some(link) = self.links.get_mut(link_id) {
            link.alive = false;
        }
        self.live_links.retain(|&id| id != link_id);
    }

    fn apply_attributes(&mut self) {
        let accent = self.active.choice.accent.clone();
        let scheme = self.active.resolved_scheme.clone();
        self.attrs.insert("data-theme".into(), accent);
        self.attrs.insert("data-color-scheme".into(), scheme.clone());
        self.color_scheme = scheme;
    }

    fn apply_attributes_resolved(&mut self, resolved: &Resolved) {
        self.attrs.insert("data-theme".into(), resolved.choice.accent.clone());
        self.attrs.insert("data-color-scheme".into(), resolved.resolved_scheme.clone());
        self.color_scheme = resolved.resolved_scheme.clone();
    }

    fn resolve_current(&self) -> Resolved {
        let choice = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        resolve_choice(choice, false)
    }

    fn announce(&mut self, detail: &Resolved, _source: &str) {
        self.events.push("gb:themechange".into());
        self.changes.push(detail.choice.accent.clone());
        if self.attrs.get("data-theme").map(|v| v.as_str()) != Some(detail.choice.accent.as_str()) {
            self.errors.push("data-theme mismatch in event".into());
        }
        if self.attrs.get("data-color-scheme").map(|v| v.as_str()) != Some(detail.resolved_scheme.as_str()) {
            self.errors.push("data-color-scheme mismatch in event".into());
        }
        if self.color_scheme != detail.resolved_scheme {
            self.errors.push("style color-scheme mismatch in event".into());
        }
        if let Some(active) = self.active_link() {
            if self.links[active].theme_id.as_deref() != Some(detail.choice.accent.as_str()) {
                self.errors.push("active link theme mismatch".into());
            }
            if self.links[active].media != "all" {
                self.errors.push("active link media not all".into());
            }
        }
        if self.live_links.len() > 1 {
            self.errors.push("old link not detached before announcement".into());
        }
    }

    fn dispatch_plain(&mut self, event: &str) {
        self.events.push(event.to_string());
    }

    fn write_saved(&mut self, choice: &ThemeChoice) -> Result<(), String> {
        let payload = serde_json::json!({
            "version": 1,
            "scheme": &choice.scheme,
            "accent": &choice.accent,
            "custom": &choice.custom,
        });
        let text = payload.to_string();
        self.storage.insert("gb-appearance".into(), text.clone());
        self.writes += 1;
        require(self.storage.get("gb-appearance").map(|v| v.as_str()) == Some(text.as_str()), "Appearance write refused")
    }

    fn commit(&mut self) -> bool {
        let chosen = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        if !same_choice(&self.active.choice, &chosen) {
            return false;
        }
        if self.write_saved(&chosen).is_err() {
            return false;
        }
        self.saved = chosen;
        self.draft = None;
        self.draft_id = None;
        self.dispatch_plain("gb:appearance-saved");
        true
    }

    fn translate(&mut self, key: &str, fallback: &str, params: Option<(&str, &str)>) -> String {
        self.translations.push(key.to_string());
        let mut text = fallback.to_string();
        if let Some((name, value)) = params {
            text = text.replace(&format!("{{{name}}}"), value);
            text = text.replace(&format!("{{ {name} }}"), value);
        }
        text
    }

    fn theme_name_for(&mut self, input: &ChoiceInput) -> String {
        let resolved = normalize(input.clone());
        let accent = resolved.accent;
        if let Some((_, name)) = THEMES.iter().find(|entry| entry.0 == accent.as_str()) {
            if accent == "default" {
                return self.translate("settings-theme-default", *name, None);
            }
            if accent == "high-contrast" {
                return self.translate("theme-high-contrast", *name, None);
            }
            return (*name).to_string();
        }
        self.translate("label-custom", "Custom", None)
    }

    fn paint(&mut self, next: Resolved, done: Box<dyn FnOnce(&mut ThemeRun, Option<bool>)>) {
        if let Some(pending) = self.pending_sheet.take() {
            self.remove_link(pending.link_id);
            (pending.done)(self, None);
        }
        let old = self.active_link();
        let old_matches = old
            .and_then(|id| self.links[id].theme_id.as_deref())
            .map(|id| id == next.choice.accent.as_str())
            .unwrap_or(false);
        if !has_sheet(&next.choice.accent) || old_matches {
            if !has_sheet(&next.choice.accent) {
                if let Some(old_id) = old {
                    self.remove_link(old_id);
                }
            }
            self.apply_attributes_resolved(&next);
            done(self, Some(true));
            return;
        }
        let accent = next.choice.accent.clone();
        let href = theme_href(&accent);
        let link_id = self.links.len();
        self.links.push(Link {
            id: String::new(),
            theme_id: Some(accent),
            media: "not all".into(),
            href,
            alive: true,
        });
        self.live_links.push(link_id);
        self.pending_sheet = Some(PendingSheet { link_id, old_link: old, done });
    }

    fn update(
        &mut self,
        next: Resolved,
        source: &'static str,
        cb: Box<dyn FnOnce(&mut ThemeRun, Option<bool>)>,
    ) {
        let complete: Box<dyn FnOnce(&mut ThemeRun, Option<bool>)> = Box::new(move |run, ok| {
            if ok == Some(true) {
                let resolved = run.resolve_current();
                let changed = !same_choice(&run.active.choice, &resolved.choice)
                    || run.active.resolved_scheme != resolved.resolved_scheme;
                run.active = resolved;
                if changed {
                    let detail_choice = run.active.choice.clone();
                    let detail_scheme = run.active.resolved_scheme.clone();
                    let detail = Resolved { choice: detail_choice, resolved_scheme: detail_scheme };
                    run.announce(&detail, source);
                }
            }
            cb(run, ok);
        });
        self.paint(next, complete);
    }

    pub fn trigger_load(&mut self, link_id: usize) -> Result<(), String> {
        if self.pending_sheet.as_ref().map(|p| p.link_id) != Some(link_id) {
            return Ok(());
        }
        let pending = self.pending_sheet.take().ok_or_else(|| "missing pending sheet".to_string())?;
        if let Some(old) = pending.old_link {
            self.remove_link(old);
        }
        if let Some(link) = self.links.get_mut(link_id) {
            link.media = "all".into();
        }
        let collision = self.live_links.iter().any(|&id| id != link_id && self.links[id].id == "theme-css");
        if collision {
            self.errors.push("only one active theme link at a time".into());
        }
        if let Some(link) = self.links.get_mut(link_id) {
            link.id = "theme-css".into();
        }
        let resolved = self.resolve_current();
        self.apply_attributes_resolved(&resolved);
        (pending.done)(self, Some(true));
        Ok(())
    }

    pub fn trigger_error(&mut self, link_id: usize) -> Result<(), String> {
        if self.pending_sheet.as_ref().map(|p| p.link_id) != Some(link_id) {
            return Ok(());
        }
        let pending = self.pending_sheet.take().ok_or_else(|| "missing pending sheet".to_string())?;
        self.remove_link(pending.link_id);
        (pending.done)(self, Some(false));
        Ok(())
    }

    fn apply_preview_post(&mut self, my_id: u64, ok: Option<bool>, previous: &Option<ThemeChoice>) {
        if self.draft_id == Some(my_id) {
            if ok == Some(false) {
                self.draft = previous.clone();
                self.draft_id = if previous.is_some() { Some(0) } else { None };
            } else if ok == Some(true) {
                let current = self.draft.clone().unwrap_or_else(|| self.saved.clone());
                if same_choice(&current, &self.saved) {
                    self.draft = None;
                    self.draft_id = None;
                }
            }
        }
    }

    pub fn preview_theme(&mut self, input: ChoiceInput) -> Pending {
        let pending = Pending::new();
        let previous = if self.draft.is_some() { Some(self.active.choice.clone()) } else { None };
        self.revision += 1;
        self.next_draft_id += 1;
        let my_id = self.next_draft_id;
        self.draft = Some(normalize(input));
        self.draft_id = Some(my_id);
        let next = self.resolve_current();
        let cell = pending.cell.clone();
        self.update(next, "appearance", Box::new(move |run, ok| {
            run.apply_preview_post(my_id, ok, &previous);
            store_op(&cell, ok);
        }));
        pending
    }

    fn state_set_impl(&mut self, input: ChoiceInput, on_result: Box<dyn FnOnce(&mut ThemeRun, Option<bool>)>) {
        let previous = if self.draft.is_some() { Some(self.active.choice.clone()) } else { None };
        self.revision += 1;
        let requested = self.revision;
        self.next_draft_id += 1;
        let my_id = self.next_draft_id;
        self.draft = Some(normalize(input));
        self.draft_id = Some(my_id);
        let next = self.resolve_current();
        self.update(next, "appearance", Box::new(move |run, ok| {
            run.apply_preview_post(my_id, ok, &previous);
            let out = if requested != run.revision || ok.is_none() {
                None
            } else if ok == Some(false) {
                Some(false)
            } else {
                Some(run.commit())
            };
            on_result(run, out);
        }));
    }

    pub fn state_set(&mut self, input: ChoiceInput) -> Pending {
        let pending = Pending::new();
        let cell = pending.cell.clone();
        self.state_set_impl(input, Box::new(move |_, out| store_op(&cell, out)));
        pending
    }

    pub fn manager_set(&mut self, input: ChoiceInput) -> Pending {
        let pending = Pending::new();
        let cell = pending.cell.clone();
        let retry_input = input.clone();
        self.state_set_impl(input, Box::new(move |run, out| {
            if out != Some(false) {
                store_op(&cell, out);
                return;
            }
            let name = run.theme_name_for(&retry_input);
            let title = run.translate("theme-load-failed-title", "Theme not changed", None);
            let body = run.translate(
                "theme-load-failed-body",
                "The theme \"{theme}\" could not be loaded. The previous theme was kept.",
                Some(("theme", &name)),
            );
            run.toasts.push(Toast {
                title,
                body,
                kind: "error".into(),
                retry_input: retry_input.clone(),
            });
            store_op(&cell, Some(false));
        }));
        pending
    }

    pub fn load_theme(&mut self, name: &str) -> Pending {
        self.manager_set(named(name))
    }

    pub fn cancel(&mut self) -> Pending {
        let pending = Pending::new();
        self.revision += 1;
        let requested = self.revision;
        let previous = self.draft.take();
        self.draft_id = None;
        let next = self.resolve_current();
        let cell = pending.cell.clone();
        self.update(next, "appearance", Box::new(move |run, ok| {
            if ok == Some(false) && requested == run.revision {
                run.draft = previous.clone();
                run.draft_id = if previous.is_some() { Some(0) } else { None };
            }
            store_op(&cell, ok);
        }));
        pending
    }

    pub fn retry_toast(&mut self, index: usize) -> Result<Pending, String> {
        let input = self
            .toasts
            .get(index)
            .ok_or_else(|| format!("toast {index} not found"))?
            .retry_input
            .clone();
        Ok(self.manager_set(input))
    }
}
