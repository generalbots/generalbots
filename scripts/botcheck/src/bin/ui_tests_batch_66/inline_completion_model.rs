use super::support::regex;

#[derive(Clone, Debug)]
pub struct Ghost {
    pub text: String,
    pub left: f64,
    pub top: f64,
}

#[derive(Clone, Debug)]
struct Active {
    seq: usize,
    value: String,
    caret: usize,
    prefix: String,
    content: String,
}

#[derive(Clone, Debug)]
struct Snapshot {
    prefix: String,
    content: String,
    caret: usize,
}

pub struct World {
    pub draft: String,
    caret: usize,
    checkbox_checked: bool,
    composing: bool,
    pub ghost: Option<Ghost>,
    pub insert_button: Option<(f64, f64)>,
    active: Option<Active>,
    request_seq: usize,
    timer_pending: bool,
    pending_snapshot: Option<(usize, Snapshot)>,
    provider_value: String,
    pub editor_rect: (f64, f64, f64, f64),
    pub modal_children: Vec<String>,
    pub body_children: Vec<String>,
}

impl World {
    pub fn new(provider_value: &str) -> Self {
        Self {
            draft: String::new(),
            caret: 0,
            checkbox_checked: true,
            composing: false,
            ghost: None,
            insert_button: None,
            active: None,
            request_seq: 0,
            timer_pending: false,
            pending_snapshot: None,
            provider_value: provider_value.to_string(),
            editor_rect: (24.0, 180.0, 476.0, 420.0),
            modal_children: Vec::new(),
            body_children: Vec::new(),
        }
    }

    fn text(value: &str) -> String {
        match regex(r"[\u{0000}-\u{001f}\u{007f}\u{202a}-\u{202e}\u{2066}-\u{2069}]") {
            Ok(re) => re.replace_all(value, " ").into_owned(),
            Err(_) => value.to_string(),
        }
    }

    fn snapshot(&self) -> Option<Snapshot> {
        if !self.checkbox_checked || self.composing {
            return None;
        }
        let prefix_raw = self.draft.get(..self.caret)?;
        let value = Self::text(prefix_raw);
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        let chars: Vec<char> = value.chars().collect();
        let start = chars.len().saturating_sub(240);
        let prefix: String = chars[start..].iter().collect();
        Some(Snapshot {
            prefix,
            content: self.draft.clone(),
            caret: self.caret,
        })
    }

    fn range_rect(&self) -> (f64, f64, f64, f64) {
        let (left, top, right, _bottom) = self.editor_rect;
        (left + 12.0, top + 8.0, right - 12.0, top + 28.0)
    }

    fn position(&mut self) {
        let rect = self.range_rect();
        let left = rect.0.max(4.0);
        if let Some(ghost) = self.ghost.as_mut() {
            ghost.left = left;
            ghost.top = (rect.3 + 2.0).max(4.0);
        }
        if self.insert_button.is_some() {
            self.insert_button = Some((left, (rect.3 + 26.0).max(4.0)));
        }
    }

    fn clear(&mut self) {
        self.timer_pending = false;
        self.pending_snapshot = None;
        self.request_seq += 1;
        self.active = None;
        if let Some(ghost) = self.ghost.take() {
            self.modal_children.retain(|item| item != &ghost.text);
        }
        if self.insert_button.take().is_some() {
            self.modal_children
                .retain(|item| item != "gb-mail-inline-insert");
        }
    }

    fn schedule(&mut self) {
        self.clear();
        if !self.checkbox_checked || self.composing {
            return;
        }
        let info = match self.snapshot() {
            Some(value) => value,
            None => return,
        };
        let seq = self.request_seq;
        self.timer_pending = true;
        self.pending_snapshot = Some((seq, info));
    }

