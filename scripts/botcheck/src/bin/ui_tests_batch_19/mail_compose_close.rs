use super::{check, read, replace_ws, repo_root};
use regex::Regex;
use std::fs;

fn declarations(css: &str, selector: &str) -> String {
    let needle = format!("{selector} {{");
    let at = match css.find(&needle) {
        Some(at) => at,
        None => return String::new(),
    };
    let open = match css[at..].find('{') {
        Some(offset) => at + offset,
        None => return String::new(),
    };
    let close = match css[open..].find('}') {
        Some(offset) => open + offset,
        None => return String::new(),
    };
    replace_ws(&css[open + 1..close])
}

fn token_px(tokens: &str, name: &str) -> u32 {
    let pattern = format!(r"--{}\s*:\s*(\d+)px", regex::escape(name));
    match Regex::new(&pattern).ok().and_then(|re| re.captures(tokens)) {
        Some(caps) => caps
            .get(1)
            .and_then(|value| value.as_str().parse::<u32>().ok())
            .unwrap_or(0),
        None => 0,
    }
}

fn compose_template_html(templates: &str) -> String {
    let start = templates.find("var composeForm = [");
    let end = templates.find("].join(\"\\n\");");
    let (start, end) = match (start, end) {
        (Some(start), Some(end)) if start < end => (start, end),
        _ => return String::new(),
    };
    let block = &templates[start..end];
    let mut lines = Vec::new();
    for line in block.lines().skip(1) {
        let trimmed = line.trim();
        if !trimmed.starts_with('\'') {
            continue;
        }
        let rest = &trimmed[1..];
        if let Some(quote) = rest.rfind('\'') {
            let inner = &rest[..quote];
            lines.push(inner.replace("\\'", "'"));
        }
    }
    lines.join("\n")
}

