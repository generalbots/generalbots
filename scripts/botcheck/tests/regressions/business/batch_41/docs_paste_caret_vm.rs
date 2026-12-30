use super::support::{apply_delta_text, require_text, suite, utf16_len, utf16_slice};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Payload {
    position: usize,
    content: String,
    length: usize,
    remove_length: usize,
}

#[derive(Clone, Debug)]
struct Pending {
    input_type: String,
    start: usize,
    end: usize,
    text_length: usize,
}

struct Editor {
    text: String,
    cached_len: usize,
    selection: (usize, usize),
    pending: Option<Pending>,
    connected: bool,
    sent: Vec<Payload>,
    typing: Vec<usize>,
}

impl Editor {
    fn boot(html: &str, connected: bool) -> Self {
        Self {
            text: html.to_string(),
            cached_len: utf16_len(html),
            selection: (0, 0),
            pending: None,
            connected,
            sent: Vec::new(),
            typing: Vec::new(),
        }
    }

    fn select(&mut self, start: usize, end: Option<usize>) {
        self.selection = (start, end.unwrap_or(start));
    }

    fn before_input(&mut self, input_type: &str) {
        self.pending = Some(Pending {
            input_type: input_type.to_string(),
            start: self.selection.0,
            end: self.selection.1,
            text_length: self.cached_len,
        });
    }

    fn mutate(&mut self, start: usize, end: usize, insert: &str) {
        if end > start {
            self.text = apply_delta_text(&self.text, start, "", end - start);
        }
        self.text = apply_delta_text(&self.text, start, insert, 0);
        self.select(start + utf16_len(insert), None);
    }

    fn apply_delta(&mut self, position: usize, content: &str, remove_length: usize) {
        self.text = apply_delta_text(&self.text, position, content, remove_length);
        self.cached_len = utf16_len(&self.text);
    }

    fn payload(&self) -> Option<Payload> {
        let new_length = utf16_len(&self.text);
        let (old_length, start, end, input_type) = match &self.pending {
            Some(edit) => (
                edit.text_length,
                Some(edit.start),
                Some(edit.end),
                edit.input_type.as_str(),
            ),
            None => (self.cached_len, None, None, ""),
        };
        if let (Some(raw_start), Some(raw_end)) = (start, end) {
            let bounded_start = raw_start.min(old_length);
            let bounded_end = raw_end.max(bounded_start).min(old_length);
            if bounded_start == bounded_end
                && new_length < old_length
                && input_type.contains("delete")
            {
                return Some(Payload {
                    position: self.selection.0,
                    content: String::new(),
                    length: 0,
                    remove_length: old_length - new_length,
                });
            }
            let remove_length = bounded_end - bounded_start;
            let inserted_end =
                new_length as isize - old_length as isize + bounded_end as isize;
            let content = if inserted_end > bounded_start as isize {
                utf16_slice(&self.text, bounded_start, inserted_end as usize)
            } else {
                String::new()
            };
            if !content.is_empty() || remove_length > 0 {
                return Some(Payload {
                    position: bounded_start,
                    length: utf16_len(&content),
                    content,
                    remove_length,
                });
            }
        }
        let delta = new_length as isize - old_length as isize;
        if delta > 0 {
            let delta = delta as usize;
            let caret = self.selection.0;
            if caret < delta {
                return None;
            }
            let content = utf16_slice(&self.text, caret - delta, caret);
            return Some(Payload {
                position: caret - delta,
                length: utf16_len(&content),
                content,
                remove_length: 0,
            });
        }
        if delta < 0 {
            return Some(Payload {
                position: self.selection.0,
                content: String::new(),
                length: 0,
                remove_length: (-delta) as usize,
            });
        }
        None
    }