    fn normalize(value: &str, prefix: &str) -> String {
        let cleaned = Self::text(value);
        let trimmed = cleaned
            .trim_matches(|c: char| matches!(c, '"' | '\'' | ' ' | '\t' | '\r' | '\n'));
        let trimmed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        let trimmed = trimmed.trim();
        if trimmed.is_empty()
            || trimmed.chars().count() > 180
            || trimmed.contains('<')
            || trimmed.contains('>')
        {
            return String::new();
        }
        let first_char = trimmed
            .chars()
            .next()
            .map(|c| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'));
        if !prefix.is_empty()
            && !prefix.ends_with(char::is_whitespace)
            && first_char != Some(true)
        {
            format!(" {trimmed}")
        } else {
            trimmed.to_string()
        }
    }

    fn place(&mut self, value: String, info: Snapshot, seq: usize) {
        let current = match self.snapshot() {
            Some(value) => value,
            None => return,
        };
        if value.is_empty() || seq != self.request_seq || !same_caret(&info, &current) {
            return;
        }
        self.ghost = Some(Ghost {
            text: value.clone(),
            left: 0.0,
            top: 0.0,
        });
        self.modal_children.push(value.clone());
        self.insert_button = Some((0.0, 0.0));
        self.modal_children
            .push("gb-mail-inline-insert".to_string());
        self.active = Some(Active {
            seq,
            value,
            caret: info.caret,
            prefix: info.prefix,
            content: info.content,
        });
        self.position();
    }

    pub fn run_timers(&mut self) {
        if !self.timer_pending {
            return;
        }
        self.timer_pending = false;
        let (seq, info) = match self.pending_snapshot.take() {
            Some(value) => value,
            None => return,
        };
        let value = Self::normalize(&self.provider_value, &info.prefix);
        self.place(value, info, seq);
    }

    pub fn start_typing(&mut self, value: &str) {
        self.draft = value.to_string();
        self.caret = value.len();
        self.schedule();
    }

    pub fn set_caret(&mut self, offset: usize) {
        self.caret = offset;
    }

    fn same_caret_current(&self, active: &Active) -> bool {
        let current = match self.snapshot() {
            Some(value) => value,
            None => return false,
        };
        active.caret == current.caret
            && active.prefix == current.prefix
            && active.content == current.content
    }

    fn accept(&mut self) -> bool {
        let suggestion = match self.active.clone() {
            Some(value) => value,
            None => return false,
        };
        if suggestion.seq != self.request_seq {
            return false;
        }
        if !self.same_caret_current(&suggestion) {
            self.clear();
            return false;
        }
        self.active = None;
        let pos = suggestion.caret;
        if pos > self.draft.len() || !self.draft.is_char_boundary(pos) {
            self.clear();
            return false;
        }
        let prefix = self.draft[..pos].to_string();
        let suffix = self.draft[pos..].to_string();
        self.draft = format!("{prefix}{}{suffix}", suggestion.value);
        self.caret = pos + suggestion.value.len();
        self.clear();
        true
    }

    pub fn keydown(&mut self, key: &str) -> bool {
        if key == "Escape" && self.active.is_some() {
            self.clear();
            return true;
        }
        if key == "Tab" && self.active.is_some() && self.accept() {
            return true;
        }
        false
    }

    pub fn selection_change(&mut self) {
        if let Some(active) = self.active.clone() {
            if !self.same_caret_current(&active) {
                self.clear();
            }
        }
    }

    pub fn ghost_text(&self) -> Option<&str> {
        self.ghost.as_ref().map(|ghost| ghost.text.as_str())
    }

    pub fn occurrence_count(&self, needle: &str) -> usize {
        self.draft.matches(needle).count()
    }
}

fn same_caret(expected: &Snapshot, current: &Snapshot) -> bool {
    expected.caret == current.caret
        && expected.prefix == current.prefix
        && expected.content == current.content
}

pub fn open_suggestion(world: &mut World, text: &str) -> bool {
    world.start_typing(text);
    world.run_timers();
    world.ghost_text().is_some()
}
