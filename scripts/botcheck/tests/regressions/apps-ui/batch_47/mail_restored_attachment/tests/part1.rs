use super::*;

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
