//! Port of `botui/ui/suite/tests/issue_3779_mail_restored_attachment_offline.js` (#3779).
//!
//! Runs the restored-attachment state machine (shared pending list, durable
//! draft snapshot, outgoing payload and unavailable-placeholder refusal) in a
//! pure Rust model. The shipped modules are pinned with source checks.

#[cfg(test)]
mod tests {
    use crate::batch::common::read_repo;
    use serde_json::{json, Value};
    use std::collections::BTreeMap;

    const QA_DATA_URL: &str = "data:text/plain;base64,cWE=";
    const DRAFT_KEY: &str = "gb-mail-draft:https://mail.example:account-1";
    const MAX_ATTACHMENT_BYTES: usize = 1024 * 1024;

    #[derive(Clone, Debug)]
    struct RestoreItem {
        name: String,
        mime: String,
        size: usize,
        data_url: String,
    }

    impl RestoreItem {
        fn new(name: &str, mime: &str, size: usize, data_url: &str) -> Self {
            Self {
                name: name.to_string(),
                mime: mime.to_string(),
                size,
                data_url: data_url.to_string(),
            }
        }
    }

    #[derive(Clone, Debug)]
    struct PendingFile {
        name: String,
        mime: String,
        size: usize,
        data_url: String,
        bytes: Option<Vec<u8>>,
        unavailable: bool,
    }

    #[derive(Clone, Debug)]
    struct SavedAttachment {
        name: String,
        mime: String,
        size: usize,
        data_url: String,
    }

    struct MailAttachments {
        pending: Vec<PendingFile>,
        unavailable_chips: Vec<String>,
        saves: Vec<Vec<SavedAttachment>>,
        sends: Vec<Vec<Value>>,
        closes: usize,
        status: String,
        local_store: BTreeMap<String, String>,
    }

