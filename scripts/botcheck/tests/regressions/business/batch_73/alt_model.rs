use super::support::html_escape;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub name: &'static str,
    pub size: usize,
    pub kind: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FormValue {
    File(FileRef),
    Text(String),
}

#[derive(Clone, Debug)]
pub(super) struct FormEntry {
    pub(super) name: String,
    pub(super) value: FormValue,
}

#[derive(Clone, Debug)]
pub(super) struct FormData {
    pub(super) entries: Vec<FormEntry>,
}

impl FormData {
    fn append_file(&mut self, name: &str, file: &FileRef, filename: &str) {
        let _ = filename;
        self.entries.push(FormEntry {
            name: name.to_string(),
            value: FormValue::File(file.clone()),
        });
    }

    fn append_text(&mut self, name: &str, value: String) {
        self.entries.push(FormEntry {
            name: name.to_string(),
            value: FormValue::Text(value),
        });
    }

    pub(super) fn get_file(&self, name: &str) -> Option<FileRef> {
        for entry in &self.entries {
            if entry.name == name {
                if let FormValue::File(file) = &entry.value {
                    return Some(file.clone());
                }
            }
        }
        None
    }

    pub(super) fn get_text(&self, name: &str) -> Option<String> {
        for entry in &self.entries {
            if entry.name == name {
                if let FormValue::Text(value) = &entry.value {
                    return Some(value.clone());
                }
            }
        }
        None
    }
}

pub fn clean(value: &str) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|ch| {
        ch == '"' || ch == '\'' || ch == '\u{201c}' || ch == '\u{201d}'
    });
    trimmed.trim().to_string()
}

pub fn language_supported(code: &str) -> bool {
    code == "en"
}

pub fn build_prompt(style: &str, purpose: &str) -> String {
    let prompt = if style == "detailed" {
        "Describe this image in two or three sentences for use as a caption."
    } else {
        "Describe this image in one short sentence for use as alternative text."
    };
    let context = match purpose {
        "product-listing" => "It appears in a product listing.",
        "catalog" => "It appears in a product catalog.",
        "support" => "It appears in a customer support reply.",
        _ => "",
    };
    format!("{prompt}{}{}", if context.is_empty() { "" } else { " " }, context)
        + " Do not guess brands, prices or text you cannot see."
}

pub(super) fn build_form_data(file: &FileRef, style: &str, purpose: &str) -> FormData {
    let mut form = FormData {
        entries: Vec::new(),
    };
    let name = if file.name.is_empty() { "image" } else { file.name };
    form.append_file("file", file, name);
    form.append_text("prompt", build_prompt(style, purpose));
    form
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub text: String,
    pub backend: String,
}

pub fn read_description(description: Option<&str>, backend: Option<&str>) -> Option<Description> {
    let raw = description?;
    let text = clean(raw);
    if text.is_empty() {
        return None;
    }
    Some(Description {
        text,
        backend: backend.unwrap_or("").to_string(),
    })
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub file: Option<FileRef>,
    pub text: String,
    pub draft: String,
    pub pending: String,
    pub manual: bool,
    pub decorative: bool,
    pub status: String,
    pub backend: String,
    pub language: String,
    pub language_supported: bool,
}

#[derive(Clone, Debug)]
pub enum DescribeResult {
    Ok(Option<(String, String)>),
    Err,
}

pub struct AltController {
    file: Option<FileRef>,
    style: String,
    language: String,
    purpose: String,
    decorative: bool,
    draft: String,
    text: String,
    manual: bool,
    pending: String,
    status: String,
    request_id: u64,
    calls: usize,
    backend: String,
    message: String,
}

impl AltController {
    pub fn new(purpose: &str) -> Self {
        Self {
            file: None,
            style: "concise".to_string(),
            language: "en".to_string(),
            purpose: purpose.to_string(),
            decorative: false,
            draft: String::new(),
            text: String::new(),
            manual: false,
            pending: String::new(),
            status: "idle".to_string(),
            request_id: 0,
            calls: 0,
            backend: String::new(),
            message: String::new(),
        }
    }

