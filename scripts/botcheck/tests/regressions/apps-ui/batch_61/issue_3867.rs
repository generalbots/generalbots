use super::docs_format_model::{deliver, first_edit, tag_count, Editor};
use super::support::{require_text, suite};

#[test]
fn mark_events_travel_instead_of_self_replacements() -> Result<(), String> {
    let mut author = Editor::new("<p>ABCD</p>", true)?;
    author.set_selection(2, 3);
    author.command("bold")?;
    assert_eq!(author.edits.len(), 1);
    let edit = first_edit(&author)?;
    assert_eq!(edit.format, "bold");
    assert!(edit.active);
    assert_eq!(edit.position, 2);
    assert_eq!(edit.length, 1);
    assert_eq!(edit.content, "");
    assert_eq!(edit.remove_length, 0);
    assert_eq!(author.html(), "<p>AB<strong>C</strong>D</p>");
    assert_eq!(author.text(), "ABCD");

    for (command, tag) in [("italic", "em"), ("underline", "u")] {
        let mut author = Editor::new("<p>ABCD</p>", true)?;
        let mut peer = Editor::new("<p>ABCD</p>", true)?;
        author.set_selection(2, 3);
        author.command(command)?;
        assert_eq!(first_edit(&author)?.format, command);
        deliver(&mut author, &mut peer, 1);
        assert_eq!(
            peer.html(),
            format!("<p>AB<{tag}>C</{tag}>D</p>"),
            "{command} reaches peer"
        );
        assert_eq!(peer.text(), "ABCD");
    }
    Ok(())
}

#[test]
fn peer_apply_is_idempotent_and_toggles_off() -> Result<(), String> {
    let mut author = Editor::new("<p>ABCD</p>", true)?;
    let mut peer = Editor::new("<p>ABCD</p>", true)?;
    author.set_selection(2, 3);
    author.command("bold")?;
    deliver(&mut author, &mut peer, 2);
    assert_eq!(peer.html(), "<p>AB<strong>C</strong>D</p>");
    assert_eq!(tag_count(&peer.html(), "strong")?, 1);
    assert_eq!(peer.text(), "ABCD");
    assert_eq!(author.html(), "<p>AB<strong>C</strong>D</p>");

    author.command("bold")?;
    assert_eq!(author.edits.len(), 1);
    assert!(!first_edit(&author)?.active);
    assert_eq!(author.html(), "<p>ABCD</p>");
    deliver(&mut author, &mut peer, 2);
    assert_eq!(peer.html(), "<p>ABCD</p>");
    assert_eq!(peer.text(), "ABCD");

    let html = "<p><strong>ABC</strong>D</p>";
    let mut author = Editor::new(html, true)?;
    let mut peer = Editor::new(html, true)?;
    author.set_selection(2, 3);
    author.beforeinput("formatBold");
    author.set_html("<p><strong>AB</strong>CD</p>")?;
    author.input();
    assert_eq!(author.edits.len(), 1);
    assert!(!first_edit(&author)?.active);
    deliver(&mut author, &mut peer, 1);
    assert_eq!(peer.html(), "<p><strong>AB</strong>CD</p>");
    assert_eq!(peer.text(), "ABCD");
    Ok(())
}

#[test]
fn native_format_commands_and_style_spans_map_to_marks() -> Result<(), String> {
    let mut author = Editor::new("<p>ABCD</p>", true)?;
    let mut peer = Editor::new("<p>ABCD</p>", true)?;
    author.set_selection(2, 3);
    author.beforeinput("formatItalic");
    author.apply_inline_mark(2, 1, "italic", true);
    author.input();
    assert_eq!(author.edits.len(), 1);
    let edit = first_edit(&author)?;
    assert_eq!(edit.format, "italic");
    assert_eq!(edit.content, "");
    deliver(&mut author, &mut peer, 1);
    assert_eq!(peer.html(), "<p>AB<em>C</em>D</p>");
    assert_eq!(peer.text(), "ABCD");

    let styled = "<p>AB<span style=\"font-weight: bold;\">C</span>D</p>";
    let mut author = Editor::new(styled, true)?;
    let mut peer = Editor::new("<p>ABCD</p>", true)?;
    author.set_selection(2, 3);
    author.beforeinput("formatBold");
    author.input();
    assert_eq!(author.edits.len(), 1);
    let edit = first_edit(&author)?;
    assert!(edit.active);
    assert_eq!(edit.format, "bold");
    deliver(&mut author, &mut peer, 1);
    assert_eq!(peer.html(), "<p>AB<strong>C</strong>D</p>");
    assert_eq!(peer.text(), "ABCD");
    Ok(())
}

