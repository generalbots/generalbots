//! Port of `botui/ui/suite/tests/issue_3483_offline.js` (#3483).

#[cfg(test)]
mod tests {
    use crate::batch_27::batch::chips_model::{is_valid, split_address, split_tokens};
    use crate::batch_27::batch::{read_repo, LOCALES};

    #[test]
    fn address_helpers_runtime() {
        let named = split_address(Some("\"Ana Lima\" <ana@x.com>"));
        assert_eq!(named.name, "Ana Lima");
        assert_eq!(named.email, "ana@x.com");
        let bare = split_address(Some("ana@x.com "));
        assert_eq!(bare.name, "");
        assert_eq!(bare.email, "ana@x.com");
        let trimmed = split_address(Some(", ana@x.com;"));
        assert_eq!(trimmed.email, "ana@x.com");

        assert!(is_valid(Some("ana@x.com")));
        assert!(is_valid(Some("ana.lima+tag@sub.example.org")));
        assert!(!is_valid(Some("ana@")));
        assert!(!is_valid(Some("ana @x.com")));
        assert!(!is_valid(Some("")));
        assert!(is_valid(Some("a@b.co")));
        assert!(!is_valid(Some("a@b")));

        assert_eq!(
            split_tokens(Some("a@x.com, b@y.com;\nc@z.com")),
            vec!["a@x.com", "b@y.com", "c@z.com"]
        );
        assert!(split_tokens(Some("  ,, ")).is_empty());
    }

    #[test]
    fn suggestions_contract() {
        let source = read_repo("botui/ui/suite/mail/modules/06_recipient_suggest.js");
        assert!(source.contains("/api/xrm/contacts/suggestions?q="));
        assert!(source.contains("&field=\" + encodeURIComponent(field)"));
        assert!(source.contains("&account_id=\" + encodeURIComponent(snapshot.account)"));
        assert!(source.contains("setAttribute(\"role\", \"listbox\")"));
        assert!(source.contains("setAttribute(\"role\", \"combobox\")"));
        assert!(source.contains("\"ArrowDown\"") && source.contains("\"ArrowUp\""));
        assert!(source.contains("\"Enter\"") && source.contains("\"Escape\""));
        assert!(source.contains("aria-activedescendant"));
        assert!(source.contains("snapshot.seq !== requestId"));
        assert!(source.contains("snapshot.account === accountId()"));
        assert!(source.contains("unique.push(item)"));
        assert!(source.contains("if (field === \"bcc\")"));
        assert!(source.contains("[\"compose-to\", \"compose-cc\"].forEach"));
        assert!(source.contains("modal.addEventListener(\"close\""));
        assert!(source.contains("GBRecipientChips.addToken"));
    }

    #[test]
    fn chips_contract() {
        let source = read_repo("botui/ui/suite/mail/modules/06b_recipient_chips.js");
        assert!(source.contains("host.setAttribute(\"role\", \"list\")"));
        assert!(source.contains("node.className = \"recipient-chip\""));
        assert!(source.contains("classList.contains(\"recipient-chip\")"));
        assert!(source.contains("\"mail-recipient-invalid\""));
        assert!(source.contains("is-invalid"));
        assert!(source.contains("addEventListener(\"paste\""));
        assert!(source.contains("splitTokens"));
        assert!(source.contains("\"mail-recipient-duplicate\""));
        assert!(source.contains("\"mail-recipient-move\""));
        assert!(source.contains("\"mail-recipient-remove\""));
        assert!(source.contains("gb-recipients-changed"));
        assert!(source.contains("function setValues") && source.contains("function valueFor"));
        assert!(source.contains("function hasInvalid"));
        assert!(source.contains(
            "state[field].some(function (chip) { return !chip.valid; })"
        ));
        assert!(source.contains("window.GBRecipientChips ="));
    }

