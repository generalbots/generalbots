use super::support::{
    apply_delta_text, require_text, suite, utf16_len, utf16_slice,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Payload {
    position: usize,
    content: String,
    remove_length: usize,
}

#[derive(Clone, Debug)]
struct PendingEdit {
    input_type: String,
    selection_start: usize,
    selection_end: usize,
    text_length: usize,
}

fn edit_payload(
    new_text: &str,
    pending: Option<&PendingEdit>,
    last_text_length: usize,
    caret: usize,
) -> Option<Payload> {
    let new_length = utf16_len(new_text);
    let (old_length, selection, input_type) = match pending {
        Some(edit) => (
            edit.text_length,
            Some((edit.selection_start, edit.selection_end)),
            edit.input_type.as_str(),
        ),
        None => (last_text_length, None, ""),
    };
    if let Some((raw_start, raw_end)) = selection {
        let bounded_start = raw_start.min(old_length);
        let bounded_end = raw_end.max(bounded_start).min(old_length);
        if bounded_start == bounded_end
            && new_length < old_length
            && input_type.contains("delete")
        {
            return Some(Payload {
                position: caret,
                content: String::new(),
                remove_length: old_length - new_length,
            });
        }
        let remove_length = bounded_end - bounded_start;
        let inserted_end =
            new_length as isize - old_length as isize + bounded_end as isize;
        let content = if inserted_end > bounded_start as isize {
            utf16_slice(new_text, bounded_start, inserted_end as usize)
        } else {
            String::new()
        };
        if !content.is_empty() || remove_length > 0 {
            return Some(Payload {
                position: bounded_start,
                content,
                remove_length,
            });
        }
    }
    let delta = new_length as isize - old_length as isize;
    if delta > 0 {
        let delta = delta as usize;
        if caret < delta {
            return None;
        }
        return Some(Payload {
            position: caret - delta,
            content: utf16_slice(new_text, caret - delta, caret),
            remove_length: 0,
        });
    }
    if delta < 0 {
        return Some(Payload {
            position: caret,
            content: String::new(),
            remove_length: (-delta) as usize,
        });
    }
    None
}

struct Case {
    name: &'static str,
    old: &'static str,
    selection: (usize, usize),
    target: Option<(usize, usize)>,
    omit_before_input: bool,
    input_type: &'static str,
    new_text: &'static str,
    caret: usize,
    expected: (usize, &'static str, usize),
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "paste when beforeinput is unavailable",
            old: "abcdef",
            selection: (3, 3),
            target: None,
            omit_before_input: true,
            input_type: "",
            new_text: "abcXYdef",
            caret: 5,
            expected: (3, "XY", 0),
        },
        Case {
            name: "IME replaces its target even when the selection is collapsed",
            old: "abcdef",
            selection: (4, 4),
            target: Some((2, 4)),
            omit_before_input: false,
            input_type: "insertCompositionText",
            new_text: "ab日本ef",
            caret: 4,
            expected: (2, "日本", 2),
        },
        Case {
            name: "#3724 exact case: paste XY after abc",
            old: "abcdef",
            selection: (3, 3),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abcXYdef",
            caret: 5,
            expected: (3, "XY", 0),
        },
        Case {
            name: "paste at the start",
            old: "abcdef",
            selection: (0, 0),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "XYabcdef",
            caret: 2,
            expected: (0, "XY", 0),
        },
        Case {
            name: "paste at the end",
            old: "abcdef",
            selection: (6, 6),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abcdefXY",
            caret: 8,
            expected: (6, "XY", 0),
        },
        Case {
            name: "paste across a paragraph boundary",
            old: "one\n\ntwo",
            selection: (5, 5),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "one\n\nX\ntwo",
            caret: 7,
            expected: (5, "X\n", 0),
        },
        Case {
            name: "replace a selected range with the same-length text",
            old: "abcdef",
            selection: (2, 4),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abXYef",
            caret: 4,
            expected: (2, "XY", 2),
        },
        Case {
            name: "replace a selected range with longer text",
            old: "abcdef",
            selection: (2, 4),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abXYZef",
            caret: 5,
            expected: (2, "XYZ", 2),
        },
        Case {
            name: "replace a selected range at the end with shorter text",
            old: "abcdef",
            selection: (4, 6),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abcdX",
            caret: 5,
            expected: (4, "X", 2),
        },
        Case {
            name: "delete a selected range forward",
            old: "abcdef",
            selection: (2, 4),
            target: None,
            omit_before_input: false,
            input_type: "deleteContentForward",
            new_text: "abef",
            caret: 2,
            expected: (2, "", 2),
        },
        Case {
            name: "cut a selected range",
            old: "abcdef",
            selection: (1, 4),
            target: None,
            omit_before_input: false,
            input_type: "deleteByCut",
            new_text: "aef",
            caret: 1,
            expected: (1, "", 3),
        },
        Case {
            name: "collapsed Backspace keeps the length-delta branch",
            old: "abcdef",
            selection: (3, 3),
            target: None,
            omit_before_input: false,
            input_type: "deleteContentBackward",
            new_text: "abdef",
            caret: 2,
            expected: (2, "", 1),
        },
        Case {
            name: "collapsed Delete keeps the length-delta branch",
            old: "abcdef",
            selection: (3, 3),
            target: None,
            omit_before_input: false,
            input_type: "deleteContentForward",
            new_text: "abcef",
            caret: 3,
            expected: (3, "", 1),
        },
        Case {
            name: "normal typing",
            old: "abcdef",
            selection: (3, 3),
            target: None,
            omit_before_input: false,
            input_type: "insertText",
            new_text: "abcxdef",
            caret: 4,
            expected: (3, "x", 0),
        },
        Case {
            name: "emoji paste (UTF-16 surrogate pair)",
            old: "abcdef",
            selection: (3, 3),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abc😀def",
            caret: 5,
            expected: (3, "😀", 0),
        },
        Case {
            name: "emoji selected and replaced by one code unit",
            old: "ab😀cd",
            selection: (2, 4),
            target: None,
            omit_before_input: false,
            input_type: "insertFromPaste",
            new_text: "abXcd",
            caret: 3,
            expected: (2, "X", 2),
        },
        Case {
            name: "combining character insertion",
            old: "abc",
            selection: (3, 3),
            target: None,
            omit_before_input: false,
            input_type: "insertText",
            new_text: "abc\u{0301}",
            caret: 4,
            expected: (3, "\u{0301}", 0),
        },
    ]
}