    fn input(&mut self, deliver_to: Option<&mut String>) {
        let pre_length = self.pending.as_ref().map(|edit| edit.text_length).unwrap_or(self.cached_len);
        let payload = self.payload();
        if self.connected {
            if let Some(edit) = payload {
                self.typing.push(edit.position);
                self.sent.push(edit.clone());
                if let Some(peer) = deliver_to {
                    let peer_text = peer.clone();
                    *peer = apply_delta_text(
                        &peer_text,
                        edit.position,
                        &edit.content,
                        edit.remove_length,
                    );
                }
                self.cached_len = pre_length + edit.length - edit.remove_length;
                self.pending = None;
                return;
            }
        }
        self.pending = None;
    }

    fn paste(&mut self, start: usize, end: Option<usize>, data: &str, deliver_to: Option<&mut String>) {
        let end = end.unwrap_or(start);
        self.select(start, Some(end));
        self.before_input("insertFromPaste");
        self.mutate(start, end, data);
        self.input(deliver_to);
    }
}

#[test]
fn exact_issue_repro_and_peer_delivery() {
    let mut peer_text = "abcdef".to_string();
    let mut sender = Editor::boot("abcdef", true);
    sender.select(3, None);
    sender.paste(3, None, "XY", Some(&mut peer_text));
    assert_eq!(sender.text, "abcXYdef", "sender: abcXYdef");
    assert_eq!(sender.sent.len(), 1, "one sendEdit");
    let exact = &sender.sent[0];
    assert_eq!(exact.position, 3, "exact position 3");
    assert_eq!(exact.content, "XY", "exact content XY");
    assert_eq!(exact.length, 2, "exact length 2");
    assert_eq!(exact.remove_length, 0, "exact removeLength 0");
    assert_eq!(peer_text, "abcXYdef", "peer: abcXYdef");
    assert_eq!(sender.typing.first().copied(), Some(3), "typing start 3");

    let mut bad = Editor::boot("abcdef", false);
    bad.apply_delta(5, "de", 0);
    assert_eq!(bad.text, "abcdedef", "documented wrong payload still yields abcdedef");
}

#[test]
fn paste_at_both_ends_and_equal_length_replacement() {
    let mut ends = Editor::boot("abcdef", true);
    ends.select(0, None);
    ends.paste(0, None, "XY", None);
    assert_eq!(ends.text, "XYabcdef", "paste at start");
    ends.select(8, None);
    ends.paste(8, None, "Z", None);
    assert_eq!(ends.text, "XYabcdefZ", "paste at end");
    assert!(
        ends.sent[1].position == 8 && ends.sent[1].content == "Z",
        "end payload position 8 content Z"
    );

    let mut replace = Editor::boot("abcdef", true);
    replace.select(2, Some(4));
    replace.paste(2, Some(4), "XY", None);
    assert_eq!(replace.text, "abXYef", "replace text");
    assert_eq!(replace.sent[0].position, 2, "replace position 2");
    assert_eq!(replace.sent[0].content, "XY", "replace content XY");
    assert_eq!(replace.sent[0].remove_length, 2, "replace removeLength 2");
}

#[test]
fn cut_delete_and_backspace_keep_their_branches() {
    let mut cut = Editor::boot("abcdef", true);
    cut.select(1, Some(4));
    cut.before_input("deleteByCut");
    cut.mutate(1, 4, "");
    cut.input(None);
    assert_eq!(cut.text, "aef", "cut text");
    assert!(
        cut.sent[0].position == 1 && cut.sent[0].remove_length == 3,
        "cut payload"
    );

    let mut del = Editor::boot("abcdef", true);
    del.select(3, None);
    del.before_input("deleteContentForward");
    del.mutate(3, 4, "");
    del.input(None);
    assert_eq!(del.text, "abcef", "Delete text");
    assert!(
        del.sent[0].position == 3 && del.sent[0].remove_length == 1,
        "Delete payload"
    );

    let mut back = Editor::boot("abcdef", true);
    back.select(3, None);
    back.before_input("deleteContentBackward");
    back.mutate(2, 3, "");
    back.input(None);
    assert_eq!(back.text, "abdef", "Backspace text");
    assert!(
        back.sent[0].position == 2 && back.sent[0].remove_length == 1,
        "Backspace payload"
    );
}

