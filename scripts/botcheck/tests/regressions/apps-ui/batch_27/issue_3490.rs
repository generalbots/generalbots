//! Port of `botui/ui/suite/tests/issue_3490_offline.js` (#3490).

#[cfg(test)]
mod tests {
    use crate::batch_27::batch::chat_model::{handoff, Access, ChatEnv};
    use crate::batch_27::batch::{compile_regex, read_repo, LOCALES};

    #[test]
    fn ask_about_source_contract() {
        let entity_chat = read_repo("botui/ui/suite/js/entity-chat.js");
        let ask_about = read_repo("botui/ui/suite/chat/chat-ask-about.js");
        let drafts = read_repo("botui/ui/suite/chat/chat-ask-drafts.js");
        let helpers = read_repo("botui/ui/suite/chat/messages/50_message_a_helpers.js");
        let chat_html = read_repo("botui/ui/suite/partials/chat.html");

        assert!(entity_chat.contains("function handoff("));
        assert!(compile_regex(r"GBEntityChat\s*=\s*\{[^}]*\bhandoff\b")
            .is_match(&entity_chat));
        assert!(entity_chat.contains("\"gb:entity-chat-handoff\""));
        assert!(!compile_regex(r"sendMessage\s*\(")
            .is_match(&entity_chat));
        assert!(!compile_regex(r"\.send\s*\(")
            .is_match(&entity_chat));
        assert!(!compile_regex(r"requestSubmit\s*\(")
            .is_match(&entity_chat));
        assert!(!compile_regex(r"fetch\s*\(")
            .is_match(&entity_chat));
        assert!(!compile_regex(r"localStorage|sessionStorage")
            .is_match(&entity_chat));

        assert!(ask_about.contains("helper.handoff("));
        assert!(ask_about.contains("noNavigate: true"));
        assert!(ask_about.contains("checkAccess"));
        assert!(!compile_regex(r"sendMessage\s*\(")
            .is_match(&ask_about));
        assert!(!compile_regex(r"\.send\s*\(")
            .is_match(&ask_about));
        assert!(ask_about.contains("nothing is sent automatically"));
        assert!(drafts.contains("DRAFT_PREFIX") && drafts.contains("ANCHOR_PREFIX"));
        assert!(chat_html.contains("/suite/chat/chat-ask-drafts.js"));
        assert!(chat_html.contains("/suite/chat/chat-ask-about.js"));
        assert!(chat_html.contains("/suite/js/entity-chat.js"));
        assert!(helpers.contains("GBChatAskAbout.askAbout"));
        assert!(helpers.contains("GBChatAskAbout.replyTo"));

        for locale in LOCALES {
            let catalog = read_repo(&format!("botlib/locales/{locale}/ui-chat.ftl"));
            for key in [
                "chat-ask-about",
                "chat-ask-about-context",
                "chat-ask-about-jump",
                "chat-ask-about-remove",
                "chat-ask-about-added",
                "chat-ask-about-question",
            ] {
                assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
            }
        }
    }

    #[test]
    fn handoff_runtime_keeps_draft_and_never_sends() {
        let mut env = ChatEnv::new("my draft");
        let local = handoff(
            "chat-message:abc",
            "  quoted\ntext ",
            "What?",
            true,
            Access::Allow,
            &mut env,
        );
        assert!(local.ok);
        let local_payload = match local.payload {
            Some(payload) => payload,
            None => {
                assert!(false, "payload");
                return;
            }
        };
        assert_eq!(local_payload.context, "quoted text");
        assert_eq!(local_payload.question, "What?");
        assert_eq!(env.input_value, "my draft");

        let denied = handoff(
            "tasks",
            "Task 1",
            "Why?",
            true,
            Access::Deny(Some("gone".to_string())),
            &mut env,
        );
        assert!(!denied.ok);
        assert_eq!(denied.reason.as_deref(), Some("gone"));

        let handed = handoff(
            "tasks",
            "Task 1, step 2",
            "What is blocking?",
            false,
            Access::Allow,
            &mut env,
        );
        assert!(handed.ok);
        assert_eq!(
            env.input_value,
            "Context: Task 1, step 2\nWhat is blocking?\nmy draft"
        );
        assert_eq!(env.dispatched_input.as_deref(), Some("input"));
        assert_eq!(env.send_calls, 0);

        env.ask_about_present = true;
        env.input_value = "another draft".to_string();
        let event_path = handoff(
            "automations",
            "Run 12, step 3",
            "Explain?",
            false,
            Access::Allow,
            &mut env,
        );
        assert!(event_path.ok);
        let delivered = match env.delivered {
            Some(delivered) => delivered,
            None => {
                assert!(false, "delivered payload");
                return;
            }
        };
        assert_eq!(delivered.context, "Run 12, step 3");
        assert_eq!(env.input_value, "another draft");
        assert_eq!(env.send_calls, 0);
    }
}