    pub fn provider_calls(&self) -> usize {
        self.calls
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            file: self.file.clone(),
            text: self.text.clone(),
            draft: self.draft.clone(),
            pending: self.pending.clone(),
            manual: self.manual,
            decorative: self.decorative,
            status: self.status.clone(),
            backend: self.backend.clone(),
            language: self.language.clone(),
            language_supported: language_supported(&self.language),
        }
    }

    pub fn set_file(&mut self, file: Option<FileRef>) -> Snapshot {
        self.file = file;
        self.request_id += 1;
        self.draft.clear();
        self.text.clear();
        self.pending.clear();
        self.manual = false;
        self.decorative = false;
        self.backend.clear();
        self.message.clear();
        self.status = "idle".to_string();
        self.snapshot()
    }

    pub fn set_text(&mut self, value: &str) -> Snapshot {
        self.text = value.to_string();
        self.manual = clean(&self.text) != clean(&self.draft);
        if self.status == "compare" && !self.manual {
            self.pending.clear();
        }
        self.snapshot()
    }

    pub fn set_language(&mut self, code: &str) -> Snapshot {
        self.language = if code.is_empty() { "en" } else { code }.to_string();
        if !language_supported(&self.language) {
            self.status = "language-unavailable".to_string();
        } else if self.status == "language-unavailable" {
            self.status = if clean(&self.text).is_empty() { "idle" } else { "ready" }.to_string();
        }
        self.snapshot()
    }

    pub fn set_decorative(&mut self, on: bool) -> Snapshot {
        self.decorative = on;
        self.pending.clear();
        if self.decorative {
            self.status = "decorative".to_string();
        } else if self.status == "decorative" {
            self.status = if clean(&self.text).is_empty() { "idle" } else { "ready" }.to_string();
        }
        self.snapshot()
    }

    pub fn begin_suggest(&mut self) -> Option<u64> {
        if self.file.is_none() {
            self.status = "manual".to_string();
            return None;
        }
        if self.decorative {
            self.status = "decorative".to_string();
            return None;
        }
        if !language_supported(&self.language) {
            self.status = "language-unavailable".to_string();
            return None;
        }
        self.request_id += 1;
        self.calls += 1;
        self.status = "loading".to_string();
        self.message.clear();
        Some(self.request_id)
    }

    pub fn settle(&mut self, request_id: u64, result: DescribeResult) -> Snapshot {
        if request_id != self.request_id {
            self.status = "stale".to_string();
            return self.snapshot();
        }
        match result {
            DescribeResult::Err => {
                self.status = "failed".to_string();
                self.manual = true;
                self.message = "failed".to_string();
                self.snapshot()
            }
            DescribeResult::Ok(payload) => {
                let parsed = match payload {
                    Some((description, backend)) => {
                        read_description(Some(&description), Some(&backend))
                    }
                    None => None,
                };
                let parsed = match parsed {
                    Some(value) => value,
                    None => {
                        self.status = "failed".to_string();
                        self.manual = true;
                        self.message = "empty".to_string();
                        return self.snapshot();
                    }
                };
                self.backend = parsed.backend;
                if self.manual && clean(&self.text) != clean(&self.draft) {
                    self.pending = parsed.text;
                    self.status = "compare".to_string();
                    return self.snapshot();
                }
                self.draft = parsed.text.clone();
                self.text = parsed.text;
                self.manual = false;
                self.status = "ready".to_string();
                self.snapshot()
            }
        }
    }

    pub fn suggest_now(&mut self, result: DescribeResult) -> Snapshot {
        match self.begin_suggest() {
            Some(request_id) => self.settle(request_id, result),
            None => self.snapshot(),
        }
    }

    pub fn copy(&mut self, clipboard: Option<&mut Vec<String>>) -> (bool, String, bool, String) {
        if self.decorative {
            return match clipboard {
                None => (false, String::new(), false, "clipboard".to_string()),
                Some(sink) => {
                    sink.push(String::new());
                    self.status = "decorative-copied".to_string();
                    (true, String::new(), true, String::new())
                }
            };
        }
        let value = self.text.trim().to_string();
        if value.is_empty() {
            self.status = "empty-copy".to_string();
            return (false, String::new(), false, "empty".to_string());
        }
        match clipboard {
            None => (false, value, false, "clipboard".to_string()),
            Some(sink) => {
                sink.push(value.clone());
                self.status = if self.pending.is_empty() { "copied" } else { "compare" }.to_string();
                (true, value, false, String::new())
            }
        }
    }

    pub fn use_suggestion(&mut self) -> Snapshot {
        if !self.pending.is_empty() {
            self.draft = self.pending.clone();
            self.text = self.pending.clone();
            self.pending.clear();
            self.manual = false;
            self.status = "ready".to_string();
        }
        self.snapshot()
    }

    pub fn keep_mine(&mut self) -> Snapshot {
        self.pending.clear();
        self.status = if clean(&self.text).is_empty() { "idle" } else { "ready" }.to_string();
        self.snapshot()
    }
}

