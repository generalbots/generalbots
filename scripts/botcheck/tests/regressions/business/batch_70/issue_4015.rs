use super::support::{suite, Checks};

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode_base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        let first = bytes[index];
        let second = if index + 1 < bytes.len() {
            bytes[index + 1]
        } else {
            0
        };
        let third = if index + 2 < bytes.len() {
            bytes[index + 2]
        } else {
            0
        };
        out.push(BASE64[(first >> 2) as usize] as char);
        out.push(
            BASE64[((((first & 3) << 4) | (second >> 4)) & 63) as usize] as char,
        );
        if index + 1 < bytes.len() {
            out.push(BASE64[((((second & 15) << 2) | (third >> 6)) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if index + 2 < bytes.len() {
            out.push(BASE64[(third & 63) as usize] as char);
        } else {
            out.push('=');
        }
        index += 3;
    }
    out
}

fn decode_base64(text: &str) -> Vec<u8> {
    let mut lookup = [255u8; 256];
    for (value, byte) in BASE64.iter().enumerate() {
        lookup[*byte as usize] = value as u8;
    }
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 3 < bytes.len() {
        let a = lookup[bytes[index] as usize];
        let b = lookup[bytes[index + 1] as usize];
        let c = if bytes[index + 2] == b'=' {
            0
        } else {
            lookup[bytes[index + 2] as usize]
        };
        let d = if bytes[index + 3] == b'=' {
            0
        } else {
            lookup[bytes[index + 3] as usize]
        };
        out.push((a << 2) | (b >> 4));
        if bytes[index + 2] != b'=' {
            out.push((b << 4) | (c >> 2));
        }
        if bytes[index + 3] != b'=' {
            out.push((c << 6) | d);
        }
        index += 4;
    }
    out
}

#[derive(Clone, Debug)]
struct PreviewState {
    conversation: String,
    path: String,
    generation: u32,
}

#[derive(Clone, Debug)]
struct SaveSource {
    conversation: String,
    path: String,
    name: String,
    generation: u32,
}

#[derive(Clone, Debug)]
struct WriteBody {
    path: String,
    content: String,
    scope: String,
    bucket: String,
}

struct PreviewModel {
    state: PreviewState,
    pending_alpha: Option<SaveSource>,
    writes: Vec<WriteBody>,
    statuses: Vec<(String, String)>,
    toasts: Vec<(String, String, String)>,
}

impl PreviewModel {
    fn new() -> Self {
        Self {
            state: PreviewState {
                conversation: "conversation-alpha".to_string(),
                path: "Alpha.txt".to_string(),
                generation: 1,
            },
            pending_alpha: None,
            writes: Vec::new(),
            statuses: Vec::new(),
            toasts: Vec::new(),
        }
    }

    fn status(&mut self, message: &str, kind: &str) {
        self.statuses.push((message.to_string(), kind.to_string()));
    }

    fn current_name(&self) -> String {
        let trimmed = self.state.path.trim_end_matches('/');
        match trimmed.rsplit('/').next() {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => "file".to_string(),
        }
    }

    fn save_to_drive(&mut self) {
        if self.state.conversation.is_empty() || self.state.path.is_empty() {
            return;
        }
        let source = SaveSource {
            conversation: self.state.conversation.clone(),
            path: self.state.path.clone(),
            name: self.current_name(),
            generation: self.state.generation,
        };
        self.status("Saving to Drive…", "busy");
        self.pending_alpha = Some(source);
    }

    fn release_alpha(&mut self, bytes: &[u8]) {
        let source = match self.pending_alpha.take() {
            Some(value) => value,
            None => return,
        };
        let body = WriteBody {
            path: source.name.clone(),
            content: encode_base64(bytes),
            scope: "user".to_string(),
            bucket: "user.gbai".to_string(),
        };
        self.writes.push(body);
        if source.generation == self.state.generation && source.path == self.state.path {
            self.status("Saved to Drive: Alpha.txt", "ok");
        } else {
            self.toasts.push((
                "Saved to Drive".to_string(),
                source.name.clone(),
                "success".to_string(),
            ));
        }
    }

    fn move_to_beta(&mut self) {
        self.state.path = "Beta.txt".to_string();
        self.state.generation = 2;
    }
}

#[test]
fn preview_save_target_source_contracts() {
    let mut checks = Checks::new();
    let source = suite("js/preview-window/99_open.js");
    checks.contains(
        &source,
        "N.saveToDrive = saveToDrive",
        "saveToDrive is exposed",
    );
    checks.contains(
        &source,
        "var source = {\n      conversation: state.conversation,\n      path: state.path,",
        "save captures the source identity before the read resolves",
    );
    checks.contains(
        &source,
        "fetchPreviewFile(source.conversation, source.path)",
        "the read uses the captured source",
    );
    checks.contains(
        &source,
        "body = { path: source.name, content: bytesToBase64(bytes), scope: \"user\" }",
        "the write target is sourced from the captured name",
    );
    checks.contains(
        &source,
        "source.generation === state.generation && source.path === state.path",
        "the completion is confined to the still-current viewer",
    );
    checks.contains(
        &source,
        "window.GBToasts.show(t(\"preview-saved\", \"Saved to Drive\"), source.name, \"success\")",
        "the stale completion is reported against the original name",
    );
    checks.finish("4015_preview_save_target");
}

#[test]
fn preview_save_target_stale_read_writes_alpha() {
    let mut checks = Checks::new();
    let mut model = PreviewModel::new();
    model.save_to_drive();
    model.move_to_beta();
    model.release_alpha(b"FIRST");

    checks.check(
        model.writes.len() == 1,
        format!("one write was produced (got {})", model.writes.len()),
    );
    let first_path = model
        .writes
        .first()
        .map(|write| write.path.clone())
        .unwrap_or_default();
    checks.check(
        first_path == "Alpha.txt",
        format!("Alpha's bytes are written to Alpha.txt, not Beta.txt (got {first_path})"),
    );
    let decoded = model
        .writes
        .first()
        .map(|write| String::from_utf8_lossy(&decode_base64(&write.content)).to_string())
        .unwrap_or_default();
    checks.check(
        decoded == "FIRST",
        "the written bytes are Alpha's FIRST content",
    );
    let lower_checked = model.statuses.iter().any(|(message, _)| {
        message.to_ascii_lowercase().contains("saved to drive")
    });
    checks.check(
        !lower_checked,
        "the now-Beta viewer does not claim the save in its own status line",
    );
    let toast_ok = model.toasts.iter().any(|(title, detail, _)| {
        title.contains("Saved to Drive") && detail.contains("Alpha.txt")
    });
    checks.check(
        toast_ok,
        "the completion is reported against the original Alpha name",
    );
    checks.finish("4015_preview_save_target");
}
