use crate::apps_ui::batch_59::folder_root::support::{js_len, plain_text, regex};

#[derive(Clone, Debug)]
pub struct CollabEdit {
    pub position: usize,
    pub content: String,
    pub length: usize,
    pub remove_length: usize,
    pub format: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Replacement {
    pub position: usize,
    pub html: String,
    pub text_length: usize,
    pub remove_length: usize,
}

#[derive(Clone, Debug)]
pub struct DocsRun {
    pub article: String,
    pub connected: bool,
    pub editor_bound: bool,
    pub edits: Vec<CollabEdit>,
    pub typing: Vec<usize>,
    pub autosaves: Vec<String>,
    pub statuses: Vec<(String, bool)>,
    pub pending_replace: Option<Replacement>,
    pub stored_text_length: usize,
    pub caret: usize,
}

fn utf16_slice(text: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let from = start.min(units.len());
    let to = end.min(units.len()).max(from);
    String::from_utf16_lossy(&units[from..to])
}

impl DocsRun {
    pub fn new(html: &str, connected: bool, editor_bound: bool) -> Self {
        Self {
            article: html.to_string(),
            connected,
            editor_bound,
            edits: Vec::new(),
            typing: Vec::new(),
            autosaves: Vec::new(),
            statuses: Vec::new(),
            pending_replace: None,
            stored_text_length: js_len(&plain_text(html)),
            caret: 0,
        }
    }

    fn emit_complete_replace(&mut self, replacement: &Replacement) -> bool {
        if !self.connected {
            return false;
        }
        self.typing.push(replacement.position);
        self.edits.push(CollabEdit {
            position: replacement.position,
            content: replacement.html.clone(),
            length: js_len(&replacement.html),
            remove_length: replacement.remove_length,
            format: Some("html".to_string()),
        });
        true
    }

    fn dispatch_editor_input(&mut self) {
        if !self.editor_bound {
            return;
        }
        let Some(replacement) = self.pending_replace.take() else {
            return;
        };
        if self.connected {
            self.typing.push(replacement.position);
            self.edits.push(CollabEdit {
                position: replacement.position,
                content: replacement.html.clone(),
                length: js_len(&replacement.html),
                remove_length: replacement.remove_length,
                format: Some("html".to_string()),
            });
            self.stored_text_length = replacement.text_length;
        }
    }

    pub fn translate(&mut self, lang: &str, translated: &str) -> bool {
        let previous_text = plain_text(&self.article);
        let previous_length = js_len(&previous_text);
        self.article = translated.to_string();
        let text_length = js_len(&plain_text(&self.article));
        let replacement = Replacement {
            position: 0,
            html: self.article.clone(),
            text_length,
            remove_length: previous_length,
        };
        self.pending_replace = Some(replacement);
        self.dispatch_editor_input();
        if let Some(pending) = self.pending_replace.take() {
            self.emit_complete_replace(&pending);
        }
        self.statuses
            .push((format!("Translated to {lang}"), false));
        self.autosaves.push(self.article.clone());
        true
    }

    pub fn ordinary_input(&mut self, new_html: &str) {
        self.article = new_html.to_string();
        let text = plain_text(&self.article);
        let new_length = js_len(&text);
        let old_length = self.stored_text_length;
        if new_length > old_length {
            let delta = new_length - old_length;
            if self.caret < delta {
                return;
            }
            let position = self.caret - delta;
            let content = utf16_slice(&text, position, self.caret);
            if self.connected {
                self.typing.push(position);
                self.edits.push(CollabEdit {
                    position,
                    length: js_len(&content),
                    content: content.clone(),
                    remove_length: 0,
                    format: None,
                });
            }
            self.stored_text_length = old_length + js_len(&content);
        } else if new_length < old_length {
            let delta = old_length - new_length;
            if self.connected {
                self.typing.push(self.caret);
                self.edits.push(CollabEdit {
                    position: self.caret,
                    content: String::new(),
                    length: 0,
                    remove_length: delta,
                    format: None,
                });
            }
            self.stored_text_length = new_length;
        }
    }

    pub fn set_caret(&mut self, offset: usize) {
        self.caret = offset;
    }
}

pub fn replay_html(html: &str, edit: &CollabEdit) -> String {
    if edit.format.as_deref() == Some("html") {
        return edit.content.clone();
    }
    let text = plain_text(html);
    let units: Vec<u16> = text.encode_utf16().collect();
    let position = edit.position.min(units.len());
    let remove = edit.remove_length;
    let end = (position + remove).min(units.len());
    let mut out: Vec<u16> = Vec::new();
    out.extend_from_slice(&units[..position]);
    out.extend(edit.content.encode_utf16());
    out.extend_from_slice(&units[end..]);
    String::from_utf16_lossy(&out)
}

pub fn blocks_text(html: &str) -> Vec<String> {
    let re = regex(
        r"(?is)<h([1-6])\b[^>]*>([\s\S]*?)</h[1-6]>|<p\b[^>]*>([\s\S]*?)</p>|<blockquote\b[^>]*>([\s\S]*?)</blockquote>",
    );
    let mut out = Vec::new();
    for captures in re.captures_iter(html) {
        if let (Some(level), Some(body)) = (captures.get(1), captures.get(2)) {
            out.push(format!("h{}:{}", level.as_str(), plain_text(body.as_str())));
        } else if let Some(body) = captures.get(3) {
            out.push(format!("p:{}", plain_text(body.as_str())));
        } else if let Some(body) = captures.get(4) {
            out.push(format!("blockquote:{}", plain_text(body.as_str())));
        }
    }
    out
}

pub fn blocks_joined(html: &str) -> String {
    blocks_text(html).join(" | ")
}