#[test]
fn unmapped_formats_disconnected_and_typing_contract() -> Result<(), String> {
    let mut author = Editor::new("<p>ABCD</p>", true)?;
    author.set_selection(2, 3);
    author.beforeinput("formatStrikeThrough");
    author.input();
    assert_eq!(author.edits.len(), 0);
    assert_eq!(author.text(), "ABCD");

    let mut disconnected = Editor::new("<p>ABCD</p>", false)?;
    disconnected.set_selection(2, 3);
    disconnected.command("bold")?;
    assert_eq!(disconnected.edits.len(), 0);
    assert_eq!(disconnected.text(), "ABCD");

    let mut author = Editor::new("<p>ABCD</p>", true)?;
    author.set_selection(2, 3);
    author.command("bold")?;
    author.edits.clear();
    author.set_selection(3, 3);
    author.beforeinput("insertText");
    author.set_html("<p>AB<strong>CX</strong>D</p>")?;
    author.input();
    assert_eq!(author.edits.len(), 1);
    let edit = first_edit(&author)?;
    assert_eq!(edit.content, "X");
    assert_eq!(edit.remove_length, 0);
    assert!(edit.format.is_empty());
    Ok(())
}

#[test]
fn docs_format_collab_source_contracts() -> Result<(), String> {
    let format = suite("docs/modules/04_ui_b_format.js")?;
    for needle in [
        "function docsInlineMarkCommand(command)",
        "command === \"bold\" || command === \"italic\" || command === \"underline\"",
        "function docsFormat(command, value)",
        "article.__docsPendingFormat = range && range.end > range.start",
        "gbFormat(\"styleWithCSS\", true);",
        "article.dispatchEvent(new Event(\"input\", { bubbles: true }));",
    ] {
        require_text(&format, needle, "docs format ui")?;
    }
    let editor = suite("docs/modules/03_editor.js")?;
    for needle in [
        "function docsCollabFormatMark(inputType)",
        "if (inputType === \"formatBold\") return \"bold\";",
        "if (inputType === \"formatItalic\") return \"italic\";",
        "if (inputType === \"formatUnderline\") return \"underline\";",
        "function docsCollabEditPayload(article, pendingEdit, lastTextLength)",
        "if (inputType.indexOf(\"format\") === 0 && newLength === oldLength) return null;",
        "var format = article.__docsPendingFormat || null;",
        "var formatMark = format && format.mark ? format.mark : docsCollabFormatMark(pendingEdit && pendingEdit.inputType);",
        "window.GBCollab.sendEdit({ position: formatRange.position, content: \"\", length: formatRange.length, removeLength: 0, format: formatMark, active: active });",
        "var active = true;",
    ] {
        require_text(&editor, needle, "docs editor collab")?;
    }
    let collab = suite("docs/modules/05_collab.js")?;
    for needle in [
        "var DOCS_INLINE_MARK_TAGS = { bold: \"strong\", italic: \"em\", underline: \"u\" };",
        "function docsInlineMarkState(root, start, end, mark)",
        "function docsApplyInlineMark(root, position, length, mark, active)",
        "if (docsInlineElementCovered(ancestor, nodes)) docsInlineUnwrap(ancestor);",
        "docsInlineUnwrapPartial(root, ancestor, nodes, mark, tag);",
        "if (msg.format && typeof msg.format === \"string\" && typeof docsApplyInlineMark === \"function\")",
        "docsApplyInlineMark(article, msg.position, msg.length, msg.format, msg.active !== false);",
        "window.docsApplyInlineMark = docsApplyInlineMark;",
        "window.docsInlineMarkState = docsInlineMarkState;",
    ] {
        require_text(&collab, needle, "docs collab receive")?;
    }
    Ok(())
}