#[test]
fn paste_payloads_use_pre_edit_selection_for_every_case() {
    for case in cases() {
        let old_length = utf16_len(case.old);
        let selected = case.target.unwrap_or(case.selection);
        let pending = if case.omit_before_input {
            None
        } else {
            Some(PendingEdit {
                input_type: case.input_type.to_string(),
                selection_start: selected.0,
                selection_end: selected.1,
                text_length: old_length,
            })
        };
        let payload = edit_payload(case.new_text, pending.as_ref(), old_length, case.caret)
            .unwrap_or_else(|| { assert!(false, "{}: expected one sendEdit payload", case.name); loop {} });
        assert_eq!(
            payload.position, case.expected.0,
            "{}: position mismatch",
            case.name
        );
        assert_eq!(
            payload.content, case.expected.1,
            "{}: content mismatch",
            case.name
        );
        assert_eq!(
            payload.remove_length, case.expected.2,
            "{}: removeLength mismatch",
            case.name
        );
        assert_eq!(
            utf16_len(&payload.content),
            utf16_len(case.expected.1),
            "{}: length must match content UTF-16 units",
            case.name
        );
        assert_eq!(
            apply_delta_text(case.old, payload.position, &payload.content, payload.remove_length),
            case.new_text,
            "{}: payload applied to old text must equal new text",
            case.name
        );
        assert_eq!(
            payload.position, case.expected.0,
            "{}: typing start must match edit position",
            case.name
        );
    }
}

#[test]
fn shipped_editor_captures_pre_edit_selection_and_uses_utf16_deltas() {
    let editor = suite("docs/modules/03_editor.js");
    let state = suite("docs/modules/01_state.js");
    require_text(&editor, "function docsCollabEditPayload(article, pendingEdit, lastTextLength)", "delta builder exists");
    require_text(
        &editor,
        "getSelectionCharacterOffsets(article, targets.length === 1 ? targets[0] : null)",
        "beforeinput reads pre-edit selection/target range",
    );
    require_text(&editor, "selectionStart: selection.start,", "pending edit keeps selection start");
    require_text(&editor, "selectionEnd: selection.end,", "pending edit keeps selection end");
    require_text(&editor, "textLength: docsCachedTextLength(article)", "pending edit keeps cached pre-edit length");
    require_text(&editor, "var start = typeof edit.selectionStart === \"number\" ? edit.selectionStart : null;", "pre-edit start used by payload");
    require_text(&editor, "var end = typeof edit.selectionEnd === \"number\" ? edit.selectionEnd : null;", "pre-edit end used by payload");
    require_text(
        &editor,
        "if (start === end && newLength < oldLength && inputType.indexOf(\"delete\") >= 0)",
        "collapsed deletion keeps post-edit caret branch",
    );
    require_text(&editor, "var removeLength = end - start;", "replacement removes selected span");
    require_text(&editor, "var insertedEnd = newLength - oldLength + end;", "inserted text derived from delta");
    require_text(&editor, "var delta = newLength - oldLength;", "missing-beforeinput fallback derives backward from caret");
    require_text(&editor, "length: edit.content.length,", "payload length is content UTF-16 length");
    require_text(&state, "function applyDeltaEdit(article, position, content, removeLength)", "applyDeltaEdit exists");
    require_text(
        &state,
        "if (typeof docsNoteTextLength === \"function\") docsNoteTextLength(article, article.textContent.length);",
        "applied delta refreshes cached text length",
    );
}
