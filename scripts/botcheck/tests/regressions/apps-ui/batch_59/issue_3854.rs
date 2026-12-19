use crate::apps_ui::batch_59::folder_root::chat_model::{
    assert_line_break_between, line_break_between, render_chat_html, split_blocks, StreamView,
};
use crate::apps_ui::batch_59::folder_root::support::{plain_text, regex, require_match, require_text, suite};

struct CompletedView {
    original_content: String,
    content: String,
}

impl CompletedView {
    fn new(source: &str) -> Self {
        Self {
            original_content: source.to_string(),
            content: render_chat_html(source),
        }
    }

    fn paragraphs(&self) -> Vec<String> {
        split_blocks(&self.content)
            .into_iter()
            .filter(|block| block.starts_with("<p"))
            .collect()
    }

    fn last_paragraph(&self) -> Option<String> {
        self.paragraphs().last().cloned()
    }
}

fn last_stream_paragraph(view: &StreamView) -> Option<String> {
    view.paragraphs().last().map(|node| node.html.clone())
}

fn list_items(html: &str) -> Vec<String> {
    regex(r"(?is)<li\b[^>]*>([\s\S]*?)</li>")
        .captures_iter(html)
        .filter_map(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        .collect()
}

#[test]
fn source_preserves_inline_hard_breaks_and_drops_block_boundary_breaks() {
    let render = suite("chat/chat-render.js");
    require_text(&render, "function transformOutsideCode(html, transform)", "code subtree parking");
    require_match(
        &render,
        r"function normalizeHardBreaks\(html\) \{[\s\S]*?return transformOutsideCode\(html, function \(prose\) \{",
        "hard-break normalization runs outside code",
    );
    require_text(
        &render,
        r#"var blocks = "p|h[1-6]|li|ul|ol|blockquote|table|thead|tbody|tfoot|tr|td|th|div|pre|hr|section|details|summary|figure|figcaption|dl|dt|dd";"#,
        "block boundary list",
    );
    let normalize = crate::apps_ui::batch_59::folder_root::support::between(
        &render,
        "function normalizeHardBreaks(html) {",
        "function renderInlineMarkdown",
    );
    require_text(
        &normalize,
        r#".replace(new RegExp("(<\\/(?:" + blocks + ")>)\\s*<br\\s*\\/?>", "gi"), "$1")"#,
        "break after a block close removed",
    );
    require_text(
        &normalize,
        r#".replace(new RegExp("<br\\s*\\/?>\\s*(?=<\\/?(?:" + blocks + ")\\b)", "gi"), "")"#,
        "break before a block removed",
    );
    require_text(
        &normalize,
        r#".replace(new RegExp("(<(?:p|h[1-6]|li|ul|ol|blockquote|"#,
        "break after a block open removed",
    );
    require_match(&normalize, r"transformOutsideCode|String\(prose", "prose transform");

    let stream = suite("chat/messages/70_stream.js");
    require_text(
        &stream,
        r#"parsed = typeof normalizeHardBreaks === "function" ? normalizeHardBreaks(parsed) : parsed;"#,
        "streaming path normalizes hard breaks",
    );
    require_text(&stream, "if (el.dataset) el.dataset.originalContent = content;", "stream keeps original source");
    let message = suite("chat/messages/50_message_b.js");
    require_text(
        &message,
        r#"parsed = typeof normalizeHardBreaks === "function" ? normalizeHardBreaks(parsed) : parsed;"#,
        "completed path normalizes hard breaks",
    );
    require_text(
        &message,
        "if (typeof content === \"string\") div.dataset.originalContent = content;",
        "completed message keeps original source",
    );
}

#[test]
fn completed_and_streaming_paths_keep_all_three_hard_break_forms() {
    let fixtures = [
        ("two trailing spaces", "Ana  \nBruno"),
        ("trailing backslash", "Ana\\\nBruno"),
        ("CRLF trailing spaces", "Ana  \r\nBruno"),
    ];
    for (name, source) in fixtures {
        let completed = CompletedView::new(source);
        let paragraph = completed
            .last_paragraph()
            .unwrap_or_else(|| { assert!(false, "{name}: paragraph missing"); unreachable!() });
        assert_line_break_between(&paragraph, "Ana", "Bruno", name);
        assert_eq!(completed.original_content, source, "{name}: completed copied source");

        let mut streaming = StreamView::new();
        streaming.update(source);
        let stream_paragraph = last_stream_paragraph(&streaming)
            .unwrap_or_else(|| { assert!(false, "{name}: streamed paragraph missing"); unreachable!() });
        assert_line_break_between(&stream_paragraph, "Ana", "Bruno", name);
        assert_eq!(streaming.original_content, source, "{name}: streamed source");
    }
}

#[test]
fn issue_fixture_keeps_both_names_across_split_frames() {
    let source = "Prazos:\n\nAna  \nBruno";
    let mut control = StreamView::new();
    control.update(source);

    let mut view = StreamView::new();
    view.update("Prazos:\n\n");
    view.update("Prazos:\n\nAna  ");
    view.update(source);

    let paragraph = last_stream_paragraph(&view).unwrap_or_else(|| { assert!(false, "paragraph rendered"); unreachable!() });
    assert_line_break_between(&paragraph, "Ana", "Bruno", "split frames");
    let paragraphs = view.paragraphs();
    assert_eq!(paragraphs.len(), 2, "paragraph before answer survives");
    assert_eq!(plain_text(&paragraphs[0].html), "Prazos:", "first paragraph intact");
    assert_eq!(view.html(), control.html(), "chunked render matches one-chunk control");
}

#[test]
fn adjacent_soft_lines_stay_separate_instead_of_merging() {
    let completed = CompletedView::new("Ana\nBruno");
    let paragraph = completed.last_paragraph().unwrap_or_else(|| { assert!(false, "paragraph rendered"); unreachable!() });
    assert!(!paragraph.contains("<br"), "soft line break not turned into hard break");
    assert_eq!(plain_text(&paragraph), "Ana\nBruno", "newline survives for pre-wrap layout");
}

#[test]
fn paragraphs_around_hard_break_stay_separate() {
    let completed = CompletedView::new("Prazos:\n\nAna  \nBruno");
    let paragraphs = completed.paragraphs();
    assert_eq!(paragraphs.len(), 2, "two paragraphs");
    assert_eq!(plain_text(&paragraphs[0]), "Prazos:", "first paragraph exact");
    assert_line_break_between(&paragraphs[1], "Ana", "Bruno", "second paragraph");
}

#[test]
fn hard_break_inside_list_item_keeps_list_structure() {
    let completed = CompletedView::new("- Ana  \n  Bruno\n- Carol");
    let lists = regex(r"(?is)<ul\b[^>]*>[\s\S]*?</ul>")
        .find_iter(&completed.content)
        .count();
    assert_eq!(lists, 1, "one list");
    let items = list_items(&completed.content);
    assert_eq!(items.len(), 2, "two list items");
    assert_line_break_between(&items[0], "Ana", "Bruno", "first list item");
    assert_eq!(plain_text(&items[1]), "Carol", "second list item unchanged");
}

#[test]
fn hard_break_inside_fenced_code_stays_source_text() {
    let completed = CompletedView::new("```js\nAna  \nBruno\n```");
    let pre = regex(r"(?is)<pre\b[^>]*>[\s\S]*?</pre>")
        .find(&completed.content)
        .map(|found| found.as_str().to_string())
        .unwrap_or_else(|| { assert!(false, "code block rendered"); unreachable!() });
    assert!(!pre.to_lowercase().contains("<br"), "code gained an HTML line break");
    assert_eq!(plain_text(&pre), "Ana  \nBruno\n", "fenced source byte-for-byte intact");
}

#[test]
fn redundant_breaks_between_blocks_are_dropped() {
    let completed = CompletedView::new("<p>Ana</p>\n<br>\n<p>Bruno</p>");
    let paragraphs = completed.paragraphs();
    assert_eq!(paragraphs.len(), 2, "two paragraphs");
    assert_eq!(plain_text(&paragraphs[0]), "Ana", "first paragraph exact");
    assert_eq!(plain_text(&paragraphs[1]), "Bruno", "second paragraph exact");
    assert!(!completed.content.to_lowercase().contains("<br"), "no breaks between blocks");
}

#[test]
fn redundant_breaks_around_list_items_are_dropped() {
    let completed =
        CompletedView::new("<ul>\n<br>\n<li>Ana</li>\n<br>\n<li>Bruno</li>\n<br>\n</ul>");
    let items = list_items(&completed.content);
    assert_eq!(items.len(), 2, "two list items");
    assert_eq!(plain_text(&items[0]), "Ana", "first item exact");
    assert_eq!(plain_text(&items[1]), "Bruno", "second item exact");
    assert!(!completed.content.to_lowercase().contains("<br"), "no breaks around list items");
    assert!(line_break_between("<p>Ana<br>Bruno</p>", "Ana", "Bruno"));
}
