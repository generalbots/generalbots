use super::support::{require_match, require_text, suite};

#[test]
fn edge_3867_docs_inline_format_collab_is_idempotent() {
    let state = suite("docs/modules/01_state.js");
    let editor = suite("docs/modules/03_editor.js");
    let format = suite("docs/modules/04_ui_b_format.js");
    let collab = suite("docs/modules/05_collab.js");

    require_text(&state, "function applyDeltaEdit(article, position, content, removeLength)", "text delta still uses plain replacement");
    require_text(&editor, "function docsCollabFormatMark(inputType)", "mark maps native inputType");
    require_text(&editor, "if (inputType === \"formatBold\") return \"bold\";", "formatBold maps to bold");
    require_text(&editor, "if (inputType === \"formatItalic\") return \"italic\";", "formatItalic maps to italic");
    require_text(&editor, "if (inputType === \"formatUnderline\") return \"underline\";", "formatUnderline maps to underline");
    require_text(&editor, "if (inputType.indexOf(\"format\") === 0 && newLength === oldLength) return null;", "unmapped format is never replayed as text");
    require_text(&editor, "var format = article.__docsPendingFormat || null;", "input listener consumes pending mark");
    require_text(&editor, "var formatMark = format && format.mark ? format.mark : docsCollabFormatMark(pendingEdit && pendingEdit.inputType);", "toolbar and native marks merge");
    require_text(&editor, "if (formatMark && formatRange && formatRange.length > 0) {", "mark requires a non-empty range");
    require_text(&editor, "active = docsInlineMarkState(article, formatRange.position, formatRange.position + formatRange.length, formatMark);", "receiver active state comes from resulting markup");
    require_text(&editor, "window.GBCollab.sendEdit({ position: formatRange.position, content: \"\", length: formatRange.length, removeLength: 0, format: formatMark, active: active });", "mark event carries no text replacement");
    require_text(&editor, "if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected())", "collab connection guard");
    require_text(&editor, "docsCollabEditPayload(article, pendingEdit, preEditLength)", "ordinary typing still uses delta payload");
    assert!(!editor.contains("{ position:2, content:\"C\""), "old self-replacement removed");

    require_text(&format, "function docsInlineMarkCommand(command)", "only inline commands are marks");
    require_text(&format, "return command === \"bold\" || command === \"italic\" || command === \"underline\" ? command : \"\";", "bold/italic/underline command whitelist");
    require_text(&format, "article.__docsPendingFormat = range && range.end > range.start", "pending mark records selected range");
    require_text(&format, "{ mark: mark, position: range.start, length: range.end - range.start }", "pending mark position and length");
    require_text(&format, "gbFormat(\"styleWithCSS\", true);", "styleWithCSS requested");
    require_text(&format, "article.dispatchEvent(new Event(\"input\", { bubbles: true }));", "toolbar command reaches input listener");
    require_text(&format, "if (applied === false) article.__docsPendingFormat = null;", "failed command clears pending mark");

    require_text(&collab, "var DOCS_INLINE_MARK_TAGS = { bold: \"strong\", italic: \"em\", underline: \"u\" };", "semantic inline tags");
    require_text(&collab, "if (tag === \"B\" || tag === \"STRONG\") return true;", "native bold tags recognized");
    require_text(&collab, "return weight === \"bold\" || parseInt(weight, 10) >= 600;", "style bold recognized");
    require_text(&collab, "return tag === \"I\" || tag === \"EM\" || String(style.fontStyle || \"\") === \"italic\";", "italic tags and style recognized");
    require_text(&collab, "return tag === \"U\" || decoration.indexOf(\"underline\") >= 0;", "underline tags and decoration recognized");
    require_text(&collab, "if (ancestor) continue;", "already-wrapped range is left alone");
    require_text(&collab, "docsInlineSplitAt(root, start);", "range start text split");
    require_text(&collab, "docsInlineSplitAt(root, end);", "range end text split");
    require_text(&collab, "docsInlineUnwrapPartial(root, ancestor, nodes, mark, tag);", "partial unbold preserves neighbours");
    require_text(&collab, "if (msg.format && typeof msg.format === \"string\" && typeof docsApplyInlineMark === \"function\") {", "receiver routes format events to mark path");
    require_text(&collab, "docsApplyInlineMark(article, msg.position, msg.length, msg.format, msg.active !== false);", "receiver applies mark before delta branch");
    require_match(&collab, r#"if \(hasDelta\) \{"#, "plain text delta path remains after format branch");

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Mark {
        Bold,
        Italic,
        Underline,
    }
    impl Mark {
        fn tag(self) -> &'static str {
            match self {
                Mark::Bold => "strong",
                Mark::Italic => "em",
                Mark::Underline => "u",
            }
        }
        fn input_type(self) -> &'static str {
            match self {
                Mark::Bold => "formatBold",
                Mark::Italic => "formatItalic",
                Mark::Underline => "formatUnderline",
            }
        }
    }
    fn mark_from_input_type(input_type: &str) -> Option<Mark> {
        match input_type {
            "formatBold" => Some(Mark::Bold),
            "formatItalic" => Some(Mark::Italic),
            "formatUnderline" => Some(Mark::Underline),
            _ => None,
        }
    }
    fn mark_from_command(command: &str) -> Option<Mark> {
        match command {
            "bold" => Some(Mark::Bold),
            "italic" => Some(Mark::Italic),
            "underline" => Some(Mark::Underline),
            _ => None,
        }
    }
    fn mark_matches(tag: &str, style: &str, mark: Mark) -> bool {
        let tag = tag.to_ascii_uppercase();
        match mark {
            Mark::Bold => {
                tag == "B"
                    || tag == "STRONG"
                    || style == "font-weight: bold"
                    || style == "font-weight: 700"
                    || style == "font-weight: 600"
            }
            Mark::Italic => tag == "I" || tag == "EM" || style == "font-style: italic",
            Mark::Underline => tag == "U" || style.contains("text-decoration: underline"),
        }
    }
    assert_eq!(mark_from_input_type("formatBold"), Some(Mark::Bold));
    assert_eq!(mark_from_input_type("formatItalic"), Some(Mark::Italic));
    assert_eq!(mark_from_input_type("formatUnderline"), Some(Mark::Underline));
    assert_eq!(mark_from_input_type("formatStrikeThrough"), None);
    assert_eq!(mark_from_command("bold"), Some(Mark::Bold));
    assert_eq!(mark_from_command("formatBlock"), None);
    assert!(mark_matches("strong", "", Mark::Bold));
    assert!(mark_matches("span", "font-weight: bold", Mark::Bold));
    assert!(mark_matches("span", "font-weight: 600", Mark::Bold));
    assert!(!mark_matches("span", "font-weight: 400", Mark::Bold));
    assert!(mark_matches("em", "", Mark::Italic));
    assert!(mark_matches("span", "font-style: italic", Mark::Italic));
    assert!(mark_matches("u", "", Mark::Underline));
    assert!(mark_matches("span", "text-decoration: underline", Mark::Underline));

    #[derive(Clone, Debug, PartialEq)]
    struct Piece {
        text: String,
        marked: bool,
    }
    #[derive(Clone, Debug)]
    struct Doc {
        pieces: Vec<Piece>,
    }
    impl Doc {
        fn new(text: &str) -> Self {
            Self {
                pieces: vec![Piece {
                    text: text.to_string(),
                    marked: false,
                }],
            }
        }
        fn plain(&self) -> String {
            self.pieces.iter().map(|piece| piece.text.as_str()).collect()
        }
        fn range_pieces(&self, start: usize, length: usize) -> Vec<usize> {
            let end = start + length;
            let mut out = Vec::new();
            let mut offset = 0usize;
            for (index, piece) in self.pieces.iter().enumerate() {
                let piece_end = offset + piece.text.chars().count();
                if piece_end > start && offset < end {
                    out.push(index);
                }
                offset = piece_end;
            }
            out
        }
        fn is_marked(&self, start: usize, length: usize) -> bool {
            let indices = self.range_pieces(start, length);
            if indices.is_empty() {
                return false;
            }
            indices.iter().all(|index| self.pieces[*index].marked)
        }
        fn apply(&mut self, start: usize, length: usize, active: bool) -> bool {
            let end = start + length;
            let split_points = vec![start, end];
            let mut offset = 0usize;
            let mut segments = Vec::new();
            for piece in self.pieces.drain(..) {
                let chars: Vec<char> = piece.text.chars().collect();
                let piece_start = offset;
                let piece_end = offset + chars.len();
                offset = piece_end;
                let mut cuts = vec![piece_start, piece_end];
                for point in &split_points {
                    if *point > piece_start && *point < piece_end {
                        cuts.push(*point);
                    }
                }
                cuts.sort_unstable();
                cuts.dedup();
                for pair in cuts.windows(2) {
                    let from = pair[0] - piece_start;
                    let to = pair[1] - piece_start;
                    segments.push((
                        chars[from..to].iter().collect::<String>(),
                        piece.marked,
                        pair[0],
                        pair[1],
                    ));
                }
            }
            let mut changed = false;
            for (text, marked, from, to) in segments {
                let inside = to > start && from < end;
                let next = if inside {
                    if marked == active {
                        marked
                    } else {
                        changed = true;
                        active
                    }
                } else {
                    marked
                };
                if let Some(last) = self.pieces.last_mut() {
                    if last.marked == next {
                        last.text.push_str(&text);
                        continue;
                    }
                }
                self.pieces.push(Piece { text, marked: next });
            }
            changed
        }
        fn wrapper_count(&self, _tag: &str) -> usize {
            let mut count = 0usize;
            let mut inside = false;
            for piece in &self.pieces {
                if piece.marked && !inside {
                    count += 1;
                }
                inside = piece.marked;
            }
            count
        }
        fn html_plain_check(&self, expected: &str) {
            assert_eq!(self.plain(), expected);
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    struct Edit {
        position: usize,
        length: usize,
        content: String,
        remove_length: usize,
        format: Option<&'static str>,
        active: bool,
    }
    fn collab_edit(
        connected: bool,
        input_type: &str,
        command: Option<Mark>,
        selection: (usize, usize),
        old_len: usize,
        new_len: usize,
        active: bool,
    ) -> Option<Edit> {
        if !connected {
            return None;
        }
        let mark = command.or_else(|| mark_from_input_type(input_type));
        if let Some(mark) = mark {
            let length = selection.1.saturating_sub(selection.0);
            if length > 0 {
                return Some(Edit {
                    position: selection.0,
                    length,
                    content: String::new(),
                    remove_length: 0,
                    format: Some(match mark {
                        Mark::Bold => "bold",
                        Mark::Italic => "italic",
                        Mark::Underline => "underline",
                    }),
                    active,
                });
            }
        }
        if input_type.starts_with("format") && new_len == old_len {
            return None;
        }
        None
    }
    let mut doc = Doc::new("ABCD");
    assert!(doc.apply(2, 1, true));
    assert!(doc.is_marked(2, 1));
    assert_eq!(doc.wrapper_count("strong"), 1);
    doc.html_plain_check("ABCD");
    let bold_event = collab_edit(true, "formatBold", Some(Mark::Bold), (2, 3), 4, 4, doc.is_marked(2, 1));
    match bold_event {
        Some(edit) => {
            assert_eq!(edit.position, 2);
            assert_eq!(edit.length, 1);
            assert_eq!(edit.content, "");
            assert_eq!(edit.remove_length, 0);
            assert_eq!(edit.format, Some("bold"));
            assert!(edit.active, "author turned bold on");
        }
        None => assert!(false, "bold emits a mark event"),
    }
    assert!(!doc.apply(2, 1, true), "replay does not change markup");
    assert_eq!(doc.wrapper_count("strong"), 1);
    assert_eq!(doc.plain(), "ABCD");
    assert!(doc.apply(2, 1, false));
    assert!(!doc.is_marked(2, 1));
    assert_eq!(doc.wrapper_count("strong"), 0);
    assert_eq!(doc.plain(), "ABCD");
    let off_event = collab_edit(true, "formatBold", Some(Mark::Bold), (2, 3), 4, 4, doc.is_marked(2, 1));
    if let Some(edit) = off_event {
        assert_eq!(edit.format, Some("bold"));
        assert!(!edit.active, "event reports mark removed");
        assert_eq!(edit.content, "");
        assert_eq!(edit.remove_length, 0);
    }

    let mut partial = Doc::new("ABCD");
    assert!(partial.apply(0, 3, true));
    assert_eq!(partial.wrapper_count("strong"), 1);
    assert!(partial.apply(2, 1, false));
    assert!(partial.is_marked(0, 2));
    assert!(!partial.is_marked(2, 1));
    assert_eq!(partial.wrapper_count("strong"), 1);
    assert_eq!(partial.plain(), "ABCD");
    assert!(!partial.apply(2, 1, false), "replayed unbold is idempotent");

    for (mark, tag) in [(Mark::Italic, "em"), (Mark::Underline, "u")] {
        let mut formatted = Doc::new("ABCD");
        assert!(formatted.apply(2, 1, true));
        assert_eq!(mark.tag(), tag);
        assert_eq!(formatted.wrapper_count(tag), 1);
        assert_eq!(formatted.plain(), "ABCD");
        let event = collab_edit(true, mark.input_type(), None, (2, 3), 4, 4, formatted.is_marked(2, 1));
        assert_eq!(
            event.and_then(|edit| edit.format),
            Some(match mark {
                Mark::Bold => "bold",
                Mark::Italic => "italic",
                Mark::Underline => "underline",
            })
        );
    }
    assert!(collab_edit(true, "formatStrikeThrough", None, (2, 3), 4, 4, false).is_none());
    assert!(collab_edit(false, "formatBold", Some(Mark::Bold), (2, 3), 4, 4, true).is_none());
    let mut disconnected = Doc::new("ABCD");
    assert!(disconnected.apply(2, 1, true), "local formatting still applies offline");
    assert_eq!(disconnected.plain(), "ABCD");

    let typing = Edit {
        position: 3,
        length: 0,
        content: "X".to_string(),
        remove_length: 0,
        format: None,
        active: false,
    };
    assert_eq!(typing.content, "X");
    assert_eq!(typing.remove_length, 0);
    assert!(!typing.format.is_some());
}