    fn base64_encode(bytes: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = *chunk.get(1).unwrap_or(&0) as u32;
            let b2 = *chunk.get(2).unwrap_or(&0) as u32;
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
            out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
            if chunk.len() > 1 {
                out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(ALPHABET[(n & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    fn base64_decode(input: &str) -> Option<Vec<u8>> {
        let mut buf: u32 = 0;
        let mut bits: u32 = 0;
        let mut out = Vec::new();
        for byte in input.bytes() {
            if byte.is_ascii_whitespace() {
                continue;
            }
            if byte == b'=' {
                break;
            }
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            buf = (buf << 6) | value as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((buf >> bits) & 0xff) as u8);
            }
        }
        Some(out)
    }

    fn data_url_mime(data_url: &str) -> String {
        let source = data_url.strip_prefix("data:").unwrap_or("");
        source
            .split(|ch| ch == ';' || ch == ',')
            .next()
            .unwrap_or("")
            .to_string()
    }

    fn decode_data_url(data_url: &str) -> Option<Vec<u8>> {
        let comma = data_url.find(',')?;
        let header = &data_url[..comma];
        let body = &data_url[comma + 1..];
        if header.contains(";base64") {
            base64_decode(body)
        } else {
            Some(body.as_bytes().to_vec())
        }
    }

    fn file_from_item(item: &RestoreItem) -> Option<(Vec<u8>, String)> {
        let bytes = decode_data_url(&item.data_url)?;
        let mime = if !item.mime.is_empty() {
            item.mime.clone()
        } else {
            let mime = data_url_mime(&item.data_url);
            if mime.is_empty() {
                "application/octet-stream".to_string()
            } else {
                mime
            }
        };
        Some((bytes, mime))
    }

    fn pending_index(pending: &[PendingFile], item: &RestoreItem) -> Option<usize> {
        for (index, file) in pending.iter().enumerate() {
            if file.name != item.name {
                continue;
            }
            let same_size = file.size == item.size;
            if same_size || file.size == 0 || item.size == 0 {
                return Some(index);
            }
        }
        None
    }

    impl MailAttachments {
        fn boot() -> Self {
            Self {
                pending: Vec::new(),
                unavailable_chips: Vec::new(),
                saves: Vec::new(),
                sends: Vec::new(),
                closes: 0,
                status: String::new(),
                local_store: BTreeMap::new(),
            }
        }

        fn reattach_text(name: &str) -> String {
            format!("Reattach {name}: the draft keeps the file name only.")
        }

        fn mark_unavailable(&mut self, item: &RestoreItem) {
            if let Some(index) = pending_index(&self.pending, item) {
                if !self.pending[index].unavailable {
                    return;
                }
            } else {
                self.pending.push(PendingFile {
                    name: item.name.clone(),
                    mime: if item.mime.is_empty() {
                        "application/octet-stream".to_string()
                    } else {
                        item.mime.clone()
                    },
                    size: item.size,
                    data_url: String::new(),
                    bytes: None,
                    unavailable: true,
                });
            }
            if !self.unavailable_chips.contains(&item.name) {
                self.unavailable_chips.push(item.name.clone());
            }
            self.status = Self::reattach_text(&item.name);
        }

        fn restore(&mut self, items: Vec<RestoreItem>) {
            for item in items {
                if item.name.is_empty() {
                    continue;
                }
                if let Some(index) = pending_index(&self.pending, &item) {
                    if self.pending[index].unavailable && !item.data_url.is_empty() {
                        if let Some((bytes, mime)) = file_from_item(&item) {
                            let size = bytes.len();
                            self.pending[index] = PendingFile {
                                name: item.name.clone(),
                                mime,
                                size,
                                data_url: item.data_url.clone(),
                                bytes: Some(bytes),
                                unavailable: false,
                            };
                            self.unavailable_chips.retain(|name| name != &item.name);
                        }
                    }
                    continue;
                }
                let file = if !item.data_url.is_empty() {
                    file_from_item(&item)
                } else {
                    None
                };
                match file {
                    Some((bytes, mime)) => {
                        let size = bytes.len();
                        self.pending.push(PendingFile {
                            name: item.name.clone(),
                            mime,
                            size,
                            data_url: item.data_url.clone(),
                            bytes: Some(bytes),
                            unavailable: false,
                        });
                    }
                    None => self.mark_unavailable(&item),
                }
            }
        }

        fn pending_len(&self) -> usize {
            self.pending.len()
        }

        fn chip_text(&self, name: &str) -> String {
            if self.unavailable_chips.iter().any(|chip| chip == name) {
                format!("{} ×", Self::reattach_text(name))
            } else {
                String::new()
            }
        }

        fn meta(&self) -> Vec<SavedAttachment> {
            self.pending
                .iter()
                .map(|file| {
                    let data_url = if file.unavailable
                        || file.bytes.is_none()
                        || file.size > MAX_ATTACHMENT_BYTES
                    {
                        String::new()
                    } else {
                        file.data_url.clone()
                    };
                    SavedAttachment {
                        name: file.name.clone(),
                        mime: file.mime.clone(),
                        size: file.size,
                        data_url,
                    }
                })
                .collect()
        }

        fn save(&mut self) -> bool {
            let attachments = self.meta();
            self.saves.push(attachments.clone());
            let values: Vec<Value> = attachments
                .iter()
                .map(|item| {
                    json!({
                        "name": item.name.clone(),
                        "type": item.mime.clone(),
                        "size": item.size,
                        "dataUrl": item.data_url.clone()
                    })
                })
                .collect();
            let snapshot = json!({
                "accountId": "account-1",
                "subject": "Issue 3779 draft",
                "attachments": values
            });
            self.local_store
                .insert(DRAFT_KEY.to_string(), snapshot.to_string());
            true
        }

        fn stored_snapshot_attachments(&self) -> Vec<Value> {
            self.local_store
                .get(DRAFT_KEY)
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|value| value.get("attachments").and_then(Value::as_array).cloned())
                .unwrap_or_default()
        }

        fn submit(&mut self) {
            if let Some(unavailable) = self.pending.iter().find(|file| file.unavailable) {
                let name = unavailable.name.clone();
                self.status = format!(
                    "{name} could not be read. The message was not sent: remove this attachment or select the file again."
                );
                return;
            }
            let attachments: Vec<Value> = self
                .pending
                .iter()
                .map(|file| {
                    let bytes = file
                        .bytes
                        .clone()
                        .or_else(|| decode_data_url(&file.data_url))
                        .unwrap_or_default();
                    json!({
                        "filename": file.name.clone(),
                        "mime": file.mime.clone(),
                        "content_base64": base64_encode(&bytes)
                    })
                })
                .collect();
            self.sends.push(attachments);
            self.pending.clear();
            self.unavailable_chips.clear();
            self.closes += 1;
        }
    }

    #[test]
    fn restore_with_bytes_reaches_save_and_send() {
        let mut app = MailAttachments::boot();
        app.restore(vec![RestoreItem::new("qa.txt", "text/plain", 2, QA_DATA_URL)]);
        assert_eq!(app.pending_len(), 1);
        assert_eq!(app.pending[0].name, "qa.txt");
        assert!(!app.pending[0].unavailable);
        assert_eq!(app.pending[0].size, 2);

        assert!(app.save());
        assert_eq!(app.saves.len(), 1);
        let saved = &app.saves[0];
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "qa.txt");
        assert_eq!(saved[0].data_url, QA_DATA_URL);
        let snapshot = app.stored_snapshot_attachments();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0]["dataUrl"], json!(QA_DATA_URL));

