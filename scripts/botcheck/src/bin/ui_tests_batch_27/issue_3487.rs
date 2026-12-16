//! Port of `botui/ui/suite/tests/issue_3487_offline.js` (#3487).

#[cfg(test)]
mod tests {
    use crate::batch::{read_repo, LOCALES};
    use regex::Regex;

    #[test]
    fn send_email_action_contract() {
        let shared = read_repo("botui/ui/suite/js/gb-send-email.js");
        let mail = read_repo("botui/ui/suite/mail/modules/08_record_draft.js");

        assert!(shared.contains("var PERMISSION = \"mail.send\""));
        assert!(shared.contains("/api/rbac/my-permissions"));
        assert!(shared.contains("if (!allowed)"));
        assert!(shared.contains("gb-mail-record-drafts"));
        assert!(shared.contains("openDeepLink(\"mail\""));
        assert!(shared.contains("mail-record-subject"));
        assert!(shared.contains("mail-record-context"));
        assert!(!shared.contains("/api/email/send"));
        assert!(!shared.contains("requestSubmit"));

        assert!(mail.contains("field(\"compose-to\")"));
        assert!(mail.contains("field(\"compose-subject\")"));
        assert!(mail.contains("field(\"compose-body\")"));
        assert!(mail.contains("hasComposerContent"));
        assert!(mail.contains("saveDraft"));
        assert!(mail.contains("mail-record-draft-ready"));
        assert!(mail.contains("mail-record-draft-waiting"));
        assert!(!Regex::new(r"requestSubmit|\.submit\(")
            .expect("valid regex")
            .is_match(&mail));

        let integrations = [
            "botui/ui/suite/people/modules/people-state/02_contacts.js",
            "botui/ui/suite/people/modules/people-state/02b_contact_profile.js",
            "botui/ui/suite/hr/modules/04_candidates.js",
            "botserver/crates/botxrm/src/ui/fragments/record_detail.rs",
            "botserver/crates/bottickets/src/ui/handle_tickets_cards.rs",
            "botserver/crates/botbilling/src/billing_ui/handle_subscription_cancel.rs",
            "botui/ui/suite/xrm/xrm-pipeline-move-panel.js",
        ];
        for file in integrations {
            assert!(
                read_repo(file).contains("data-gb-send-email"),
                "{file} exposes the shared action"
            );
        }

        let composers = [
            "botui/ui/suite/calendar/modules/09_event_email.js",
            "botui/ui/suite/meet/modules/86_email_link.js",
            "botui/ui/suite/tasks/tasks-email.js",
            "botui/ui/suite/photos/modules/03_email.js",
            "botui/ui/suite/js/collab-share.js",
        ];
        for file in composers {
            let source = read_repo(file);
            assert!(source.contains("GBSendEmail.compose"), "{file} hands the record to Mail");
            assert!(!source.contains("/api/email/send"), "{file} never sends email itself");
        }

        for locale in LOCALES {
            let catalog = read_repo(&format!("botlib/locales/{locale}/email.ftl"));
            for key in [
                "mail-record-subject",
                "mail-record-context",
                "mail-record-draft-ready",
                "mail-record-draft-waiting",
                "mail-record-draft-denied",
                "mail-record-no-recipient",
            ] {
                assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
            }
            let contacts = read_repo(&format!("botlib/locales/{locale}/contacts.ftl"));
            assert!(
                contacts.contains("contacts-action-send-email ="),
                "{locale} carries the action label"
            );
        }
    }
}
