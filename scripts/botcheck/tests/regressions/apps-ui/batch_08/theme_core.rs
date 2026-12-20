use serde_json::Value;
use std::collections::BTreeMap;
use super::theme_choice::*;

pub(super) struct Theme {
    pub(super) storage: BTreeMap<String, String>,
    pathname: String,
    media_matches: bool,
    pub(super) media_listeners: usize,
    booted: bool,
    pub(super) saved: Choice,
    pub(super) draft: Option<Choice>,
    active: Resolved,
    revision: u64,
    links: Vec<Link>,
    next_serial: u64,
    pending: Option<Pending>,
    pub(super) attrs: BTreeMap<String, String>,
    pub(super) style_color_scheme: String,
}

impl Theme {
    pub(super) fn new(entries: BTreeMap<String, String>, os_dark: bool, pathname: &str) -> Result<Self, String> {
        let mut theme = Self {
            storage: entries,
            pathname: pathname.to_string(),
            media_matches: os_dark,
            media_listeners: 0,
            booted: false,
            saved: Choice::default_choice(),
            draft: None,
            active: Resolved {
                choice: Choice::default_choice(),
                resolved_scheme: "light".to_string(),
            },
            revision: 0,
            links: Vec::new(),
            next_serial: 1,
            pending: None,
            attrs: BTreeMap::new(),
            style_color_scheme: String::new(),
        };
        theme.saved = theme.read()?;
        theme.active = resolve(&theme.saved, theme.media_matches);
        Ok(theme)
    }

    fn read(&mut self) -> Result<Choice, String> {
        if let Some(raw) = self.storage.get(STORAGE_KEY).cloned() {
            let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            if parsed.get("version").and_then(Value::as_u64) != Some(1) {
                return Ok(Choice::default_choice());
            }
            return Ok(choice_from_json(&parsed));
        }
        let bot = get_bot_id(&self.pathname);
        let candidates = [
            "gb-theme".to_string(),
            format!("gb-theme-{bot}"),
            format!("gb-theme-data-{bot}"),
        ];
        let mut migrated = None;
        for key in &candidates {
            if let Some(value) = legacy(self.storage.get(key).map(String::as_str)) {
                migrated = Some(value);
                break;
            }
        }
        let custom = self.storage.get("gb-accent").cloned();
        let custom_needed = migrated
            .as_ref()
            .map(|choice| choice.accent == "default")
            .unwrap_or(true);
        if custom_needed {
            if let Some(colour) = custom.as_deref().filter(|value| is_hex_colour(value)) {
                let base = migrated.clone().unwrap_or_else(Choice::default_choice);
                migrated = Some(normalize_parts(
                    Some(base.scheme.as_str()),
                    Some("custom"),
                    Some(colour),
                ));
            }
        }
        if let Some(choice) = migrated {
            let _ = self.write(&choice);
            return Ok(choice);
        }
        Ok(Choice::default_choice())
    }

    fn write(&mut self, choice: &Choice) -> Result<(), String> {
        let custom = match &choice.custom {
            Some(value) => json_string(value)?,
            None => "null".to_string(),
        };
        let value = format!(
            "{{\"version\":1,\"scheme\":{},\"accent\":{},\"custom\":{}}}",
            json_string(&choice.scheme)?,
            json_string(&choice.accent)?,
            custom
        );
        self.storage.insert(STORAGE_KEY.to_string(), value.clone());
        if self.storage.get(STORAGE_KEY).map(String::as_str) != Some(value.as_str()) {
            return Err("Appearance write refused".to_string());
        }
        Ok(())
    }

    fn apply_attributes(&mut self, state: &Resolved) {
        self.attrs.insert("data-theme".to_string(), state.choice.accent.clone());
        self.attrs
            .insert("data-color-scheme".to_string(), state.resolved_scheme.clone());
        self.style_color_scheme = state.resolved_scheme.clone();
    }

    fn create_link(&mut self, accent: &str) -> u64 {
        let serial = self.next_serial;
        self.next_serial += 1;
        self.links.push(Link {
            serial,
            id: String::new(),
            dataset_theme_id: accent.to_string(),
        });
        serial
    }

    fn remove_link(&mut self, serial: u64) {
        if let Some(index) = self.links.iter().position(|link| link.serial == serial) {
            self.links.remove(index);
        }
    }

    fn theme_css_serial(&self) -> Option<u64> {
        self.links
            .iter()
            .find(|link| link.id == "theme-css")
            .map(|link| link.serial)
    }

    pub(super) fn boot(&mut self) {
        if self.booted {
            return;
        }
        self.booted = true;
        let active = self.active.clone();
        self.apply_attributes(&active);
        if has_sheet(&active.choice.accent) {
            let serial = self.create_link(&active.choice.accent);
            if let Some(link) = self.links.iter_mut().find(|item| item.serial == serial) {
                link.id = "theme-css".to_string();
            }
        }
        self.media_listeners += 1;
    }

    fn finish_update(&mut self) {
        let base = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        let resolved = resolve(&base, self.media_matches);
        self.active = resolved;
    }

    fn paint(&mut self, state: Resolved, continuation: Continuation) -> Result<Option<bool>, String> {
        if let Some(old_pending) = self.pending.take() {
            self.remove_link(old_pending.serial);
        }
        let old_serial = self.theme_css_serial();
        let old_theme = old_serial
            .and_then(|serial| self.links.iter().find(|link| link.serial == serial))
            .map(|link| link.dataset_theme_id.clone());
        let accent = state.choice.accent.clone();
        if !has_sheet(&accent) || old_theme.as_deref() == Some(accent.as_str()) {
            if !has_sheet(&accent) {
                if let Some(serial) = old_serial {
                    self.remove_link(serial);
                }
            }
            self.apply_attributes(&state);
            self.finish_update();
            return self.run_continuation(continuation, true).map(Some);
        }
        let serial = self.create_link(&accent);
        self.pending = Some(Pending {
            serial,
            old_serial,
            continuation,
        });
        Ok(None)
    }

