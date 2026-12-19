
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Bold,
    Italic,
    Underline,
}

impl Mark {
    fn parse(name: &str) -> Option<Mark> {
        match name {
            "bold" => Some(Mark::Bold),
            "italic" => Some(Mark::Italic),
            "underline" => Some(Mark::Underline),
            _ => None,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Mark::Bold => "strong",
            Mark::Italic => "em",
            Mark::Underline => "u",
        }
    }

    fn all() -> [Mark; 3] {
        [Mark::Bold, Mark::Italic, Mark::Underline]
    }
}

#[derive(Clone, Debug)]
struct Doc {
    chars: Vec<(char, Vec<Mark>)>,
}

impl Doc {
    fn parse(html: &str) -> Result<Self, String> {
        let trimmed = html.trim();
        let inner = if trimmed.starts_with("<p>") && trimmed.ends_with("</p>") {
            &trimmed[3..trimmed.len() - 4]
        } else {
            trimmed
        };
        let mut chars = Vec::new();
        let mut stack: Vec<Mark> = Vec::new();
        let mut rest = inner;
        while !rest.is_empty() {
            if rest.starts_with('<') {
                let close = match rest.find('>') {
                    Some(index) => index,
                    None => return Err(format!("unclosed tag in {html:?}")),
                };
                let raw = &rest[1..close];
                rest = &rest[close + 1..];
                if raw.starts_with('/') {
                    stack.pop();
                } else if raw.starts_with("strong")
                    || raw.starts_with("b")
                    || raw.starts_with("b ")
                {
                    stack.push(Mark::Bold);
                } else if raw.starts_with("em") || raw.starts_with("i") {
                    stack.push(Mark::Italic);
                } else if raw.starts_with("u") {
                    stack.push(Mark::Underline);
                } else if raw.starts_with("span") {
                    if raw.contains("font-weight") && raw.contains("bold") {
                        stack.push(Mark::Bold);
                    } else if raw.contains("font-style") && raw.contains("italic") {
                        stack.push(Mark::Italic);
                    } else if raw.contains("underline") {
                        stack.push(Mark::Underline);
                    } else {
                        stack.push(Mark::Bold);
                    }
                }
                continue;
            }
            let next = match rest.find('<') {
                Some(index) => index,
                None => rest.len(),
            };
            for ch in rest[..next].chars() {
                chars.push((ch, stack.clone()));
            }
            rest = &rest[next..];
        }
        Ok(Self { chars })
    }

    pub(crate) fn text(&self) -> String {
        self.chars.iter().map(|(ch, _)| *ch).collect()
    }

    pub(crate) fn html(&self) -> String {
        let mut out = String::from("<p>");
        let mut index = 0;
        while index < self.chars.len() {
            let marks = &self.chars[index].1;
            let mut end = index + 1;
            while end < self.chars.len() && self.chars[end].1 == *marks {
                end += 1;
            }
            let ordered: Vec<Mark> = Mark::all()
                .iter()
                .filter(|mark| marks.contains(mark))
                .copied()
                .collect();
            for mark in &ordered {
                out.push('<');
                out.push_str(mark.tag());
                out.push('>');
            }
            for (ch, _) in &self.chars[index..end] {
                out.push(*ch);
            }
            for mark in ordered.iter().rev() {
                out.push_str("</");
                out.push_str(mark.tag());
                out.push('>');
            }
            index = end;
        }
        out.push_str("</p>");
        out
    }

    fn mark_state(&self, start: usize, end: usize, mark: Mark) -> bool {
        if end <= start || start >= self.chars.len() {
            return false;
        }
        let limit = end.min(self.chars.len());
        (start..limit).all(|index| self.chars[index].1.contains(&mark))
    }

    fn apply_mark(&mut self, position: usize, length: usize, mark: Mark, active: bool) -> bool {
        let start = position.min(self.chars.len());
        let end = (position + length).min(self.chars.len());
        if end <= start {
            return false;
        }
        let mut changed = false;
        for index in start..end {
            let marks = &mut self.chars[index].1;
            if active {
                if !marks.contains(&mark) {
                    marks.push(mark);
                    changed = true;
                }
            } else if let Some(at) = marks.iter().position(|item| *item == mark) {
                marks.remove(at);
                changed = true;
            }
        }
        changed
    }

