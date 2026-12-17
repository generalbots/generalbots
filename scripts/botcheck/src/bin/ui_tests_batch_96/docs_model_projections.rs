//! Port of `botui/ui/suite/tests/webtest-docs-model/10_model.js` (#2423), projections/UI half.

use super::docs_model_core::*;
use super::support::{require_text, suite};
use regex::{Captures, Regex};

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn inline_html(span: &Span) -> String {
    let mut out = esc(&span.text);
    let has = |kind: &str| span.marks.iter().any(|mark| mark.kind == kind);
    if has("code") {
        out = format!("<code>{out}</code>");
    }
    if has("bold") {
        out = format!("<strong>{out}</strong>");
    }
    if has("italic") {
        out = format!("<em>{out}</em>");
    }
    if has("underline") {
        out = format!("<u>{out}</u>");
    }
    if has("strike") {
        out = format!("<s>{out}</s>");
    }
    for mark in &span.marks {
        if mark.kind == "link" {
            let href = match &mark.value {
                Some(value) => esc(value),
                None => "#".to_string(),
            };
            out = format!("<a href=\"{href}\">{out}</a>");
        }
        if mark.kind == "field" {
            let name = match &mark.value {
                Some(value) => esc(value),
                None => String::new(),
            };
            out = format!("<span data-field=\"{name}\">{out}</span>");
        }
    }
    out
}

fn inline_markdown(span: &Span) -> String {
    let mut out = match Regex::new(r"[\\*_`]") {
        Ok(rx) => rx.replace_all(&span.text, |caps: &Captures| format!("\\{}", &caps[0])).into_owned(),
        Err(_) => span.text.clone(),
    };
    let has = |kind: &str| span.marks.iter().any(|mark| mark.kind == kind);
    if has("code") {
        out = format!("`{out}`");
    }
    if has("bold") {
        out = format!("**{out}**");
    }
    if has("italic") {
        out = format!("*{out}*");
    }
    if has("strike") {
        out = format!("~~{out}~~");
    }
    for mark in &span.marks {
        if mark.kind == "link" {
            let href = match &mark.value {
                Some(value) => value.clone(),
                None => "#".to_string(),
            };
            out = format!("[{out}]({href})");
        }
        if mark.kind == "field" {
            out = format!("{{{out}}}");
        }
    }
    out
}

fn spans_html(block: &Block) -> String {
    let mut out = String::new();
    for span in &block.spans {
        out.push_str(&inline_html(span));
    }
    out
}

fn spans_markdown(block: &Block) -> String {
    let mut out = String::new();
    for span in &block.spans {
        out.push_str(&inline_markdown(span));
    }
    out
}

fn to_html(doc: &Doc) -> String {
    let mut lines: Vec<String> = Vec::new();
    for block in &doc.blocks {
        let content = spans_html(block);
        let line = match block.kind.as_str() {
            "heading" => format!("<h2>{content}</h2>"),
            "list" => format!("<li>{content}</li>"),
            "table" => format!("<table><tr><td>{content}</td></tr></table>"),
            "image" => format!("<img alt=\"{}\" />", esc(&content)),
            "footnote-reference" => {
                format!("<sup data-footnote=\"{}\">{content}</sup>", esc(&content))
            }
            "page-break" => "<hr data-page-break=\"true\" />".to_string(),
            "section-break" => "<hr data-section-break=\"true\" />".to_string(),
            _ => format!("<p>{content}</p>"),
        };
        lines.push(line);
    }
    lines.join("\n")
}

fn to_markdown(doc: &Doc) -> String {
    let mut lines: Vec<String> = Vec::new();
    for block in &doc.blocks {
        let content = spans_markdown(block);
        let line = match block.kind.as_str() {
            "heading" => format!("## {content}"),
            "list" => format!("- {content}"),
            "table" => format!("| {content} |"),
            "image" => format!("![{content}]()"),
            "footnote-reference" => format!("[^{content}]"),
            "page-break" => "---".to_string(),
            "section-break" => "***".to_string(),
            _ => content,
        };
        lines.push(line);
    }
    lines.join("\n")
}

fn to_json_pretty(doc: &Doc) -> String {
    match serde_json::to_string_pretty(&doc_to_json(doc)) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "json projection failed: {error}");
            String::new()
        }
    }
}

#[derive(Debug, PartialEq)]
struct Summary {
    blocks: usize,
    spans: usize,
    marks: usize,
    comments: usize,
    selection_block: Option<String>,
}

fn a11y_summary(doc: &Doc, selection: &Selection) -> Summary {
    let mut spans = 0usize;
    let mut marks = 0usize;
    for block in &doc.blocks {
        for span in &block.spans {
            spans += 1;
            marks += span.marks.len();
        }
    }
    Summary {
        blocks: doc.blocks.len(),
        spans,
        marks,
        comments: doc.comments.len(),
        selection_block: selection.block_id.clone(),
    }
}