fn status_text(snapshot: &Snapshot) -> String {
    match snapshot.status.as_str() {
        "loading" => "Writing a draft…".to_string(),
        "ready" => {
            if snapshot.backend.is_empty() {
                "Review and edit it before copying.".to_string()
            } else {
                format!("Draft by {} · Review and edit it before copying.", snapshot.backend)
            }
        }
        "compare" => "A new draft arrived. Compare it with your text before replacing it.".to_string(),
        "failed" => "The draft could not be written. Your text was kept. Write the alternative text yourself; nothing will be published.".to_string(),
        "stale" => "The image changed while a draft was pending; the old draft was discarded.".to_string(),
        "language-unavailable" => "Choose English: the caption service cannot write in that language yet.".to_string(),
        "decorative" => "A decorative image needs no description; copying it copies an empty value on purpose.".to_string(),
        "decorative-copied" => "Empty alternative text copied".to_string(),
        "copied" => "Alternative text copied".to_string(),
        "empty-copy" => "Write some text first.".to_string(),
        "manual" => "Write the alternative text yourself; nothing will be published.".to_string(),
        _ => String::new(),
    }
}

pub fn render_alt(controller: &AltController) -> String {
    let snapshot = controller.snapshot();
    let lang_options = [
        ("en", "English", true),
        ("pt-BR", "Portuguese (Brazil)", false),
        ("es", "Spanish", false),
    ]
    .iter()
    .map(|(code, label, supported)| {
        format!(
            r#"<option value="{}"{}{}>{}</option>"#,
            html_escape(code),
            if *code == snapshot.language { " selected" } else { "" },
            if *supported { "" } else { " disabled" },
            html_escape(label)
        )
    })
    .collect::<Vec<_>>()
    .join("");
    format!(
        r#"<section class="vision-description" aria-labelledby="visionAltHeading"><div class="vision-alt-head"><h4 id="visionAltHeading" class="evidence-heading">Alternative text</h4></div><p id="visionAltHint" class="vision-alt-guidance">Name what matters and avoid repeating nearby caption text.</p><div class="vision-alt-controls"><label class="vision-alt-field"><select data-alt-style><option value="concise" selected>Concise description</option><option value="detailed">Longer caption</option></select></label><label class="vision-alt-field"><select data-alt-language">{lang_options}</select></label><label class="vision-alt-decorative"><input type="checkbox" id="visionAltDecorative"{checked}> This image is decorative</label></div><p class="vision-alt-guidance" id="visionAltLanguageNote">Only English is available for drafts.</p><textarea id="visionAltText" class="vision-alt-text" rows="7" spellcheck="true" aria-describedby="visionAltHint" placeholder="Write or edit the alternative text here.">{text}</textarea><div class="vision-alt-actions"><button type="button" class="btn btn-sm" data-alt-suggest>Suggest draft</button><button type="button" class="btn btn-sm btn-primary" data-alt-copy>Copy alternative text</button></div><div class="vision-alt-compare" id="visionAltCompare"{compare_hidden}><p class="vision-alt-guidance">Draft to compare: {pending}</p></div><p class="vision-alt-status" id="visionAltStatus" role="status" aria-live="polite">{status}</p></section>"#,
        lang_options = lang_options,
        checked = if snapshot.decorative { " checked" } else { "" },
        text = html_escape(&snapshot.text),
        compare_hidden = if snapshot.status == "compare" { "" } else { " hidden" },
        pending = html_escape(&snapshot.pending),
        status = html_escape(&status_text(&snapshot))
    )
}

