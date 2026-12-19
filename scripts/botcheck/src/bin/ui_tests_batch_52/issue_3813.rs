use super::support::{read, regex, repo_root};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

fn read_css(file: &Path, suite_dir: &Path) -> String {
    if !file.exists() {
        return String::new();
    }
    let source = fs::read_to_string(file).unwrap_or_default();
    let import = regex(r#"@import\s+url\(\s*["']?([^"')]+)["']?\s*\)\s*;"#);
    let mut out = String::new();
    let mut last = 0usize;
    for captures in import.captures_iter(&source) {
        let whole = captures.get(0).unwrap_or_else(|| { assert!(false, "import match"); unreachable!() });
        let href = captures.get(1).unwrap_or_else(|| { assert!(false, "import href"); unreachable!() }).as_str();
        out.push_str(&source[last..whole.start()]);
        let target = href.split('?').next().unwrap_or(href);
        let resolved: PathBuf = if let Some(rest) = target.strip_prefix("/suite/") {
            suite_dir.join(rest)
        } else {
            file.parent().unwrap_or_else(|| Path::new(".")).join(target)
        };
        out.push_str(&read_css(&resolved, suite_dir));
        last = whole.end();
    }
    out.push_str(&source[last..]);
    out
}

#[derive(Clone, Debug)]
struct CssBlock {
    prelude: String,
    body: String,
}

fn css_blocks(source: &str) -> Vec<CssBlock> {
    let clean = regex(r"/\*[\s\S]*?\*/").replace_all(source, "").to_string();
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < clean.len() {
        let open = match clean[index..].find('{') {
            Some(offset) => index + offset,
            None => break,
        };
        let mut depth = 1i32;
        let mut close = open + 1;
        while close < clean.len() {
            match bytes[close] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            close += 1;
        }
        let prelude = clean[index..open].trim().to_string();
        let body_end = close.min(clean.len());
        let body = if open + 1 <= body_end {
            clean[open + 1..body_end].to_string()
        } else {
            String::new()
        };
        out.push(CssBlock { prelude, body });
        if close >= clean.len() {
            break;
        }
        index = close + 1;
    }
    out
}

fn norm(text: &str) -> String {
    regex(r"\s+").replace_all(text, " ").trim().to_string()
}

fn media_allows(prelude: &str, width: f64, height: f64) -> bool {
    let max_w = regex(r"max-width:\s*([\d.]+)px");
    let min_w = regex(r"min-width:\s*([\d.]+)px");
    let max_h = regex(r"max-height:\s*([\d.]+)px");
    let min_h = regex(r"min-height:\s*([\d.]+)px");
    if let Some(caps) = max_w.captures(prelude) {
        if width > caps[1].parse::<f64>().unwrap_or(0.0) {
            return false;
        }
    }
    if let Some(caps) = min_w.captures(prelude) {
        if width < caps[1].parse::<f64>().unwrap_or(0.0) {
            return false;
        }
    }
    if let Some(caps) = max_h.captures(prelude) {
        if height > caps[1].parse::<f64>().unwrap_or(0.0) {
            return false;
        }
    }
    if let Some(caps) = min_h.captures(prelude) {
        if height < caps[1].parse::<f64>().unwrap_or(0.0) {
            return false;
        }
    }
    true
}

fn cascade_walk(
    source: &str,
    width: f64,
    height: f64,
    selector: &str,
    declarations: &mut Vec<String>,
) {
    let wanted = norm(selector);
    for block in css_blocks(source) {
        if block.prelude.starts_with('@') {
            if block.prelude.starts_with("@media") && media_allows(&block.prelude, width, height) {
                cascade_walk(&block.body, width, height, selector, declarations);
            }
            continue;
        }
        let hit = block
            .prelude
            .split(',')
            .any(|part| norm(part) == wanted);
        if hit {
            declarations.push(norm(&block.body));
        }
    }
}

fn cascade(source: &str, width: f64, height: f64, selector: &str) -> String {
    let mut declarations = Vec::new();
    cascade_walk(source, width, height, selector, &mut declarations);
    declarations.join(";")
}

fn has(body: &str, pattern: &str) -> bool {
    Regex::new(pattern)
        .unwrap_or_else(|error| { assert!(false, "bad pattern {pattern}: {error}"); unreachable!() })
        .is_match(body)
}

fn extract_compose_form(templates: &str) -> String {
    let start = templates
        .find("var composeForm = [")
        .unwrap_or_else(|| { assert!(false, "composeForm array start"); unreachable!() })
        + "var composeForm = [".len();
    let end = templates[start..]
        .find(r#"].join("\n");"#)
        .unwrap_or_else(|| { assert!(false, "composeForm array end"); unreachable!() })
        + start;
    let slice = &templates[start..end];
    let chars: Vec<char> = slice.chars().collect();
    let mut index = 0usize;
    let mut parts = Vec::new();
    while index < chars.len() {
        let ch = chars[index];
        if ch == '/' && index + 1 < chars.len() && chars[index + 1] == '/' {
            index += 2;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if ch == '\'' {
            index += 1;
            let mut literal = String::new();
            while index < chars.len() {
                let current = chars[index];
                index += 1;
                if current == '\\' && index < chars.len() {
                    let escaped = chars[index];
                    index += 1;
                    match escaped {
                        'n' => literal.push('\n'),
                        't' => literal.push('\t'),
                        'r' => literal.push('\r'),
                        '\'' => literal.push('\''),
                        '"' => literal.push('"'),
                        '\\' => literal.push('\\'),
                        other => literal.push(other),
                    }
                } else if current == '\'' {
                    break;
                } else {
                    literal.push(current);
                }
            }
            parts.push(literal);
            continue;
        }
        index += 1;
    }
    parts.join("\n")
}

fn div_inner(html: &str, marker: &str) -> Option<String> {
    let start = html.find(marker)? + marker.len();
    let rest = &html[start..];
    let mut depth = 1i32;
    let mut cursor = 0usize;
    while let Some(rel) = rest[cursor..].find('<') {
        let at = cursor + rel;
        let tail = &rest[at..];
        if tail.starts_with("</div") {
            depth -= 1;
            if depth == 0 {
                return Some(rest[..at].to_string());
            }
        } else if tail.starts_with("<div")
            && tail
                .as_bytes()
                .get(4)
                .map(|byte| byte.is_ascii_whitespace() || *byte == b'>')
                .unwrap_or(false)
        {
            depth += 1;
        }
        cursor = at + 1;
    }
    None
}

fn direct_button_count(inner: &str) -> usize {
    let mut depth = 0i32;
    let mut count = 0usize;
    let mut cursor = 0usize;
    while let Some(rel) = inner[cursor..].find('<') {
        let at = cursor + rel;
        let tail = &inner[at..];
        if tail.starts_with("</div") {
            depth -= 1;
        } else if tail.starts_with("<div")
            && tail
                .as_bytes()
                .get(4)
                .map(|byte| byte.is_ascii_whitespace() || *byte == b'>')
                .unwrap_or(false)
        {
            depth += 1;
        } else if tail.starts_with("<button") && depth == 0 {
            count += 1;
        }
        cursor = at + 1;
    }
    count
}

fn button_tag_for(html: &str, command: &str) -> Option<String> {
    let needle = format!("data-gb-command=\"{command}\"");
    let at = html.find(&needle)?;
    let open = html[..at].rfind("<button")?;
    let close = html[at..].find('>')? + at;
    Some(html[open..=close].to_string())
}

fn css_pair(file: &str, suite_dir: &Path) -> String {
    read_css(&suite_dir.join(file), suite_dir)
}

#[test]
fn mail_mobile_toolbar_keeps_attach_formatting_and_send() {
    let root = repo_root();
    let suite_dir = root.join("botui/ui/suite");
    let base_css = format!(
        "{}\n{}\n{}",
        css_pair("mail/mail/02_modal.css", &suite_dir),
        css_pair("mail/mail/03_attachment_chip.css", &suite_dir),
        css_pair("mail/mail/05_compose_status.css", &suite_dir)
    );
    let full_css = format!(
        "{}\n{}",
        css_pair("mail/mail.css", &suite_dir),
        css_pair("css/components/01_button.css", &suite_dir)
    );
    assert!(!full_css.is_empty(), "mail stylesheet manifest loads");

    // 1. Legacy hide rule still exists, and the ID rule outranks it.
    let legacy = cascade(&base_css, 390.0, 844.0, ".compose-toolbar");
    assert!(has(&legacy, r"display:\s*none"), "legacy <=768px hide rule missing: {legacy}");
    let phone_toolbar = cascade(&base_css, 390.0, 844.0, "#compose-modal .compose-toolbar");
    assert!(has(&phone_toolbar, r"display:\s*flex"), "phone toolbar is display:flex");
    assert!(has(&phone_toolbar, r"flex-wrap:\s*nowrap"), "phone toolbar never wraps");
    assert!(has(&phone_toolbar, r"min-height:\s*44px"), "phone toolbar row is 44px tall");
    assert!(has(&phone_toolbar, r"overflow-x:\s*auto"), "phone toolbar is horizontal scroller");
    assert!(has(&phone_toolbar, r"overflow-y:\s*hidden"), "phone toolbar never vertical scroller");

    // 2. Attach first, every control a 44px target.
    let attach = cascade(
        &base_css,
        390.0,
        844.0,
        r#"#compose-modal .compose-toolbar [data-gb-command="mail.attach"]"#,
    );
    assert!(has(&attach, r"order:\s*-1"), "Attach is ordered first on phones");
    let controls = cascade(&base_css, 390.0, 844.0, "#compose-modal .compose-toolbar button");
    assert!(
        has(&controls, r"min-width:\s*44px") && has(&controls, r"min-height:\s*44px"),
        "every toolbar button keeps a 44x44 target: {controls}"
    );

    // 3. One vertical scroll owner per phone height.
    let body_phone = cascade(&base_css, 390.0, 844.0, "#compose-modal .compose-body");
    assert!(has(&body_phone, r"overflow-y:\s*auto"), "normal phone: body owns scroll");
    let slot_phone = cascade(&base_css, 390.0, 844.0, "#compose-modal #mailTplSlot2");
    assert!(has(&slot_phone, r"min-height:\s*0"), "normal phone: slot can shrink");
    assert!(!has(&slot_phone, r"overflow-y:\s*auto"), "normal phone: slot is not second scroller");
    let slot_short = cascade(&base_css, 390.0, 500.0, "#compose-modal #mailTplSlot2");
    assert!(has(&slot_short, r"overflow-y:\s*auto"), "short window: slot owns scroll");
    let body_short = cascade(
        &base_css,
        390.0,
        500.0,
        "#compose-modal .compose-form > .compose-body",
    );
    assert!(has(&body_short, r"overflow-y:\s*visible"), "short window: body grows instead of scrolling");

    // 4. Dialog shown at real size and bounded by usable viewport.
    for width in [320.0, 390.0, 768.0] {
        let dialog = cascade(&base_css, width, 844.0, "#compose-modal[open]");
        assert!(has(&dialog, r"transform:\s*none"), "{width}px: no 0.95 scale");
        assert!(has(&dialog, r"overflow:\s*hidden"), "{width}px: dialog clips");
        assert!(
            has(&dialog, r"max-height:\s*calc\(100dvh - 16px\)"),
            "{width}px: dialog fits keyboard viewport"
        );
        assert!(
            has(&dialog, r"max-width:\s*calc\(100vw - 16px\)"),
            "{width}px: dialog fits phone width"
        );
    }

    // 5. Desktop widths keep base toolbar, not phone overrides.
    let base_toolbar = cascade(&base_css, 769.0, 1024.0, ".compose-toolbar");
    assert!(has(&base_toolbar, r"display:\s*flex"), "desktop keeps base flex toolbar");
    for width in [769.0, 820.0] {
        let toolbar = cascade(&base_css, width, 1024.0, "#compose-modal .compose-toolbar");
        assert!(!has(&toolbar, r"overflow-x:\s*auto"), "{width}px: phone scroller does not apply");
        let attach_rule = cascade(
            &base_css,
            width,
            1024.0,
            r#"#compose-modal .compose-toolbar [data-gb-command="mail.attach"]"#,
        );
        assert!(!has(&attach_rule, r"order:\s*-1"), "{width}px: phone Attach order does not apply");
    }

    // 6. Shipped composer markup carries Attach, B/I/U and Send.
    let templates = read("botui/ui/suite/mail/mail-templates.js");
    assert!(
        has(&templates, r#"var composeForm = \[[\s\S]*?\]\.join\("\\n"\);"#),
        "mail-templates.js still ships composer form array"
    );
    let compose = extract_compose_form(&templates);
    assert!(
        compose.contains(r#"<form id="compose-form""#),
        "composer is a form"
    );
    let toolbar = div_inner(&compose, r#"<div class="compose-toolbar">"#)
        .unwrap_or_else(|| { assert!(false, "composer ships .compose-toolbar"); unreachable!() });
    let attach_tag = button_tag_for(&toolbar, "mail.attach").unwrap_or_else(|| { assert!(false, "Attach is in toolbar markup"); unreachable!() });
    assert!(
        attach_tag.contains(r#"aria-label="Attach file""#),
        "Attach keeps its accessible name"
    );
    for command in ["mail.bold", "mail.italic", "mail.underline"] {
        assert!(
            toolbar.contains(&format!(r#"data-gb-command="{command}""#)),
            "{command} is in toolbar markup"
        );
    }
    let direct = direct_button_count(&toolbar);
    assert!(direct >= 6, "toolbar keeps its direct command buttons: {direct}");
    let form_end = compose.find("</form>").unwrap_or_else(|| { assert!(false, "closing form"); unreachable!() });
    let form_html = &compose[..form_end];
    assert!(
        form_html.contains(r#"<button type="submit""#),
        "Send stays in composer"
    );
    let body_start = compose.find(r#"<div id="compose-body""#).unwrap_or_else(|| { assert!(false, "body tag"); unreachable!() });
    let body_end = compose[body_start..].find('>').unwrap_or_else(|| { assert!(false, "body tag end"); unreachable!() }) + body_start;
    assert!(
        compose[body_start..=body_end].contains(r#"contenteditable="true""#),
        "message body is still editable"
    );
    // Live tap-target geometry at 320-820px is intentionally UAT-only (CDP).
}