    #[test]
    fn draft_and_server_contract() {
        let drafts = read_repo("botui/ui/suite/mail/modules/02b_drafts.js");
        assert!(drafts.contains("localStorage.setItem(draftKey()"));
        assert!(drafts.contains("\"gb-mail-draft:\""));
        assert!(drafts.contains("data-draft-id"));
        assert!(drafts.contains("openServerDraft"));
        assert!(drafts.contains("function discard"));
        assert!(drafts.contains("function minimize"));
        assert!(drafts.contains("function forget"));
        assert!(drafts.contains("mail-draft-restore-action"));
        assert!(drafts.contains("mail-draft-attachment-reattach"));
        assert!(drafts.contains("window.openMailDraft = openServerDraft"));
        assert!(drafts.contains("row.account_id"));
        assert!(!drafts.contains("hasInvalid()"));
        let compose = read_repo("botui/ui/suite/mail/modules/01_compose.js");
        assert!(compose.contains("hasInvalid()") && compose.contains("compose-recipient-status"));

        let server = read_repo("botui/ui/suite/mail/modules/02d_drafts_server.js");
        assert!(server.contains("/api/email/draft/auto"));
        assert!(server.contains("payload.draft_id = data.draftId"));
        assert!(server.contains("response.status === 404 || response.status === 409"));
        assert!(server.contains("delete copy.draft_id") && server.contains("copied: true"));
        assert!(server.contains("method: \"DELETE\"") && server.contains("/api/email/draft/"));

        let templates = read_repo("botui/ui/suite/mail/mail-templates.js");
        for id in [
            "compose-to-chips",
            "compose-cc-chips",
            "compose-bcc-chips",
            "compose-recipient-status",
            "compose-draft-state",
        ] {
            assert!(templates.contains(&format!("id=\"{id}\"")), "composer has #{id}");
        }
        assert!(templates.contains("role=\"status\" aria-live=\"polite\""));

        let html = read_repo("botui/ui/suite/mail/mail.html");
        let order = [
            "02a_drafts_attachments.js",
            "02b_drafts.js",
            "02d_drafts_server.js",
            "06_recipient_suggest.js",
            "06b_recipient_chips.js",
        ];
        let mut at: i64 = -1;
        for file in order {
            let next = html.find(file).map(|v| v as i64).unwrap_or(-1);
            assert!(next > at, "{file} loads after the module before it");
            at = next;
        }

        let handler = read_repo("botserver/crates/botemail/src/draft_handler.rs");
        assert!(handler.contains("UPDATE email_drafts SET"));
        assert!(handler.contains("INSERT INTO email_drafts"));
        assert!(handler.contains("attachments = $8"));
        assert!(handler.contains("\"attachments\": row.attachments"));
        assert!(handler.contains("DELETE FROM email_drafts WHERE id = $1 AND user_id = $2"));

        let list = read_repo("botserver/crates/botemail/src/handlers/htmx/mail_list_render.rs");
        assert!(list.contains("folder.eq_ignore_ascii_case(\"drafts\")"));
        assert!(list.contains("data-draft-id="));
        assert!(list.contains("openMailDraft("));

        let suggestions = read_repo("botserver/crates/botxrm/src/ui/fragments/recipient_suggestions.rs");
        assert!(suggestions.contains("source: \"xrm\""));
        assert!(suggestions.contains("source: \"recent\""));
        assert!(suggestions.contains("source: \"directory\""));
        assert!(suggestions.contains("user_id = $1") && suggestions.contains("own.contains"));
        let routes = read_repo("botserver/crates/botxrm/src/routes.rs");
        assert!(routes.contains("/api/xrm/contacts/suggestions"));
    }

    #[test]
    fn locale_catalogs() {
        let keys = [
            "mail-recipient-suggestions",
            "mail-recipient-scope",
            "mail-recipient-source-recent",
            "mail-recipient-source-directory",
            "mail-recipient-source-xrm",
            "mail-recipient-invalid",
            "mail-recipient-count",
            "mail-recipient-duplicate",
            "mail-recipient-added",
            "mail-recipient-moved",
            "mail-recipient-removed",
            "mail-recipient-pasted",
            "mail-recipient-fix-invalid",
            "mail-recipient-required",
            "mail-recipient-move",
            "mail-recipient-remove",
        ];
        let email_draft_keys = [
            "mail-draft-unsent",
            "mail-draft-restore-action",
            "mail-draft-restored",
            "mail-draft-local-failed",
            "mail-draft-kept",
            "mail-draft-attachment-missing",
            "mail-compose-minimize",
        ];
        let productivity_draft_keys = [
            "mail-draft-saved",
            "mail-draft-saved-copy",
            "mail-draft-conflict",
            "mail-draft-offline",
            "mail-draft-not-saved",
            "mail-draft-attachment-reattach",
            "mail-discard",
            "mail-to",
            "mail-cc",
            "mail-bcc",
        ];
        for locale in LOCALES {
            let email = read_repo(&format!("botlib/locales/{locale}/email.ftl"));
            for key in keys.iter().chain(email_draft_keys.iter()) {
                assert!(email.contains(&format!("{key} =")), "{locale} carries {key}");
            }
            let productivity = read_repo(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
            for key in productivity_draft_keys {
                assert!(
                    productivity.contains(&format!("{key} =")),
                    "{locale} carries {key}"
                );
            }
        }
    }
}