#[test]
fn multi_block_remote_edit_empty_sequence_and_emoji_payloads() {
    let mut multi = Editor::boot("onetwo", true);
    multi.select(3, None);
    multi.paste(3, None, "XY", None);
    assert_eq!(multi.text, "oneXYtwo", "multi-block pasted text");
    assert!(
        multi.sent[0].position == 3 && multi.sent[0].content == "XY",
        "multi-block payload"
    );

    let mut remote = Editor::boot("abcdef", true);
    remote.apply_delta(2, "QQ", 0);
    assert_eq!(remote.text, "abQQcdef", "remote edit applied");
    remote.select(5, None);
    remote.paste(5, None, "XY", None);
    assert_eq!(remote.text, "abQQcXYdef", "remote-then-paste text");
    assert_eq!(remote.sent[0].position, 5, "remote-then-paste position 5");
    assert_eq!(remote.sent[0].content, "XY", "remote-then-paste content XY");

    let mut emptied = Editor::boot("abcdef", true);
    emptied.select(6, None);
    emptied.paste(6, None, "Z", None);
    assert_eq!(emptied.text, "abcdefZ", "empty-cache baseline text");
    emptied.apply_delta(0, "", 7);
    assert_eq!(emptied.text, "", "remote edit emptied the article");
    emptied.sent.clear();
    emptied.select(0, None);
    emptied.paste(0, None, "XY", None);
    assert_eq!(emptied.text, "XY", "paste after remote empty");
    assert_eq!(emptied.sent.len(), 1, "paste after remote empty emits one edit");
    assert_eq!(emptied.sent[0].position, 0, "paste after remote empty position 0");
    assert_eq!(emptied.sent[0].content, "XY", "paste after remote empty content XY");
    assert_eq!(emptied.sent[0].remove_length, 0, "paste after remote empty removeLength 0");

    let mut seq = Editor::boot("abcdef", true);
    seq.select(3, None);
    seq.paste(3, None, "XY", None);
    seq.select(5, None);
    seq.paste(5, None, "Z", None);
    assert_eq!(seq.text, "abcXYZdef", "typing after paste");
    assert!(
        seq.sent[1].position == 5 && seq.sent[1].content == "Z",
        "second edit anchored at 5"
    );

    let mut emoji = Editor::boot("abcdef", true);
    emoji.select(3, None);
    emoji.paste(3, None, "😀", None);
    assert_eq!(emoji.text, "abc😀def", "emoji text");
    assert_eq!(emoji.sent[0].position, 3, "emoji position 3");
    assert_eq!(emoji.sent[0].content, "😀", "emoji content");
    assert_eq!(emoji.sent[0].length, 2, "emoji length is 2 UTF-16 units");
}

#[test]
fn shipped_editor_collab_and_state_anchors_match_vm_harness() {
    let state = suite("docs/modules/01_state.js");
    let editor = suite("docs/modules/03_editor.js");
    let collab = suite("docs/modules/05_collab.js");
    require_text(&state, "function applyDeltaEdit(article, position, content, removeLength)", "applyDeltaEdit exists");
    require_text(
        &state,
        "docsNoteTextLength(article, article.textContent.length);",
        "applyDeltaEdit updates cached length after remote edit",
    );
    require_text(&editor, "article.addEventListener(\"beforeinput\", function (e) {", "beforeinput listener");
    require_text(&editor, "article.addEventListener(\"input\", function (e) {", "input listener");
    require_text(&editor, "pendingEdit = {", "pending edit captured before mutation");
    require_text(&collab, "function initCollab() {", "collab init exists");
    require_text(&collab, "onEdit: function (msg) {", "collab onEdit handler exists");
    require_text(
        &collab,
        "applyDeltaEdit(article, pos, msg.content, removeLength);",
        "peer onEdit applies delta to article",
    );
}
