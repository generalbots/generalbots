use super::*;

#[test]
fn app_panel_and_people_actions_use_the_shared_handoff() {
    let panel = read("botui/ui/suite/js/entity-chat-app.js");
    let forbidden = match Regex::new(r#"fallbackDraft|getElementById\(["']messageInput|querySelector\(["']#messageInput"#) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex: {error}");
            return;
        }
    };
    assert!(!forbidden.is_match(&panel), "app panel has no direct composer write");
    assert!(panel.contains("api.handoff("), "app panel uses shared handoff");
    let people = read("botui/ui/suite/people/modules/people-state/02b_contact_profile.js");
    let start = between(&people, "function startChat", "function sendEmail");
    let forbidden_start = match Regex::new(r#"getElementById\(["']messageInput"#) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex: {error}");
            return;
        }
    };
    assert!(!forbidden_start.is_match(&start));
    assert!(!start.contains("personDraftBound") && !start.contains("personDraftKey"));
    assert!(start.contains("api.handoff("));
    assert!(start.contains("gb-chat-draft:person:"));
    assert!(start.contains("draftStore: contactDraftStore()"));
    assert!(read("botui/ui/suite/people/modules/people-state/05_profile_handoff.js").contains("GBEntityChat.attach"));
}

#[test]
fn every_reused_handoff_string_exists_in_all_ten_catalogs() {
    for locale in LOCALES {
        let common = read(&format!("botlib/locales/{locale}/common.ftl"));
        let chat = read(&format!("botlib/locales/{locale}/entity-chat.ftl"));
        let people = read(&format!("botlib/locales/{locale}/contacts.ftl"));
        assert!(common.contains("action-retry ="), "{locale} Retry label");
        assert!(chat.contains("entity-chat-chat-unavailable ="), "{locale} draft notice");
        assert!(people.contains("people-chat-draft-prefix ="), "{locale} contact context");
    }
}

#[test]
fn chat_closed_handoff_opens_writes_once_and_focuses() {
    let mut model = Model::new(false, None, true);
    let mut store = Store::new();
    let opts = HandoffOptions { draft_key: Some("person:a".to_string()), draft_store: true, ..HandoffOptions::default() };
    let result = model.handoff(&mut store, "people", "About Ana:", "Draft a message to Ana for my review. Do not send it.", opts);
    assert!(result.ok);
    assert_eq!(model.opened, 1);
    assert_eq!(model.opened_with.as_deref(), Some("chat"));
    assert!(model.input.is_none());
    model.mount_chat("");
    model.flush(&mut store);
    assert!(model.input_value().contains("Context: About Ana:"));
    assert!(model.input_value().contains("Draft a message to Ana for my review. Do not send it."));
    assert!(model.input_focused);
    assert_eq!(store.get("person:a"), Some(model.input_value()));
    assert_eq!(model.send_calls, 0);
}

#[test]
fn chat_open_with_unrelated_text_keeps_draft_and_never_duplicates() {
    let mut model = Model::new(true, Some("my unrelated draft"), true);
    let mut store = Store::new();
    let opts = HandoffOptions { draft_key: Some("person:a".to_string()), draft_store: true, ..HandoffOptions::default() };
    let context = "About Ana:";
    let question = "Draft a message to Ana for my review. Do not send it.";
    model.handoff(&mut store, "people", context, question, opts.clone());
    assert!(model.input_value().contains("my unrelated draft"));
    assert!(model.input_has_question_once(question), "question appears once");
    let first = model.input_value().to_string();
    model.handoff(&mut store, "people", context, question, opts);
    assert_eq!(model.input_value(), first);
    assert_eq!(model.send_calls, 0);
}

#[test]
fn switching_records_preserves_each_scoped_draft() {
    let mut model = Model::new(true, Some(""), true);
    let mut store = Store::new();
    let a_key = "person:a";
    let a_context = "About Ana:";
    let a_question = "Draft a message to Ana.";
    let b_key = "person:b";
    let b_context = "About Ben:";
    let b_question = "Draft a message to Ben.";
    let a_opts = HandoffOptions { draft_key: Some(a_key.to_string()), draft_store: true, placement: Some("below".to_string()), ..HandoffOptions::default() };
    model.handoff(&mut store, "people", a_context, a_question, a_opts.clone());
    model.append_input(&mut store, "\nAna note");
    let a_draft = store.get(a_key).unwrap_or("").to_string();
    assert!(a_draft.contains("Ana note"));
    let b_opts = HandoffOptions { draft_key: Some(b_key.to_string()), draft_store: true, placement: Some("below".to_string()), ..HandoffOptions::default() };
    model.handoff(&mut store, "people", b_context, b_question, b_opts);
    assert!(model.input_value().contains("Ana note"));
    assert!(model.input_value().contains(b_question));
    assert_eq!(store.get(a_key), Some(a_draft.as_str()));
    model.set_input_value("");
    model.handoff(&mut store, "people", a_context, a_question, a_opts);
    assert!(model.input_value().contains("Ana note"));
    assert!(!model.input_value().contains(b_question));
}

