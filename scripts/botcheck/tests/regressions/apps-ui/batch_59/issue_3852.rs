use crate::apps_ui::batch_59::folder_root::chat_model::{
    has_strong, render_chat_html, split_blocks, strip_markdown_blocks, strip_think_tags, StreamView,
};
use crate::apps_ui::batch_59::folder_root::support::{between, plain_text, require_absent, require_match, require_text, suite};

const WARNING: &str = "Não aprove o pagamento.";
const FULL_HTML: &str = "Não aprove o pagamento.\n\nMotivo: <strong>falta o recibo</strong>.";
const FULL_MD: &str = "Não aprove o pagamento.\n\nMotivo: **falta o recibo**.";

#[test]
fn source_removes_only_explicit_reasoning_before_inline_emphasis() {
    let render = suite("chat/chat-render.js");
    require_text(&render, "function stripThinkTags(content)", "explicit think removal");
    require_match(
        &render,
        r"function stripMarkdownBlocks\(content\) \{[\s\S]*?var cleanContent = stripThinkTags\(content\);",
        "stripMarkdownBlocks starts with think tags only",
    );
    require_match(
        &render,
        r"var hasHtmlTags = /<\\/\?\[a-zA-Z\]\[\^>\]\*>\|<!--\|-->/i\.test\(cleanContent\);\s*if \(hasHtmlTags\) \{\s*return cleanContent;\s*\}",
        "HTML answers return intact",
    );
    let body = between(
        &render,
        "function stripMarkdownBlocks(content) {",
        "function stripLiveArtifactBlock",
    );
    require_absent(&body, r#"indexOf\(\s*['"]<"#, "no first-tag truncation");
    require_absent(&body, r"slice\(\s*0,\s*", "no prose prefix slice");
    require_absent(&body, r#"replace\([^)]*<[^)]*,\s*['"]{2}\s*\)"#, "no tag stripping pass");

    let stream = suite("chat/messages/70_stream.js");
    require_text(
        &stream,
        "var cleanContent = stripMarkdownBlocks(previewContent);",
        "streaming path uses pre-filter",
    );
    require_text(
        &stream,
        "reconcileStreamingContent(msgContent, thinkingHtml + toolExecHeader, parsed);",
        "streaming path reconciles blocks",
    );
    let message = suite("chat/messages/50_message_b.js");
    require_text(
        &message,
        "var cleanContent = stripMarkdownBlocks(",
        "completed path uses pre-filter",
    );
    require_text(&message, "renderInlineMarkdown(parsed)", "completed path renders inline marks");
}

#[test]
fn strip_markdown_blocks_keeps_prose_before_inline_html_emphasis() {
    assert_eq!(strip_markdown_blocks(FULL_HTML), FULL_HTML);
    assert_eq!(strip_markdown_blocks(FULL_MD), FULL_MD);
}

#[test]
fn strip_markdown_blocks_still_removes_explicit_think_reasoning() {
    let explicit = format!(
        "{}private chain of thought{}{}",
        "\x3cthink\x3e", "\x3c/think\x3e", FULL_HTML
    );
    let cleaned = strip_markdown_blocks(&explicit);
    assert_eq!(cleaned, FULL_HTML, "only explicit reasoning boundary removed");
    assert!(!cleaned.contains("private chain of thought"), "reasoning not rendered");
    assert_eq!(strip_think_tags("a-b"), "a-b");
}

#[test]
fn streaming_emphasis_keeps_preceding_warning_paragraph_mounted() {
    let mut view = StreamView::new();
    view.update(&format!("{WARNING}\n\n"));
    let first = view
        .paragraphs()
        .first()
        .map(|node| node.id)
        .unwrap_or_else(|| { assert!(false, "warning paragraph rendered initially"); unreachable!() });

    view.update(FULL_HTML);
    let paragraphs = view.paragraphs();
    assert_eq!(paragraphs.len(), 2, "both paragraphs present");
    assert_eq!(paragraphs[0].id, first, "warning paragraph keeps DOM node");
    assert_eq!(plain_text(&paragraphs[0].html), WARNING, "warning text survives");
    assert_eq!(
        plain_text(&paragraphs[1].html),
        "Motivo: falta o recibo.",
        "second paragraph complete"
    );
    assert!(has_strong(&paragraphs[1].html), "emphasis rendered");
    assert!(paragraphs[1].html.contains("Motivo: "), "prose before tag kept");
}

#[test]
fn adding_markdown_emphasis_to_unfinished_tail_keeps_warning() {
    let mut view = StreamView::new();
    let initial = format!("{WARNING}\n\nMotivo: falta o recibo.");
    view.update(&initial);
    let first = view
        .paragraphs()
        .first()
        .map(|node| node.id)
        .unwrap_or_else(|| { assert!(false, "warning paragraph rendered before emphasis"); unreachable!() });

    view.update(FULL_MD);
    let paragraphs = view.paragraphs();
    assert_eq!(paragraphs.len(), 2, "no block duplicated or dropped");
    assert_eq!(paragraphs[0].id, first, "completed warning block not re-rendered");
    assert_eq!(plain_text(&paragraphs[0].html), WARNING, "warning remains readable");
    assert_eq!(
        plain_text(&paragraphs[1].html),
        "Motivo: falta o recibo.",
        "emphasis tail complete"
    );
    assert!(has_strong(&paragraphs[1].html), "Markdown emphasis became strong text");
}

#[test]
fn completed_renderer_keeps_warning_and_emphasis_in_one_answer() {
    let content = render_chat_html(FULL_HTML);
    assert_eq!(
        plain_text(&content),
        "Não aprove o pagamento.Motivo: falta o recibo.",
        "both paragraphs visible"
    );
    let paragraphs = split_blocks(&content);
    assert_eq!(paragraphs.len(), 2, "two paragraphs");
    assert_eq!(plain_text(&paragraphs[0]), WARNING, "warning text");
    assert!(has_strong(&paragraphs[1]), "emphasis markup");
    assert!(
        paragraphs[1].contains("<strong>falta o recibo</strong>"),
        "emphasis text"
    );
}

#[test]
fn completed_renderer_keeps_same_answer_with_markdown_emphasis() {
    let content = render_chat_html(FULL_MD);
    let paragraphs = split_blocks(&content);
    assert_eq!(paragraphs.len(), 2, "two paragraphs");
    assert_eq!(plain_text(&paragraphs[0]), WARNING, "warning text");
    assert_eq!(plain_text(&paragraphs[1]), "Motivo: falta o recibo.", "motive text");
    assert!(has_strong(&paragraphs[1]), "markdown emphasis rendered");
}
