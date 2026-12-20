//! Port of `botui/ui/suite/tests/webtest-shell-overlays.js`.
//!
//! The JavaScript suite parses shipped CSS text and checks two source-order
//! invariants in `lock-screen.js` / `02_overlay.js`. The same parsing and
//! assertions are reproduced here with regex + string helpers.

use super::support::{find_index, forbid_text, regex, suite};

fn without_comments(css: &str) -> String {
    match regex(r"(?s)/\*.*?\*/", "css comment") {
        Some(rx) => rx.replace_all(css, "").to_string(),
        None => css.to_string(),
    }
}

fn declarations_for(css: &str, selector: &str) -> String {
    let text = without_comments(css);
    let rule = match regex(r"([^{}]+)\{([^{}]*)\}", "css rule") {
        Some(rx) => rx,
        None => return String::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for caps in rule.captures_iter(&text) {
        let selectors = match caps.get(1) {
            Some(m) => m.as_str(),
            None => continue,
        };
        let matched = selectors
            .split(',')
            .map(|value| value.trim())
            .any(|value| value == selector);
        if matched {
            if let Some(body) = caps.get(2) {
                out.push(body.as_str().to_string());
            }
        }
    }
    let joined = out.join(";");
    let whitespace = match regex(r"\s+", "css whitespace") {
        Some(rx) => rx.replace_all(&joined, " ").to_string(),
        None => joined,
    };
    whitespace.to_lowercase()
}

fn has_declaration(declarations: &str, property: &str, value: &str) -> bool {
    let pattern = format!(
        r"(?:^|;)\s*{}\s*:\s*{}\b",
        regex_escape(property),
        regex_escape(value)
    );
    match regex(&pattern, "css declaration") {
        Some(rx) => rx.is_match(declarations),
        None => false,
    }
}

fn regex_escape(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if "\\^$.|?*+()[]{}".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[test]
fn tour_layers_are_transparent_to_pointer_events() {
    let tour_css = suite("css/tour.css");
    for name in ["gb-tour-layer", "gb-tour-prompt-layer"] {
        let declarations = declarations_for(&tour_css, &format!(".{name}"));
        assert!(
            has_declaration(&declarations, "pointer-events", "none"),
            ".{name} keeps pointer-events: none"
        );
    }
    for selector in [".gb-tour-callout", ".gb-tour-prompt"] {
        let declarations = declarations_for(&tour_css, selector);
        assert!(
            has_declaration(&declarations, "pointer-events", "auto"),
            "{selector} is the only hit target (pointer-events: auto)"
        );
    }
}

#[test]
fn overlay_toggle_class_is_retired() {
    let overlay_js = suite("js/tour/02_overlay.js");
    forbid_text(
        &overlay_js,
        "gb-tour-active",
        "02_overlay.js no longer toggles the unconsumed gb-tour-active class",
    );
}

#[test]
fn hidden_lock_screen_guard_and_style_order() {
    let chrome_css = suite("js/chrome.css");
    let hidden_guard = declarations_for(&chrome_css, "#gb-lock-screen[hidden]");
    assert!(
        has_declaration(&hidden_guard, "display", "none"),
        "#gb-lock-screen[hidden] sets display: none"
    );
    assert!(
        has_declaration(&hidden_guard, "pointer-events", "none"),
        "#gb-lock-screen[hidden] sets pointer-events: none"
    );
    let lock_visible = declarations_for(&chrome_css, ".gb-lock-screen");
    assert!(
        has_declaration(&lock_visible, "display", "flex"),
        ".gb-lock-screen still lays out when locked"
    );
    assert!(
        !lock_visible.contains("transition"),
        ".gb-lock-screen has no transition (an invisible overlay is still a hit area)"
    );

    let lock_js = suite("js/lock-screen.js");
    let styles_index = find_index(&lock_js, "ensureStyles();", "ensureStyles call");
    let append_index = find_index(
        &lock_js,
        "document.body.appendChild(overlay)",
        "lock overlay append",
    );
    assert!(
        styles_index < append_index,
        "ensureStyles() runs before the lock node is appended (no first-paint race)"
    );
}
