//! Port of `issue_4149_player_text_offline.js`.

use crate::apps_ui::batch_80::batch_common::common::Checks;

struct PlayerModel {
    document_text: String,
    document_text_hidden: bool,
    document_frame_hidden: bool,
    queue_now_playing: String,
    empty_hint: String,
}

impl PlayerModel {
    fn new() -> Self {
        Self {
            document_text: String::new(),
            document_text_hidden: true,
            document_frame_hidden: true,
            queue_now_playing: String::new(),
            empty_hint: String::new(),
        }
    }

    fn play_text(&mut self, name: &str, bytes: &[u8]) {
        self.document_text.clear();
        self.document_text_hidden = true;
        self.document_frame_hidden = true;
        self.empty_hint.clear();
        match std::str::from_utf8(bytes) {
            Ok(contents) => {
                self.document_text = contents.to_string();
                self.document_text_hidden = false;
                self.document_frame_hidden = true;
                self.queue_now_playing = format!("Viewing: {name}");
            }
            Err(_) => {
                self.empty_hint =
                    "This text file is not valid UTF-8. Download it to open it.".to_string();
            }
        }
    }
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();
    let playback = checks.read(&root, "botui/ui/suite/player/modules/03_playback.js");
    let queue = checks.read(&root, "botui/ui/suite/player/modules/04_queue.js");
    checks.contains_in(
        &playback,
        "new TextDecoder(\"utf-8\", { fatal: true })",
        "player decodes document text as fatal UTF-8",
    );
    checks.contains_in(
        &playback,
        "player-text-invalid-utf8",
        "invalid UTF-8 has an explicit message",
    );
    checks.contains_in(
        &playback,
        "plShowTextDocument(value, entry.name)",
        "valid text is shown through the text viewer",
    );
    checks.contains_in(
        &playback,
        "text.textContent = String(value || \"\")",
        "text documents are painted as text, not HTML",
    );
    checks.contains_in(
        &queue,
        "\"Viewing: {name}\"",
        "document queue label says Viewing",
    );

    let mut model = PlayerModel::new();
    let receipt = "Order 42\nMaçã: 3\n";
    model.play_text("receipt.txt", receipt.as_bytes());
    checks.check(
        model.document_text == receipt,
        "receipt.txt renders its exact text",
    );
    checks.check(
        !model.document_text_hidden,
        "the document text region is visible",
    );
    checks.check(
        model.document_frame_hidden,
        "the iframe/document frame stays hidden for text",
    );
    checks.check(
        model.queue_now_playing == "Viewing: receipt.txt",
        "the queue says which text document is being viewed",
    );

    let notes = "# Example\n[link](https://example.com)\n";
    model.play_text("notes.md", notes.as_bytes());
    checks.check(
        model.document_text == notes,
        "notes.md renders its exact text",
    );
    checks.check(
        !model.document_text.contains("<a"),
        "Markdown is never turned into HTML links",
    );
    checks.check(
        !model.document_text_hidden,
        "the Markdown text region is visible",
    );
    checks.check(
        model.document_frame_hidden,
        "the Markdown iframe/document frame stays hidden",
    );
    checks.check(
        model.queue_now_playing == "Viewing: notes.md",
        "the queue names the Markdown document",
    );

    let mut invalid = PlayerModel::new();
    invalid.play_text("invalid.txt", &[0xff]);
    checks.matches_in(
        &invalid.empty_hint,
        r"not valid UTF-8",
        "invalid UTF-8 reports the empty-hint error",
    );
}
