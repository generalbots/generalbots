use super::support::{require_absent, require_text, suite};

#[derive(Clone, Debug)]
struct MailFile {
    name: &'static str,
    mime: &'static str,
    size: usize,
    base64: &'static str,
    unreadable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AttachmentPayload {
    filename: String,
    mime: String,
    content_base64: String,
}

#[derive(Clone, Debug)]
struct ComposeState {
    pending: Vec<MailFile>,
    sends: Vec<Vec<AttachmentPayload>>,
    closes: usize,
    status: String,
    notices: Vec<(String, String)>,
}

impl ComposeState {
    fn boot(files: Vec<MailFile>) -> Self {
        Self {
            pending: files,
            sends: Vec::new(),
            closes: 0,
            status: String::new(),
            notices: Vec::new(),
        }
    }

    fn submit(&mut self) {
        let mut attachments = Vec::new();
        for file in &self.pending {
            if file.unreadable {
                let message = format!(
                    "{} could not be read. The message was not sent: remove this attachment or select the file again.",
                    file.name
                );
                self.status = message.clone();
                self.notices.push((message, "error".to_string()));
                return;
            }
            attachments.push(AttachmentPayload {
                filename: file.name.to_string(),
                mime: file.mime.to_string(),
                content_base64: file.base64.to_string(),
            });
        }
        self.sends.push(attachments);
        self.pending.clear();
        self.status = "Email sent".to_string();
        self.notices
            .push((self.status.clone(), "success".to_string()));
        self.closes += 1;
    }
}

#[test]
fn mail_compose_source_blocks_send_on_unreadable_attachment() {
    let compose = suite("mail/modules/01_compose.js");
    require_text(&compose, "function pendingAttachmentPayload()", "attachment serializer");
    require_text(
        &compose,
        "failure.attachmentName = file && file.name ? String(file.name) : \"\";",
        "failure retains file name",
    );
    require_text(
        &compose,
        "{name} could not be read. The message was not sent: remove this attachment or select the file again.",
        "unreadable error names file and outcome",
    );
    require_text(
        &compose,
        "if (failure && failure.attachmentError) {",
        "attachment failure blocks send",
    );
    require_text(
        &compose,
        "notifyAttachmentFailure(failure.attachmentError);",
        "attachment failure surfaced",
    );
    require_text(
        &compose,
        "return { ok: false, reported: true };",
        "send aborts before /api/email/send",
    );
    require_text(
        &compose,
        "return { attachmentError: error };",
        "serializer error carried to submit",
    );
    require_text(
        &compose,
        "if (attachments.length) payload.attachments = attachments;",
        "readable attachments travel in payload",
    );
    require_text(
        &compose,
        "if (!window.__mailComposeSubmitBound) {",
        "submit handler is bound once",
    );
    require_absent(
        &compose,
        ".catch(function () { return []; })",
        "old silent attachment drop is gone",
    );
}

#[test]
fn one_unreadable_file_blocks_send_and_is_named() {
    let mut compose = ComposeState::boot(vec![
        MailFile {
            name: "report.pdf",
            mime: "application/pdf",
            size: 11,
            base64: "cmVwb3J0",
            unreadable: false,
        },
        MailFile {
            name: "gone.pdf",
            mime: "application/pdf",
            size: 12,
            base64: "",
            unreadable: true,
        },
    ]);
    compose.submit();
    assert!(compose.sends.is_empty(), "no send without attachments");
    assert_eq!(compose.closes, 0, "composer stays open");
    assert!(compose.status.contains("gone.pdf"));
    assert!(compose.status.contains("not sent"));
    assert_eq!(compose.pending.len(), 2, "both selected files stay in composer");
    assert!(
        compose
            .notices
            .last()
            .is_some_and(|(_, kind)| kind == "error"),
        "failure surfaced as error notification"
    );
}

#[test]
fn readable_attachments_still_travel_with_send() {
    let mut compose = ComposeState::boot(vec![
        MailFile {
            name: "report.pdf",
            mime: "application/pdf",
            size: 11,
            base64: "cmVwb3J0",
            unreadable: false,
        },
        MailFile {
            name: "photo.png",
            mime: "image/png",
            size: 8,
            base64: "aW1n",
            unreadable: false,
        },
    ]);
    compose.submit();
    assert_eq!(compose.sends.len(), 1, "message sent once");
    let payload = &compose.sends[0];
    assert_eq!(payload.len(), 2, "both attachments in payload");
    assert_eq!(payload[0].filename, "report.pdf");
    assert_eq!(payload[1].filename, "photo.png");
    assert!(compose.pending.is_empty(), "successful send clears pending");
}
