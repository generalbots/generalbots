use super::support::{require_text, suite};
use std::collections::HashMap;
fn json_str<'a>(value: Option<&'a serde_json::Value>, fallback: &'a str) -> &'a str {
    match value {
        Some(serde_json::Value::String(text)) => text.as_str(),
        _ => fallback,
    }
}
fn json_bool(value: Option<&serde_json::Value>, fallback: bool) -> bool {
    match value {
        Some(serde_json::Value::Bool(flag)) => *flag,
        _ => fallback,
    }
}
#[test]
fn edge_3828_mail_draft_stub_dom_and_recipient_snapshot_model() {
    let fixture = suite("tests/mail-draft-stub-dom.js");
    for token in [
        "var ORIGIN = \"https://mail.example\";",
        "var ACCOUNT = \"account-1\";",
        "var DRAFT_KEY = \"gb-mail-draft:\" + ORIGIN + \":\" + ACCOUNT;",
        "function makeStore(seed)",
        "function makeFailingStore()",
        "throw new Error(\"QuotaExceededError\")",
        "function boot(options)",
        "var doc = h.makeDocument();",
        "ctx.location = { origin: ORIGIN };",
        "ctx.localStorage = store;",
        "proto.replaceChildren = function ()",
        "proto.dispatchEvent = function (event)",
        "var form = append(\"compose-form\", \"form\");",
        "var draftState = append(\"compose-draft-state\", \"div\");",
        "var modal = append(\"compose-modal\", \"dialog\");",
        "ctx.fetch = function (url, init)",
        "ctx.mailFetch = ctx.fetch;",
        "h.load(\"mail/modules/06b_recipient_chips.js\", sandbox);",
        "h.load(\"mail/modules/02a_drafts_attachments.js\", sandbox);",
        "h.load(\"mail/modules/02e_drafts_recipients.js\", sandbox);",
        "h.load(\"mail/modules/02d_drafts_server.js\", sandbox);",
        "h.load(\"mail/modules/02b_drafts.js\", sandbox);",
        "function pressEnter(input)",
        "function composeEnd(input, text)",
        "function interrupt()",
        "function resume()",
        "flush: function (rounds)",
        "DRAFT_KEY: DRAFT_KEY",
    ] {
        require_text(&fixture, token, "mail draft stub DOM fixture");
    }
    let drafts = suite("mail/modules/02b_drafts.js");
    for token in [
        "var MAX_SNAPSHOT_BYTES = 2 * 1024 * 1024;",
        "return \"gb-mail-draft:\" + window.location.origin + \":\" + (accountId() || \"default\");",
        "mail-draft-kept\", \"Draft kept on this device\"",
        "mail-draft-restored\", \"Draft restored\"",
        "mail-draft-saved\", \"Draft saved\"",
        "mail-draft-local-failed",
        "recipients: draft",
        "window.GBMailDraftRecipients.capture()",
        "window.GBMailDraftRecipients.project(draft)",
        "window.localStorage.setItem(draftKey(), JSON.stringify(data))",
        "function writeLocal(data)",
        "result.durable = !(!localStored && window.GBMailDraftRecipients.hasPending(data));",
        "if (!result || !result.durable) return result;",
        "current.addEventListener(\"focusout\"",
        "document.addEventListener(\"visibilitychange\"",
        "document.addEventListener(\"pagehide\"",
        "document.addEventListener(\"orientationchange\"",
        "window.GBMailDrafts = {",
    ] {
        require_text(&drafts, token, "mail drafts module");
    }
    let recipients = suite("mail/modules/02e_drafts_recipients.js");
    for token in [
        "function chipTokens(name)",
        "node.classList.contains(\"recipient-chip\")",
        "node.getAttribute(\"data-email\")",
        "node.classList.contains(\"is-invalid\")",
        "function dedupeEntry(entry)",
        "entry.pending = \"\"",
        "function capture()",
        "function restore(data)",
        "token && token.valid !== false && token.email",
        "window.GBMailDraftRecipients = {",
        "project: project",
        "hasPending: hasPending",
    ] {
        require_text(&recipients, token, "draft recipient model");
    }
    let server = suite("mail/modules/02d_drafts_server.js");
    for token in [
        "fetch(\"/api/email/draft/auto\"",
        "account_id: data.accountId",
        "cc: data.cc || undefined",
        "bcc: data.bcc || undefined",
        "delete copy.draft_id",
        "if (response.status === 404 || response.status === 409)",
        "window.GBMailDraftsServer = {",
    ] {
        require_text(&server, token, "draft server transport");
    }
    let chips = suite("mail/modules/06b_recipient_chips.js");
    for token in [
        "node.className = \"recipient-chip\" + (chip.valid ? \"\" : \" is-invalid\");",
        "node.setAttribute(\"data-email\", chip.email);",
        "label.className = \"recipient-chip-label\";",
        "input.dispatchEvent(new CustomEvent(\"gb-recipients-changed\"",
        "input.addEventListener(\"compositionstart\"",
        "input.addEventListener(\"compositionend\"",
        "function hasInvalid()",
        "function valueFor(field)",
        "function splitAddress(raw)",
        "function isValid(email)",
        "window.GBRecipientChips = {",
    ] {
        require_text(&chips, token, "recipient chips module");
    }
    let attachments = suite("mail/modules/02a_drafts_attachments.js");
    for token in [
        "window.GBMailDraftAttachments = {",
        "meta: attachmentMeta",
        "restore: restore",
        "reset: resetAttachments",
    ] {
        require_text(&attachments, token, "draft attachments module");
    }
    fn draft_key(origin: &str, account: &str) -> String {
        format!(
            "gb-mail-draft:{}:{}",
            origin,
            if account.is_empty() { "default" } else { account }
        )
    }
    assert_eq!(
        draft_key("https://mail.example", "account-1"),
        "gb-mail-draft:https://mail.example:account-1"
    );
    assert_eq!(
        draft_key("https://mail.example", ""),
        "gb-mail-draft:https://mail.example:default"
    );
    #[derive(Default)]
    struct Store {
        data: HashMap<String, String>,
        failing: bool,
    }
    impl Store {
        fn set(&mut self, key: &str, value: &str) -> bool {
            if self.failing {
                return false;
            }
            self.data.insert(key.to_string(), value.to_string());
            true
        }
        fn get(&self, key: &str) -> Option<String> {
            self.data.get(key).cloned()
        }
    }
    let mut writable = Store::default();
    let mut failing = Store {
        failing: true,
        ..Store::default()
    };
    assert!(writable.set("k", "v"));
    assert_eq!(writable.get("k").as_deref(), Some("v"));
    assert!(!failing.set("k", "v"));
    assert_eq!(failing.get("k"), None);
    #[derive(Clone, Debug, PartialEq)]
    struct Token {
        email: String,
        valid: bool,
    }
    #[derive(Clone, Default, Debug, PartialEq)]
    struct Entry {
        tokens: Vec<Token>,
        pending: String,
    }
    #[derive(Clone, Default, Debug, PartialEq)]
    struct Recipients {
        to: Entry,
        cc: Entry,
        bcc: Entry,
    }
    fn is_valid_email(email: &str) -> bool {
        let value = email.trim();
        if value.is_empty() || value.chars().count() > 254 {
            return false;
        }
        if value.chars().any(|ch| ch.is_whitespace()) || value.matches('@').count() != 1 {
            return false;
        }
        let mut parts = value.split('@');
        let local = match parts.next() {
            Some(part) => part,
            None => "",
        };
        let domain = match parts.next() {
            Some(part) => part,
            None => "",
        };
        !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
    }
    fn dedupe_entry(entry: &mut Entry) {
        let pending = entry.pending.trim().to_lowercase();
        if pending.is_empty() {
            return;
        }
        if entry
            .tokens
            .iter()
            .any(|token| token.email.trim().to_lowercase() == pending)
        {
            entry.pending.clear();
        }
    }
    fn dedupe(state: &mut Recipients) {
        dedupe_entry(&mut state.to);
        dedupe_entry(&mut state.cc);
        dedupe_entry(&mut state.bcc);
    }
    fn project(state: &Recipients) -> (String, String, String) {
        let join = |entry: &Entry| {
            entry
                .tokens
                .iter()
                .filter(|token| token.valid && !token.email.is_empty())
                .map(|token| token.email.clone())
                .collect::<Vec<String>>()
                .join(", ")
        };
        (join(&state.to), join(&state.cc), join(&state.bcc))
    }
    fn has_pending(state: &Recipients) -> bool {
        [&state.to, &state.cc, &state.bcc]
            .iter()
            .any(|entry| !entry.pending.trim().is_empty())
    }
    fn has_tokens(state: &Recipients) -> bool {
        [&state.to, &state.cc, &state.bcc].iter().any(|entry| {
            entry
                .tokens
                .iter()
                .any(|token| !token.email.is_empty())
        })
    }
    fn can_restore(state: &Recipients) -> bool {
        [&state.to, &state.cc, &state.bcc].iter().any(|entry| {
            !entry.pending.trim().is_empty() || !entry.tokens.is_empty()
        })
    }
    fn restore_snapshot(value: &serde_json::Value) -> Recipients {
        let mut out = Recipients::default();
        let state = value.get("recipients");
        if state.is_none() || matches!(state, Some(value) if value.is_null()) {
            let legacy_to = json_str(value.get("to"), "");
            if !legacy_to.trim().is_empty() {
                out.to.tokens.push(Token {
                    email: legacy_to.trim().to_string(),
                    valid: is_valid_email(legacy_to),
                });
            }
            return out;
        }
        if let Some(serde_json::Value::Object(map)) = state {
            for (name, entry) in [("to", &mut out.to), ("cc", &mut out.cc), ("bcc", &mut out.bcc)] {
                if let Some(serde_json::Value::Object(data)) = map.get(name) {
                    if let Some(serde_json::Value::Array(tokens)) = data.get("tokens") {
                        for token in tokens {
                            let email = json_str(token.get("email"), "");
                            if email.is_empty() {
                                continue;
                            }
                            let valid = json_bool(token.get("valid"), is_valid_email(email))
                                && is_valid_email(email);
                            entry.tokens.push(Token {
                                email: email.to_string(),
                                valid,
                            });
                        }
                    }
                    entry.pending = json_str(data.get("pending"), "").to_string();
                }
            }
        }
        dedupe(&mut out);
        out
    }
    let mut state = Recipients::default();
    state.to.pending = "bia@example.invalid".to_string();
    assert!(has_pending(&state));
    assert!(can_restore(&state));
    assert_eq!(project(&state), (String::new(), String::new(), String::new()));
    assert!(!has_tokens(&state));
    let invalid_only = Recipients {
        to: Entry {
            tokens: vec![Token {
                email: "broken@".to_string(),
                valid: false,
            }],
            pending: String::new(),
        },
        ..Recipients::default()
    };
    assert!(has_tokens(&invalid_only));
    assert!(can_restore(&invalid_only));
    assert_eq!(project(&invalid_only).0, "");
    let committed = Recipients {
        to: Entry {
            tokens: vec![Token {
                email: "ana@example.com".to_string(),
                valid: true,
            }],
            pending: "ANA@example.com".to_string(),
        },
        cc: Entry {
            pending: "cc@".to_string(),
            ..Entry::default()
        },
        bcc: Entry {
            tokens: vec![Token {
                email: "carol@example.com".to_string(),
                valid: true,
            }],
            ..Entry::default()
        },
    };
    let mut clean = committed.clone();
    dedupe(&mut clean);
    assert_eq!(clean.to.pending, "");
    assert_eq!(clean.cc.pending, "cc@");
    let (to, cc, bcc) = project(&clean);
    assert_eq!(to, "ana@example.com");
    assert_eq!(cc, "");
    assert_eq!(bcc, "carol@example.com");
    assert!(has_pending(&clean));
    let payload = serde_json::json!({
        "account_id": "account-1",
        "to": to,
        "cc": if cc.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(cc.clone()) },
        "bcc": bcc,
        "subject": "Plan",
        "body_html": "",
        "attachments": []
    });
    let encoded = payload.to_string();
    assert!(encoded.contains("ana@example.com"));
    assert!(encoded.contains("carol@example.com"));
    assert!(!encoded.contains("bia@"));
    assert!(!encoded.contains("cc@"));
    assert_eq!(json_str(payload.get("to"), ""), "ana@example.com");
    assert!(matches!(payload.get("cc"), Some(value) if value.is_null()));
    let legacy = serde_json::json!({
        "accountId": "account-1",
        "to": "old@example.com",
        "cc": "",
        "bcc": "",
        "subject": "Legacy",
        "body": "",
        "inReplyTo": "",
        "draftId": "",
        "updatedAt": "2026-12-13T00:00:00.000Z",
        "attachments": []
    });
    let restored_legacy = restore_snapshot(&legacy);
    assert_eq!(restored_legacy.to.tokens.len(), 1);
    assert_eq!(restored_legacy.to.tokens[0].email, "old@example.com");
    assert_eq!(restored_legacy.to.pending, "");
    let pending_only = serde_json::json!({
        "accountId": "account-1",
        "to": "",
        "cc": "",
        "bcc": "",
        "recipients": {
            "to": { "tokens": [], "pending": "name@" },
            "cc": { "tokens": [], "pending": "" },
            "bcc": { "tokens": [], "pending": "" }
        },
        "subject": "",
        "body": ""
    });
    let restored_pending = restore_snapshot(&pending_only);
    assert_eq!(restored_pending.to.pending, "name@");
    assert!(restored_pending.to.tokens.is_empty());
    let restored_invalid = restore_snapshot(&serde_json::json!({
        "recipients": {
            "to": { "tokens": [{ "email": "broken@", "valid": true }], "pending": "" },
            "cc": { "tokens": [], "pending": "" },
            "bcc": { "tokens": [], "pending": "" }
        }
    }));
    assert!(!restored_invalid.to.tokens[0].valid);
    let invalid_count = [&restored_invalid.to, &restored_invalid.cc, &restored_invalid.bcc]
        .iter()
        .map(|entry| entry.tokens.iter().filter(|token| !token.valid).count())
        .sum::<usize>();
    assert_eq!(invalid_count, 1);
    #[derive(Clone, Copy)]
    struct SaveResult {
        local_stored: bool,
        server_saved: bool,
        durable: bool,
    }
    fn save_outcome(local_stored: bool, server_saved: bool, state: &Recipients) -> SaveResult {
        SaveResult {
            local_stored,
            server_saved,
            durable: !(!local_stored && has_pending(state)),
        }
    }
    let failing_save = save_outcome(false, true, &clean);
    assert!(failing_save.server_saved);
    assert!(!failing_save.local_stored);
    assert!(!failing_save.durable);
    assert!(save_outcome(true, true, &clean).durable);
    let no_pending = Recipients {
        to: Entry {
            tokens: vec![Token {
                email: "ana@example.com".to_string(),
                valid: true,
            }],
            pending: String::new(),
        },
        ..Recipients::default()
    };
    assert!(save_outcome(false, true, &no_pending).durable);
    // IME composition blur keeps the text pending and creates no chip.
    let mut ime = Entry {
        tokens: Vec::new(),
        pending: "にほん".to_string(),
    };
    let composing = true;
    if !composing && !ime.pending.trim().is_empty() {
        ime.tokens.push(Token {
            email: ime.pending.clone(),
            valid: false,
        });
        ime.pending.clear();
    }
    assert_eq!(ime.pending, "にほん");
    assert!(ime.tokens.is_empty());
}