#[test]
fn changed_scope_during_loading_only_lets_latest_draft_land() {
    let mut model = Model::new(false, None, true);
    let mut store = Store::new();
    let a_opts = HandoffOptions { draft_key: Some("person:a".to_string()), draft_store: true, ..HandoffOptions::default() };
    let b_opts = HandoffOptions { draft_key: Some("person:b".to_string()), draft_store: true, ..HandoffOptions::default() };
    model.handoff(&mut store, "people", "About Ana:", "Draft a message to Ana.", a_opts);
    model.handoff(&mut store, "people", "About Ben:", "Draft a message to Ben.", b_opts);
    model.mount_chat("");
    model.flush(&mut store);
    assert!(model.input_value().contains("About Ben:"));
    assert!(!model.input_value().contains("About Ana:"));
    assert_eq!(model.send_calls, 0);
}

#[test]
fn revoked_reference_is_refused_before_composer_changes() {
    let mut model = Model::new(true, Some("keep"), true);
    let mut store = Store::new();
    let opts = HandoffOptions {
        draft_key: Some("person:a".to_string()),
        check_access: Some("access revoked".to_string()),
        ..HandoffOptions::default()
    };
    let result = model.handoff(&mut store, "people", "About Ana:", "Draft a message to Ana.", opts);
    assert!(!result.ok);
    assert_eq!(result.reason.as_deref(), Some("access revoked"));
    assert_eq!(model.input_value(), "keep");
    assert_eq!(model.send_calls, 0);
}

#[test]
fn chat_unavailable_keeps_draft_and_offers_retry() {
    let mut model = Model::new(false, None, false);
    let mut store = Store::new();
    let opts = HandoffOptions { draft_key: Some("person:a".to_string()), ..HandoffOptions::default() };
    let question = "Draft a message to Ana for my review. Do not send it.";
    let result = model.handoff(&mut store, "people", "About Ana:", question, opts);
    assert!(!result.ok);
    let Some(offer) = result.unavailable else {
        assert!(false, "unavailable offer");
        return;
    };
    assert_eq!(offer.payload.source, "people");
    assert_eq!(offer.payload.context, "About Ana:");
    assert_eq!(offer.payload.question, question);
    let Some(toast) = model.toasts.last() else {
        assert!(false, "toast");
        return;
    };
    assert_eq!(toast.title, "Chat");
    assert!(toast.message.contains("question was kept"));
    assert_eq!(toast.kind, "error");
    assert_eq!(toast.retry_id, Some(offer.retry.id));
    assert!(model.input.is_none());
    model.open_window();
    model.mount_chat("");
    model.retry(&mut store, &offer.retry);
    model.flush(&mut store);
    assert!(model.input_value().contains(question));
    assert_eq!(model.send_calls, 0);
}

#[test]
fn in_chat_event_path_keeps_draft_and_docs_anchor() {
    let mut model = Model::new(true, Some("my draft"), true);
    model.chat_ask_about = true;
    let mut store = Store::new();
    let opts = HandoffOptions {
        no_mention: true,
        docs_improve_anchor: Some("docs-improve-42".to_string()),
        ..HandoffOptions::default()
    };
    let result = model.handoff(&mut store, "docs", "Selected passage", "Improve this passage", opts);
    assert!(result.ok);
    assert_eq!(model.dispatched.len(), 1);
    assert_eq!(model.input_value(), "my draft");
    assert_eq!(model.input.as_ref().and_then(|input| input.docs_anchor.as_deref()), Some("docs-improve-42"));
    assert_eq!(model.send_calls, 0);
}

#[test]
fn attach_routes_reviewed_question_through_same_handoff() {
    let mut model = Model::new(true, Some(""), true);
    let mut store = Store::new();
    let opts = HandoffOptions {
        entity: Some(Entity { kind: "person".to_string(), id: "p-1".to_string(), name: "Ana".to_string() }),
        placement: Some("below".to_string()),
        ..HandoffOptions::default()
    };
    let result = model.handoff(
        &mut store,
        "person:p-1",
        "Authorized profile: Ana",
        "What does this profile tell me?",
        opts,
    );
    let status = if result.ok { "Added to Chat as a draft. Nothing is sent from here." } else { "error" };
    assert!(status.contains("draft"));
    let value = model.input_value();
    assert!(value.contains("@person:Ana"));
    assert!(value.contains("Context: Authorized profile: Ana"));
    assert!(value.contains("What does this profile tell me?"));
    assert_eq!(model.send_calls, 0);
}