        app.submit();
        assert_eq!(app.sends.len(), 1);
        let payload = &app.sends[0];
        assert_eq!(payload.len(), 1);
        assert_eq!(payload[0]["filename"], json!("qa.txt"));
        assert_eq!(payload[0]["content_base64"], json!("cWE="));
        assert_eq!(app.pending_len(), 0, "successful send clears pending list");
    }

    #[test]
    fn restore_without_bytes_marks_unavailable_and_blocks_send() {
        let mut app = MailAttachments::boot();
        app.restore(vec![RestoreItem::new("qa.txt", "text/plain", 2, "")]);
        assert_eq!(app.unavailable_chips, vec!["qa.txt".to_string()]);
        let text = app.chip_text("qa.txt");
        assert!(text.contains("qa.txt"), "chip names the file: {text}");
        assert!(text.contains("Reattach"), "chip asks for reattach: {text}");
        assert_eq!(app.pending_len(), 1);
        assert!(app.pending[0].unavailable);

        assert!(app.save());
        assert_eq!(app.saves.len(), 1);
        let saved = &app.saves[0];
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "qa.txt");
        assert_eq!(saved[0].data_url, "");
        let snapshot = app.stored_snapshot_attachments();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0]["name"], json!("qa.txt"));
        assert_eq!(snapshot[0]["dataUrl"], json!(""));

        app.submit();
        assert!(app.sends.is_empty());
        assert_eq!(app.closes, 0);
        assert!(app.status.contains("qa.txt"), "status names attachment: {}", app.status);
        assert!(app.status.contains("not sent"), "status says not sent: {}", app.status);
        assert_eq!(app.pending_len(), 1);
    }

    #[test]
    fn duplicate_restore_and_placeholder_upgrade() {
        let mut app = MailAttachments::boot();
        let item = RestoreItem::new("qa.txt", "text/plain", 2, QA_DATA_URL);
        app.restore(vec![item.clone()]);
        app.restore(vec![item]);
        assert_eq!(app.pending_len(), 1);

        let mut upgrade = MailAttachments::boot();
        upgrade.restore(vec![RestoreItem::new("qa.txt", "text/plain", 2, "")]);
        assert_eq!(upgrade.unavailable_chips.len(), 1);
        assert!(upgrade.pending[0].unavailable);
        upgrade.restore(vec![RestoreItem::new("qa.txt", "text/plain", 2, QA_DATA_URL)]);
        assert_eq!(upgrade.pending_len(), 1);
        assert!(!upgrade.pending[0].unavailable);
        assert!(upgrade.unavailable_chips.is_empty());
    }

    #[test]
    fn attachment_source_contract() {
        let attachments = read_repo("botui/ui/suite/mail/modules/02a_drafts_attachments.js");
        for needle in [
            "var UNAVAILABLE_ATTRIBUTE = \"data-mail-attachment-unavailable\";",
            "function activeSession()",
            "function pendingIndex(pending, item)",
            "function unavailablePlaceholder(item)",
            "__unavailable: true",
            "function decodeDataUrl(dataUrl)",
            "function fileFromItem(item)",
            "function markUnavailable(item)",
            "function restore(items)",
            "pending[index] = stamp(upgraded, session, conversation);",
            "removeUnavailableChip(item.name);",
            "window.GBMailDraftAttachments = {",
        ] {
            assert!(attachments.contains(needle), "missing attachment contract: {needle}");
        }
        let compose = read_repo("botui/ui/suite/mail/modules/01_compose.js");
        for needle in [
            "function pendingAttachmentPayload()",
            "filename: file.name",
            "content_base64: content",
            "/api/email/send",
            "function notifyAttachmentFailure(error)",
            "{name} could not be read. The message was not sent: remove this attachment or select the file again.",
            "window.GBMailDraftAttachments.claim()",
            "if (!window.__mailComposeSubmitBound)",
        ] {
            assert!(compose.contains(needle), "missing compose contract: {needle}");
        }
        let drafts = read_repo("botui/ui/suite/mail/modules/02b_drafts.js");
        for needle in [
            "dataUrl: \"\"",
            "attachments: attachments || []",
            "window.localStorage.setItem(draftKey(), JSON.stringify(data))",
            "\"gb-mail-draft:\"",
            "window.GBMailDraftAttachments.restore(data.attachments);",
        ] {
            assert!(drafts.contains(needle), "missing drafts contract: {needle}");
        }
    }
}