    fn apply_delta(&mut self, position: usize, content: &str, remove: usize) {
        let start = position.min(self.chars.len());
        let end = (start + remove).min(self.chars.len());
        self.chars.drain(start..end);
        let inserted: Vec<(char, Vec<Mark>)> = content.chars().map(|ch| (ch, Vec::new())).collect();
        for (offset, item) in inserted.into_iter().enumerate() {
            self.chars.insert((start + offset).min(self.chars.len()), item);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CollabEdit {
    pub(crate) position: usize,
    pub(crate) content: String,
    pub(crate) length: usize,
    pub(crate) remove_length: usize,
    pub(crate) format: String,
    pub(crate) active: bool,
}

#[derive(Clone, Debug)]
struct Pending {
    input_type: String,
    start: usize,
    end: usize,
    text_length: usize,
}

pub(crate) struct Editor {
    doc: Doc,
    pub(crate) edits: Vec<CollabEdit>,
    connected: bool,
    selection: (usize, usize),
    pending: Option<Pending>,
    pending_format: Option<(String, usize, usize)>,
}

fn collab_format_mark(input_type: &str) -> String {
    match input_type {
        "formatBold" => "bold".to_string(),
        "formatItalic" => "italic".to_string(),
        "formatUnderline" => "underline".to_string(),
        _ => String::new(),
    }
}

pub(crate) fn tag_count(html: &str, tag: &str) -> Result<usize, String> {
    let pattern = format!("<{}\\b", regex::escape(tag));
    let re = super::support::regex(&pattern)?;
    Ok(re.find_iter(html).count())
}

impl Editor {
    pub(crate) fn new(html: &str, connected: bool) -> Result<Self, String> {
        Ok(Self {
            doc: Doc::parse(html)?,
            edits: Vec::new(),
            connected,
            selection: (0, 0),
            pending: None,
            pending_format: None,
        })
    }

    pub(crate) fn html(&self) -> String {
        self.doc.html()
    }

    pub(crate) fn text(&self) -> String {
        self.doc.text()
    }

    pub(crate) fn set_selection(&mut self, start: usize, end: usize) {
        self.selection = (start, end);
    }

    pub(crate) fn set_html(&mut self, html: &str) -> Result<(), String> {
        self.doc = Doc::parse(html)?;
        Ok(())
    }

    pub(crate) fn beforeinput(&mut self, input_type: &str) {
        let text_length = self.doc.chars.len();
        self.pending = Some(Pending {
            input_type: input_type.to_string(),
            start: self.selection.0,
            end: self.selection.1,
            text_length,
        });
    }

    pub(crate) fn apply_inline_mark(&mut self, position: usize, length: usize, mark: &str, active: bool) -> bool {
        match Mark::parse(mark) {
            Some(mark) => self.doc.apply_mark(position, length, mark, active),
            None => false,
        }
    }

    pub(crate) fn command(&mut self, command: &str) -> Result<(), String> {
        let mark = Mark::parse(command);
        let (start, end) = self.selection;
        self.pending_format = if mark.is_some() && end > start {
            Some((command.to_string(), start, end - start))
        } else {
            None
        };
        if let Some(mark) = mark {
            let active = !self.doc.mark_state(start, end, mark);
            let length = end.saturating_sub(start);
            self.doc.apply_mark(start, length, mark, active);
        }
        self.input();
        Ok(())
    }

    pub(crate) fn input(&mut self) {
        let pending = self.pending.take();
        let format = self.pending_format.take();
        let format_mark = match &format {
            Some((mark, _, _)) => mark.clone(),
            None => match &pending {
                Some(item) => collab_format_mark(&item.input_type),
                None => String::new(),
            },
        };
        let range = match &format {
            Some((_, position, length)) if *length > 0 => Some((*position, *length)),
            _ => match &pending {
                Some(item) if item.end > item.start => Some((item.start, item.end - item.start)),
                _ => None,
            },
        };
        if !self.connected {
            return;
        }
        if !format_mark.is_empty() {
            if let (Some((position, length)), Some(mark)) = (range, Mark::parse(&format_mark)) {
                let active = self.doc.mark_state(position, position + length, mark);
                self.edits.push(CollabEdit {
                    position,
                    content: String::new(),
                    length,
                    remove_length: 0,
                    format: format_mark,
                    active,
                });
                return;
            }
        }
        if let Some(edit) = self.edit_payload(pending.as_ref()) {
            self.edits.push(edit);
        }
    }

    fn edit_payload(&self, pending: Option<&Pending>) -> Option<CollabEdit> {
        let text: Vec<char> = self.doc.chars.iter().map(|(ch, _)| *ch).collect();
        let new_length = text.len();
        let old_length = match pending {
            Some(item) => item.text_length,
            None => new_length,
        };
        let input_type = match pending {
            Some(item) => item.input_type.as_str(),
            None => "",
        };
        if input_type.starts_with("format") && new_length == old_length {
            return None;
        }
        if let Some(item) = pending {
            let start = item.start.min(old_length);
            let end = item.end.max(start).min(old_length);
            let remove_length = end - start;
            let inserted_end = if new_length + end > old_length {
                new_length + end - old_length
            } else {
                0
            };
            let content: String = if inserted_end > start && inserted_end <= text.len() {
                text[start..inserted_end].iter().collect()
            } else {
                String::new()
            };
            if !content.is_empty() || remove_length > 0 {
                return Some(CollabEdit {
                    position: start,
                    length: content.chars().count(),
                    content,
                    remove_length,
                    format: String::new(),
                    active: true,
                });
            }
        }
        None
    }

    fn apply_remote(&mut self, edit: &CollabEdit) {
        if !edit.format.is_empty() {
            self.apply_inline_mark(edit.position, edit.length, &edit.format, edit.active);
        } else {
            self.doc.apply_delta(edit.position, &edit.content, edit.remove_length);
        }
    }
}

pub(crate) fn deliver(author: &mut Editor, peer: &mut Editor, repeat: usize) -> Vec<CollabEdit> {
    let sent = std::mem::take(&mut author.edits);
    for _ in 0..repeat {
        for edit in &sent {
            peer.apply_remote(edit);
        }
    }
    sent
}

pub(crate) fn first_edit(editor: &Editor) -> Result<CollabEdit, String> {
    match editor.edits.first() {
        Some(edit) => Ok(edit.clone()),
        None => Err("no collaboration edit recorded".to_string()),
    }
}

