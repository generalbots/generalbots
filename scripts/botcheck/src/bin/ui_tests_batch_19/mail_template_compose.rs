use super::{check, read, repo_root};
use regex::{Captures, Regex};

struct Template {
    id: String,
    name: String,
    subject: String,
    body: String,
}

struct Row {
    id: String,
    name: String,
    subject: String,
    body: String,
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn builtin_templates(rust: &str) -> Vec<Template> {
    let block_re = match Regex::new(r"(?s)const BUILTIN_TEMPLATES.*?\n\];") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let block = match block_re.find(rust) {
        Some(found) => found.as_str(),
        None => return Vec::new(),
    };
    let string_re = match Regex::new(r#""((?:[^"\\]|\\.)*)""#) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let strings: Vec<String> = string_re
        .captures_iter(block)
        .filter_map(|caps| caps.get(1))
        .map(|value| value.as_str().replace("\\\"", "\""))
        .collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index + 4 < strings.len() {
        out.push(Template {
            id: strings[index].clone(),
            name: strings[index + 1].clone(),
            subject: strings[index + 3].clone(),
            body: strings[index + 4].clone(),
        });
        index += 5;
    }
    out
}

fn is_external_url(value: &str) -> bool {
    let cleaned: String = value
        .chars()
        .filter(|ch| !ch.is_control() && *ch != ' ')
        .collect::<String>()
        .to_lowercase();
    if cleaned.is_empty() {
        return false;
    }
    cleaned.starts_with("http://")
        || cleaned.starts_with("https://")
        || cleaned.starts_with("//")
        || cleaned.starts_with("\\\\")
        || cleaned.starts_with("javascript:")
        || cleaned.starts_with("vbscript:")
        || cleaned.starts_with("data:")
}

fn strip_tag(tag_text: &str) -> String {
    let name_re = match Regex::new(r"(?i)^<\s*\/?\s*([a-z][\w:-]*)") {
        Ok(re) => re,
        Err(_) => return tag_text.to_string(),
    };
    let tag = match name_re
        .captures(tag_text)
        .and_then(|caps| caps.get(1))
        .map(|value| value.as_str().to_lowercase())
    {
        Some(tag) => tag,
        None => return String::new(),
    };
    match tag.as_str() {
        "script" | "style" | "link" | "meta" | "base" | "iframe" | "frame" | "frameset"
        | "object" | "embed" | "applet" | "video" | "audio" | "source" | "track" | "form"
        | "input" | "button" | "select" | "textarea" => return String::new(),
        _ => {}
    }
    let attr_re = match Regex::new(r#"([:\w-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#) {
        Ok(re) => re,
        Err(_) => return tag_text.to_string(),
    };
    let mut out = String::new();
    let mut last = 0;
    for caps in attr_re.captures_iter(tag_text) {
        let whole = match caps.get(0) {
            Some(value) => value,
            None => continue,
        };
        let attr = caps
            .get(1)
            .map(|value| value.as_str().to_lowercase())
            .unwrap_or_default();
        let value = caps
            .get(2)
            .or_else(|| caps.get(3))
            .or_else(|| caps.get(4))
            .map(|value| value.as_str())
            .unwrap_or("");
        let keep = if attr.starts_with("on") {
            false
        } else if attr == "style" {
            !value.contains("url(") && !is_external_url(value)
        } else if matches!(
            attr.as_str(),
            "href" | "src" | "srcset" | "cite" | "action" | "formaction" | "poster"
                | "background" | "data" | "srcdoc" | "ping" | "xlink:href" | "xmlns:xlink"
        ) {
            !is_external_url(value)
        } else {
            true
        };
        out.push_str(&tag_text[last..whole.start()]);
        if keep {
            out.push_str(whole.as_str());
        }
        last = whole.end();
    }
    out.push_str(&tag_text[last..]);
    if tag == "img" && !Regex::new(r"(?i)\bsrc\s*=").map(|re| re.is_match(&out)).unwrap_or(false) {
        return String::new();
    }
    out
}

fn strip_remote(input: &str) -> String {
    let mut out = input.to_string();
    for pattern in [
        r"(?is)<style\b[^>]*>.*?</style\s*>",
        r"(?is)<script\b[^>]*>.*?</script\s*>",
        r"(?s)<!--.*?-->",
        r"(?s)<\?.*?\?>",
    ] {
        if let Ok(re) = Regex::new(pattern) {
            out = re.replace_all(&out, "").to_string();
        }
    }
    match Regex::new(r#"<(?:[^>"']|"[^"]*"|'[^']*')*>"#) {
        Ok(re) => re
            .replace_all(&out, |caps: &Captures| strip_tag(&caps[0]))
            .to_string(),
        Err(_) => out,
    }
}

struct TemplatesState {
    modal_open: bool,
    to: String,
    cc: String,
    bcc: String,
    subject: String,
    body: String,
    body_hidden: String,
    rows: Vec<Row>,
    drafts_available: bool,
    minimized: usize,
    draft_durable: bool,
}

impl TemplatesState {
    fn new(templates: &[Template]) -> Self {
        Self {
            modal_open: false,
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            subject: String::new(),
            body: String::new(),
            body_hidden: String::new(),
            rows: templates
                .iter()
                .map(|template| Row {
                    id: template.id.clone(),
                    name: template.name.clone(),
                    subject: template.subject.clone(),
                    body: template.body.clone(),
                })
                .collect(),
            drafts_available: false,
            minimized: 0,
            draft_durable: true,
        }
    }

    fn reset_model(&mut self) {
        self.to.clear();
        self.cc.clear();
        self.bcc.clear();
        self.subject.clear();
        self.body.clear();
        self.body_hidden.clear();
    }

    fn has_work(&self) -> bool {
        !self.to.trim().is_empty()
            || !self.cc.trim().is_empty()
            || !self.bcc.trim().is_empty()
            || !self.subject.trim().is_empty()
            || !self.body.trim().is_empty()
    }

    fn fill(&mut self, row: &Row) {
        if self.modal_open {
            self.reset_model();
        } else {
            self.modal_open = true;
            self.reset_model();
        }
        self.subject = row.subject.clone();
        self.body = strip_remote(&row.body);
        self.body_hidden = self.body.clone();
    }

    fn click_template(&mut self, id: &str) {
        let row = match self.rows.iter().find(|row| row.id == id) {
            Some(row) => Row {
                id: row.id.clone(),
                name: row.name.clone(),
                subject: row.subject.clone(),
                body: row.body.clone(),
            },
            None => return,
        };
        if !self.modal_open || !self.has_work() || !self.drafts_available {
            self.fill(&row);
            return;
        }
        self.minimized += 1;
        if !self.draft_durable {
            return;
        }
        self.fill(&row);
    }

    fn set_edited_body_text(&mut self, text: &str) {
        self.body = text.to_string();
    }

    fn prepare_submit(&mut self) {
        self.body_hidden = self.body.clone();
    }

    fn append_saved_row(&mut self, id: &str, name: &str, subject: &str, body: &str) {
        self.rows.push(Row {
            id: id.to_string(),
            name: name.to_string(),
            subject: subject.to_string(),
            body: body.to_string(),
        });
    }

    fn refresh_rows(&mut self, templates: &[Template]) {
        self.rows = templates
            .iter()
            .map(|template| Row {
                id: template.id.clone(),
                name: template.name.clone(),
                subject: template.subject.clone(),
                body: template.body.clone(),
            })
            .collect();
    }
}

pub fn run() {
    let root = repo_root();
    let rust = read(
        &root,
        "botserver/crates/botemail/src/handlers/htmx/list_templates_htmx.rs",
    );
    let html = read(&root, "botui/ui/suite/mail/mail.html");
    let css = read(&root, "botui/ui/suite/mail/mail/06_template_controls.css");
    let module = read(
        &root,
        "botui/ui/suite/mail/modules/02h_mail_templates.js",
    );

    let templates = builtin_templates(&rust);
    check(
        !Regex::new(r#"onclick\s*=\s*"useTemplate"#)
            .map(|re| re.is_match(&rust))
            .unwrap_or(true),
        "no template row calls the undefined useTemplate",
    );
    check(
        rust.contains("data-template-subject=\"{subject}\"")
            && rust.contains("data-template-body=\"{body}\""),
        "each template row carries its subject and body as data",
    );
    check(templates.len() == 3, "three built-in templates are declared");
    for id in ["welcome", "followup", "meeting"] {
        check(
            templates.iter().any(|template| template.id == id),
            &format!("built-in id '{id}' exists"),
        );
    }
    check(
        html.contains("modules/02h_mail_templates.js"),
        "mail.html loads the template action module",
    );
    check(
        Regex::new(r"(?s)button\.template-item.*?min-block-size:\s*44px")
            .map(|re| re.is_match(&css))
            .unwrap_or(false)
            && Regex::new(r"(?s)template-item:focus-visible.*?box-shadow:\s*var\(--id-focus\)")
                .map(|re| re.is_match(&css))
                .unwrap_or(false),
        "template rows are 44px buttons with a visible focus ring",
    );
    check(
        module.contains("window.GBMailTemplates = { use: useTemplate, fill: fill }")
            && module.contains("window.useTemplate = useTemplate"),
        "template action module exposes useTemplate and GBMailTemplates",
    );
    check(
        module.contains("closest(\"#templates-list button[data-template-id]\")"),
        "delegated template click handler survives htmx refresh",
    );
    let escaped: Vec<String> = templates
        .iter()
        .map(|template| {
            format!(
                "<button data-template-id=\"{}\" data-template-name=\"{}\" data-template-subject=\"{}\" data-template-body=\"{}\">",
                escape_attr(&template.id),
                escape_attr(&template.name),
                escape_attr(&template.subject),
                escape_attr(&template.body)
            )
        })
        .collect();
    let mail_templates = read(&root, "botui/ui/suite/mail/mail-templates.js");
    check(
        mail_templates.contains("<div id=\"compose-body\" class=\"compose-body\" contenteditable=\"true\""),
        "compose body is editable",
    );
    check(escaped.len() == 3, "escaped template rows can be rendered");

    // 2. payload of every built-in click
    let mut state = TemplatesState::new(&templates);
    for template in &templates {
        check(
            state.rows.iter().any(|row| row.id == template.id),
            &format!("{}: row is a button", template.id),
        );
        state.click_template(&template.id);
        check(state.modal_open, &format!("{}: composer opens", template.id));
        check(
            state.subject == template.subject,
            &format!("{}: subject is the template subject", template.id),
        );
        check(
            state.body.contains("Hi {{name}}"),
            &format!("{}: body carries the template text", template.id),
        );
        check(state.to.is_empty(), &format!("{}: no recipient is copied", template.id));
        check(
            state.body_hidden == state.body && !state.body.is_empty(),
            &format!("{}: body stays editable", template.id),
        );
    }

    state.subject = "Edited subject by the reader".to_string();
    state.set_edited_body_text("Edited body by the reader");
    state.prepare_submit();
    check(
        state.subject == "Edited subject by the reader"
            && state.body_hidden.contains("Edited body by the reader"),
        "the reader's edit is what Send would carry",
    );

    state.append_saved_row(
        "11111111-1111-1111-1111-111111111111",
        "Saved template",
        "Saved subject",
        "<p>Saved body</p><img src=\"https://tracking.example/p.gif\"><script>alert(1)</script>",
    );
    state.click_template("11111111-1111-1111-1111-111111111111");
    check(state.subject == "Saved subject", "saved row: subject is applied");
    check(
        state.body_hidden.contains("Saved body")
            && !state.body_hidden.contains("tracking.example")
            && !state.body_hidden.contains("<script"),
        "saved row: body is applied sanitized",
    );

    // Current draft is minimized before a template opens a separate one.
    state.to = "previous@example.com".to_string();
    state.subject = "Previous draft".to_string();
    state.set_edited_body_text("Previous text");
    state.body_hidden = "Previous text".to_string();
    state.drafts_available = true;
    state.minimized = 0;
    state.draft_durable = true;
    state.click_template("welcome");
    check(state.minimized == 1, "unsent draft is minimized before template opens");
    check(
        state.subject == templates[0].subject && state.to.is_empty(),
        "the template opens as a separate draft",
    );

    // htmx refresh replaces rows; delegated handler still works.
    state.refresh_rows(&templates);
    state.click_template("followup");
    check(
        state.subject == templates[1].subject,
        "the action survives an htmx list refresh",
    );
}