    fn run_continuation(&mut self, continuation: Continuation, ready: bool) -> Result<bool, String> {
        match continuation {
            Continuation::Preview { previous, next } => {
                if self.draft.as_ref() != Some(&next) {
                    return Ok(ready);
                }
                if !ready {
                    self.draft = previous;
                } else if let Some(draft) = self.draft.clone() {
                    if same_choice(&draft, &self.saved) {
                        self.draft = None;
                    }
                }
                Ok(ready)
            }
            Continuation::Cancel { requested, previous } => {
                if !ready && requested == self.revision {
                    self.draft = previous;
                }
                Ok(ready)
            }
            Continuation::Set {
                requested,
                previous,
                next,
            } => {
                let preview_ready = self.run_continuation(
                    Continuation::Preview { previous, next },
                    ready,
                )?;
                if requested != self.revision {
                    return Ok(false);
                }
                if !preview_ready {
                    return Ok(false);
                }
                self.commit()
            }
        }
    }

    fn begin_update(&mut self, continuation: Continuation) -> Result<Option<bool>, String> {
        let base = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        let next = resolve(&base, self.media_matches);
        self.paint(next, continuation)
    }

    fn normalize_input(&self, input: &Input) -> Choice {
        match input {
            Input::Legacy(raw) => legacy(Some(raw)).unwrap_or_else(Choice::default_choice),
            Input::Choice(choice) => normalize_choice(choice),
        }
    }

    pub(super) fn preview(&mut self, input: &Input) -> Result<Option<bool>, String> {
        let previous = self.draft.as_ref().map(|_| self.active.choice.clone());
        let next = self.normalize_input(input);
        self.revision += 1;
        self.draft = Some(next.clone());
        self.begin_update(Continuation::Preview { previous, next })
    }

    pub(super) fn set(&mut self, input: &Input) -> Result<Option<bool>, String> {
        let previous = self.draft.as_ref().map(|_| self.active.choice.clone());
        let next = self.normalize_input(input);
        self.revision += 1;
        let requested = self.revision;
        self.draft = Some(next.clone());
        self.begin_update(Continuation::Set {
            requested,
            previous,
            next,
        })
    }

    pub(super) fn cancel(&mut self) -> Result<Option<bool>, String> {
        self.revision += 1;
        let requested = self.revision;
        let previous = self.draft.take();
        let continuation = Continuation::Cancel { requested, previous };
        let base = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        let next = resolve(&base, self.media_matches);
        self.paint(next, continuation)
    }

    fn commit(&mut self) -> Result<bool, String> {
        let draft_or_saved = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        if !same_choice(&self.active.choice, &draft_or_saved) {
            return Ok(false);
        }
        let choice = draft_or_saved;
        self.write(&choice)?;
        self.saved = choice;
        self.draft = None;
        Ok(true)
    }

    pub(super) fn reset(&mut self) -> Result<Option<bool>, String> {
        self.set(&Input::Choice(Choice::default_choice()))
    }

    pub(super) fn trigger_last_link(&mut self, ok: bool) -> Result<Option<bool>, String> {
        let last_serial = match self.links.last() {
            Some(link) => link.serial,
            None => return Ok(None),
        };
        let pending = match self.pending.take() {
            Some(pending) if pending.serial == last_serial => pending,
            other => {
                self.pending = other;
                return Ok(None);
            }
        };
        if ok {
            if let Some(old) = pending.old_serial {
                self.remove_link(old);
            }
            if let Some(link) = self
                .links
                .iter_mut()
                .find(|link| link.serial == pending.serial)
            {
                link.id = "theme-css".to_string();
            }
            let base = self.draft.clone().unwrap_or_else(|| self.saved.clone());
            let resolved = resolve(&base, self.media_matches);
            self.apply_attributes(&resolved);
            self.finish_update();
            return self.run_continuation(pending.continuation, true).map(Some);
        }
        self.remove_link(pending.serial);
        self.run_continuation(pending.continuation, false).map(Some)
    }

    pub(super) fn flip(&mut self) -> Result<Option<bool>, String> {
        self.media_matches = !self.media_matches;
        let base = self.draft.clone().unwrap_or_else(|| self.saved.clone());
        if base.scheme == "system" && self.pending.is_none() {
            let saved_choice = self.saved.clone();
            let next = resolve(&saved_choice, self.media_matches);
            return self.paint(next, Continuation::Preview {
                previous: None,
                next: saved_choice,
            });
        }
        Ok(None)
    }

    pub(super) fn storage_event(&mut self, value: &str) -> Result<Option<bool>, String> {
        self.storage.insert(STORAGE_KEY.to_string(), value.to_string());
        self.saved = self.read()?;
        if self.draft.is_some() {
            return Ok(None);
        }
        let saved_choice = self.saved.clone();
        let next = resolve(&saved_choice, self.media_matches);
        self.paint(next, Continuation::Preview {
            previous: None,
            next: saved_choice,
        })
    }

    pub(super) fn current(&self) -> String {
        self.active.choice.accent.clone()
    }

    pub(super) fn current_scheme(&self) -> String {
        self.active.resolved_scheme.clone()
    }
}