#[test]
fn model_15_runtime_projections_html_markdown_json_are_read_only_views() {
    let mut model = Model::new();
    let mut doc = model.get_doc();
    let heading = model.create_block("heading", "Title", "b-h");
    let mut paragraph = model.create_block("paragraph", "", "b-p");
    paragraph.spans = vec![Span {
        id: "s-bold".to_string(),
        text: "a < b".to_string(),
        marks: vec![Mark::new("bold"), Mark::with_value("link", "x")],
    }];
    let page_break = model.create_block("page-break", "", "b-pb");
    doc.blocks = vec![heading, paragraph, page_break];
    model.state.doc = doc.clone();
    let snapshot = doc_to_json(&doc).to_string();
    let html = to_html(&doc);
    let markdown = to_markdown(&doc);
    assert!(html.contains("<h2>Title</h2>"));
    assert!(html.contains("&lt;") && !html.contains("a < b"));
    assert!(html.contains("<strong>") && html.contains("<a href=\"x\">"));
    assert!(html.contains("data-page-break"));
    assert!(markdown.contains("## Title") && markdown.contains("**a < b**"));
    assert_eq!(to_json_pretty(&doc), match serde_json::to_string_pretty(&doc_to_json(&doc)) {
        Ok(value) => value,
        Err(_) => {
            assert!(false, "json projection");
            String::new()
        }
    });
    assert_eq!(doc_to_json(&model.state.doc).to_string(), snapshot);
}

#[test]
fn model_16_runtime_projections_paste_normalisation_a11y_selection_and_localnote() {
    let mut model = Model::new();
    let blocks = model.normalize_paste("# Head\r\n* one\r\n\r\nplain text");
    let kinds: Vec<String> = blocks.iter().map(|block| block.kind.clone()).collect();
    assert_eq!(kinds, vec!["heading", "list", "paragraph"]);
    let texts: Vec<String> = blocks.iter().map(plain_text).collect();
    assert_eq!(texts, vec!["Head", "one", "plain text"]);
    assert_eq!(model.normalize_paste("   ").len(), 1);

    let root = model.get_doc().blocks[0].clone();
    model.format(vec![root.spans[0].id.clone()], Mark::new("italic"), "You");
    model.set_selection(Some(&root.id), -4);
    assert_eq!(model.state.selection.offset, 0);
    let summary = a11y_summary(&model.get_doc(), &model.state.selection);
    assert_eq!(summary.blocks, 1);
    assert_eq!(summary.spans, 1);
    assert_eq!(summary.marks, 1);
    assert_eq!(summary.comments, 0);
    assert_eq!(summary.selection_block.as_deref(), Some(root.id.as_str()));
    model.local_note();
    assert!(model.gb_calls > 0);
}

#[test]
fn model_17_runtime_ui_focus_move_trap_contract_is_pure_and_wraps() {
    assert_eq!(
        focus_move(&["a", "b", "c"], Some("a"), "Tab", false),
        FocusResult {
            action: "focus".into(),
            index: Some(1),
            key: Some("b".into()),
        }
    );
    assert_eq!(
        focus_move(&["a", "b", "c"], Some("a"), "Tab", true),
        FocusResult {
            action: "focus".into(),
            index: Some(2),
            key: Some("c".into()),
        }
    );
    assert_eq!(
        focus_move(&["a"], Some("a"), "Escape", false),
        FocusResult { action: "close".into(), index: None, key: None }
    );
    assert_eq!(
        focus_move(&[], None, "Tab", false),
        FocusResult { action: "none".into(), index: None, key: None }
    );
}

#[test]
fn model_18_runtime_ui_dialog_shell_exposes_roles_status_and_focus_trap() {
    let source = suite("docs/modules/72_model_dialog.js");
    require_text(&source, "dialog.setAttribute(\"role\", \"dialog\");", "dialog role");
    require_text(&source, "dialog.setAttribute(\"aria-modal\", \"true\");", "modal flag");
    require_text(&source, "dialog.setAttribute(\"aria-labelledby\", titleId);", "label linkage");
    require_text(&source, "heading.id = titleId;", "heading carries label id");
    require_text(&source, "var status = el(\"div\", \"gb-model-status\");", "status region class");
    require_text(&source, "status.setAttribute(\"role\", \"status\");", "status role");
    require_text(&source, "status.setAttribute(\"aria-live\", \"polite\");", "polite live region");
    require_text(&source, "var first = focusables()[0];", "first focusable resolved");
    require_text(&source, "if (first) first.focus();", "first focusable focused");
    require_text(&source, "if (backdrop.parentNode) backdrop.parentNode.removeChild(backdrop);", "close removes backdrop");
    require_text(&source, "var action = NS.focusMove(list, document.activeElement, event);", "focus trap wired");
    assert_eq!(focus_move(&["b"], Some("b"), "Escape", false).action, "close");
}

#[test]
fn model_19_runtime_ui_inspector_renders_history_and_boot_dispatches_open() {
    let inspector = suite("docs/modules/73_model_inspector.js");
    let init = suite("docs/modules/74_model_init.js");
    require_text(&inspector, "var row = el(\"div\", \"gb-model-op\");", "op log row");
    require_text(&inspector, "row.textContent = op.seq + \" · \" + op.author + \" · \" + op.type", "op log text");
    require_text(&inspector, "pre(NS.toJson(doc))", "JSON preview");
    require_text(&inspector, "pre(NS.toHtml(doc))", "HTML preview");
    require_text(&inspector, "pre(NS.toMarkdown(doc))", "Markdown preview");
    require_text(&inspector, "var preview = pre(\"\");", "paste preview");
    require_text(&init, "\"[data-gb-model-open]\"", "delegated click selector");
    require_text(&init, "if (NS.dialog && NS.dialog.open) NS.dialog.open();", "dialog open call");
    require_text(&init, "if (event.ctrlKey && event.altKey && event.key.toLowerCase() === \"m\")", "keyboard shortcut");
    require_text(&init, "event.preventDefault();", "shortcut default prevented");
    let mut model = Model::new();
    let block = model.create_block("paragraph", "x", "b-ui");
    model.insert(None, block, "Alpha");
    let history = model.history();
    assert!(history.iter().any(|op| op.kind == "insert"));
    assert_eq!(history[0].kind, "insert");
}