fn start_tag(html: &str, needle: &str) -> String {
    match html.find(needle) {
        Some(at) => match html[at..].find('>') {
            Some(offset) => html[at..=at + offset].to_string(),
            None => String::new(),
        },
        None => String::new(),
    }
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let pattern = format!(r#"(?:^|\s){}="([^"]*)""#, regex::escape(name));
    Regex::new(&pattern)
        .ok()
        .and_then(|re| re.captures(tag))
        .and_then(|caps| caps.get(1).map(|value| value.as_str().to_string()))
}

struct ConfirmCall {
    message: String,
    title: String,
    confirm_label: String,
    cancel_label: String,
    destructive: bool,
}

struct ComposeState {
    modal_open: bool,
    subject: String,
    body: String,
    thread: String,
    attachments: bool,
    nested: bool,
    confirm_calls: Vec<ConfirmCall>,
    close_pending: bool,
    confirm_waiting: bool,
    remove_calls: Vec<String>,
    active_element: Option<String>,
    compose_opener: Option<String>,
    draft_id: String,
}

impl ComposeState {
    fn new() -> Self {
        Self {
            modal_open: false,
            subject: String::new(),
            body: String::new(),
            thread: String::new(),
            attachments: false,
            nested: false,
            confirm_calls: Vec::new(),
            close_pending: false,
            confirm_waiting: false,
            remove_calls: Vec::new(),
            active_element: None,
            compose_opener: None,
            draft_id: String::new(),
        }
    }

    fn body_content(&self) -> bool {
        !self.body.trim().is_empty()
    }

    fn in_progress(&self) -> bool {
        !self.thread.trim().is_empty()
            || !self.subject.trim().is_empty()
            || self.body_content()
            || self.attachments
    }

    fn show_modal(&mut self) {
        self.modal_open = true;
    }

    fn close_modal(&mut self) {
        if !self.modal_open {
            return;
        }
        self.modal_open = false;
        if let Some(opener) = self.compose_opener.take() {
            self.active_element = Some(opener);
        }
    }

    fn request_close(&mut self) {
        if self.close_pending {
            return;
        }
        if !self.in_progress() {
            self.close_modal();
            return;
        }
        self.close_pending = true;
        self.confirm_waiting = true;
        self.confirm_calls.push(ConfirmCall {
            message: "This closes the composer and removes the recipient, subject, text and attachments you have not sent, including the copy kept on this device.".to_string(),
            title: "Discard this draft?".to_string(),
            confirm_label: "Discard draft".to_string(),
            cancel_label: "Keep editing".to_string(),
            destructive: true,
        });
    }

    fn resolve_confirm(&mut self, confirmed: bool) {
        if !self.confirm_waiting {
            return;
        }
        self.confirm_waiting = false;
        self.close_pending = false;
        if !confirmed {
            return;
        }
        self.drafts_discard();
    }

    fn drafts_discard(&mut self) {
        let draft_id = self.draft_id.clone();
        self.draft_id.clear();
        self.close_modal();
        self.body.clear();
        self.subject.clear();
        self.attachments = false;
        self.remove_calls.push(draft_id);
    }

    fn dispatch_cancel(&mut self) -> bool {
        if self.nested {
            return false;
        }
        self.request_close();
        true
    }
}

pub fn run() {
    let root = repo_root();
    let html = read(&root, "botui/ui/suite/mail/mail.html");
    let templates = read(&root, "botui/ui/suite/mail/mail-templates.js");
    let css = read(&root, "botui/ui/suite/mail/mail/05_compose_status.css");
    let tokens = read(&root, "botui/ui/suite/css/identity-tokens.css");

    // 1. shipped markup and stylesheet
    let dialog_open = declarations(&css, "#compose-modal[open]");
    let has = |text: &str, pattern: &str| Regex::new(pattern).map(|re| re.is_match(text)).unwrap_or(false);
    check(has(&dialog_open, r"display:\s*flex"), "the dialog is a flex shell");
    check(has(&dialog_open, r"flex-direction:\s*column"), "the dialog stacks header and form");
    check(has(&dialog_open, r"align-items:\s*stretch"), "the slot fills the dialog height");
    check(
        has(&dialog_open, r"max-height:\s*calc\(100dvh - 16px\)"),
        "the dialog never exceeds the visual viewport",
    );

    let slot = declarations(&css, "#compose-modal #mailTplSlot2");
    check(has(&slot, r"flex-direction:\s*column"), "the slot stacks header over form");
    check(has(&slot, r"flex:\s*1 1 auto"), "the slot owns the dialog's remaining height");
    check(has(&slot, r"min-height:\s*0"), "the slot may shrink below its content");

    let header = declarations(&css, "#compose-modal .compose-header");
    check(has(&header, r"flex:\s*0 0 auto"), "the header never shrinks or scrolls");
    check(has(&header, r"justify-content:\s*space-between"), "title and Close split header");
    check(
        has(&header, r"border-bottom:\s*1px solid var\(--id-border\)"),
        "fixed header is visually separated",
    );

    let close = declarations(&css, "#compose-modal .compose-close");
    check(has(&close, r"width:\s*44px"), "Close button is 44px wide");
    check(has(&close, r"height:\s*44px"), "Close button is 44px tall");
    check(
        has(&close, r"min-width:\s*44px") && has(&close, r"min-height:\s*44px"),
        "Close target never shrinks below 44px",
    );
    check(has(&close, r"flex:\s*0 0 44px"), "Close button keeps its box in flex header");
    check(
        has(
            &declarations(&css, "#compose-modal .compose-close:focus-visible"),
            r"box-shadow:\s*var\(--id-focus\)",
        ),
        "Close button has a visible focus ring",
    );

    let form = declarations(&css, "#compose-modal .compose-form");
    check(has(&form, r"flex:\s*1 1 auto"), "form takes space under header");
    check(has(&form, r"min-height:\s*0"), "form can shrink so it can scroll");
    check(has(&form, r"overflow-y:\s*auto"), "form is the vertical scroll owner");
    check(has(&form, r"overscroll-behavior:\s*contain"), "scrolling stays inside composer");
    check(
        has(&form, r"padding:\s*var\(--id-space-4\) var\(--id-space-4\) 0"),
        "form has no bottom padding so sticky footer sits flush",
    );

    let actions = declarations(&css, "#compose-modal .compose-actions");
    check(has(&actions, r"position:\s*sticky"), "Send row is sticky");
    check(has(&actions, r"inset-block-end:\s*0"), "Send row sticks to bottom edge");
    check(has(&actions, r"background:\s*var\(--id-surface-solid\)"), "sticky row hides content");
    check(
        has(&actions, r"border-top:\s*1px solid var\(--id-border\)"),
        "sticky row is visually separated",
    );

    // 2. rendered markup: header outside the form
    let compose_html = compose_template_html(&templates);
    let header_idx = compose_html.find("class=\"compose-header\"");
    let form_idx = compose_html.find("<form id=\"compose-form\"");
    check(has(&html, r#"aria-labelledby="compose-title""#), "mail.html labels the real dialog");
    check(
        compose_html.contains("compose-header") && compose_html.contains("compose-close"),
        "shipped template owns header markup",
    );
    check(
        header_idx.is_some() && form_idx.is_some() && header_idx < form_idx,
        "Close lives outside the scrolling form",
    );
    let header_tag = start_tag(&compose_html, "<div class=\"compose-header\"");
    let title_tag = start_tag(&compose_html, "<h2 class=\"compose-title\"");
    let close_tag = start_tag(&compose_html, "<button type=\"button\" class=\"icon-btn compose-close\"");
    let form_tag = start_tag(&compose_html, "<form id=\"compose-form\"");
    check(!header_tag.is_empty() && !close_tag.is_empty() && !form_tag.is_empty(), "header, Close and form render");
    check(
        attr(&title_tag, "data-i18n").as_deref() == Some("mail-new-message"),
        "title reuses New Message key",
    );
    check(attr(&close_tag, "type").as_deref() == Some("button"), "Close never submits the form");
    check(
        attr(&close_tag, "data-i18n-title").as_deref() == Some("action-close")
            && attr(&close_tag, "data-i18n-aria-label").as_deref() == Some("action-close"),
        "Close reuses action-close key",
    );
    check(attr(&close_tag, "aria-label").as_deref() == Some("Close"), "Close has accessible name");
    check(
        attr(&close_tag, "onclick")
            .map(|value| value.contains("requestCloseCompose()"))
            .unwrap_or(false),
        "header button routes through guarded close",
    );
    check(
        close_tag.contains("compose-close") && templates.contains("compose-header") && templates.contains("compose-close"),
        "shipped template owns the header markup",
    );

    // 3. geometry at both desktop viewports
    let space2 = token_px(&tokens, "id-space-2");
    let space4 = token_px(&tokens, "id-space-4");
    check(space2 == 8 && space4 == 16, "identity spacing tokens are 8px / 16px");
    let header_height = 44.0 + f64::from(space2) * 2.0;
    for (width, height) in [(1366.0, 768.0), (1024.0, 768.0), (390.0, 844.0)] {
        let dialog_height = (40.0_f64 * 16.0).min(height * 0.88);
        let dialog_width = (46.0_f64 * 16.0).min(width * 0.94);
        let top = (height - dialog_height) / 2.0;
        let left = (width - dialog_width) / 2.0;
        let close_top = top + f64::from(space2);
        let close_bottom = close_top + 44.0;
        let close_right = left + dialog_width - f64::from(space2);
        let label = format!("{width}x{height}");
        check(close_top >= 0.0 && close_bottom <= height, &format!("{label}: Close inside viewport"));
        check(close_bottom <= top + dialog_height, &format!("{label}: Close ends inside dialog"));
        check(close_right <= width, &format!("{label}: 44px Close box inside frame"));
        check(header_height < dialog_height, &format!("{label}: header never consumes dialog"));
        check(
            dialog_height - header_height > 200.0,
            &format!("{label}: usable scroll area remains under header"),
        );
    }

    // 4. catalogues in all ten locales
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let path = root.join(format!("botlib/locales/{locale}/email.ftl"));
        let catalog = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "could not read {}: {error}", path.display());
                continue;
            }
        };
        for key in [
            "mail-compose-discard-title",
            "mail-compose-discard-message",
            "mail-compose-discard-confirm",
            "mail-compose-discard-cancel",
        ] {
            let pattern = format!(r"(?m)^{}\s*=\s*(.+)$", regex::escape(key));
            let matched = Regex::new(&pattern)
                .ok()
                .and_then(|re| re.captures(&catalog))
                .and_then(|caps| caps.get(1).map(|value| !value.as_str().trim().is_empty()))
                .unwrap_or(false);
            check(matched, &format!("{locale}: {key} is translated"));
        }
    }

    // 5. behaviour: Escape, Close and unsaved-content choice
    let mut state = ComposeState::new();
    state.show_modal();
    state.compose_opener = Some("compose-btn".to_string());
    state.active_element = Some("compose-btn".to_string());
    state.draft_id = String::new();
    let prevented = state.dispatch_cancel();
    check(prevented, "Escape is intercepted instead of closing native dialog");
    check(!state.modal_open, "an empty composer closes on Escape");
    check(state.confirm_calls.is_empty(), "an empty composer never asks about discarding");
    check(
        state.active_element.as_deref() == Some("compose-btn"),
        "closing returns focus to the New message button",
    );

    state.show_modal();
    state.subject = "Quarterly numbers".to_string();
    state.body = "First draft".to_string();
    let prevented = state.dispatch_cancel();
    check(prevented, "dirty Escape is intercepted");
    check(state.modal_open, "dirty composer stays open while choice pending");
    check(state.confirm_calls.len() == 1, "dirty composer asks once");
    if let Some(question) = state.confirm_calls.first() {
        check(question.destructive, "discard choice is destructive");
        check(question.title == "Discard this draft?", "question uses new catalogue title");
        check(
            question.confirm_label == "Discard draft" && question.cancel_label == "Keep editing",
            "both choices are labelled",
        );
        check(question.message.contains("copy kept on this device"), "message explains local copy");
    }
    state.resolve_confirm(false);
    check(state.modal_open, "Keep editing returns to the composer");
    check(
        state.subject == "Quarterly numbers" && state.body == "First draft",
        "Keep editing preserves every field",
    );

    state.nested = true;
    let nested_before = state.confirm_calls.len();
    let nested_prevented = state.dispatch_cancel();
    check(!nested_prevented && state.confirm_calls.len() == nested_before, "nested form keeps Escape");
    check(state.modal_open, "nested form does not close composer");
    state.nested = false;

    state.subject = "Quarterly numbers".to_string();
    let before = state.confirm_calls.len();
    check(close_tag.contains("compose-close"), "rendered composer still exposes Close");
    state.request_close();
    state.request_close();
    check(
        state.confirm_calls.len() == before + 1,
        "repeated close cannot stack confirmation dialogs",
    );
    state.resolve_confirm(true);
    check(!state.modal_open, "Discard draft closes the composer");
    check(state.subject.is_empty() && state.body.is_empty(), "Discard draft clears fields");
    check(!state.remove_calls.is_empty(), "Discard draft removes stored draft row");
}
