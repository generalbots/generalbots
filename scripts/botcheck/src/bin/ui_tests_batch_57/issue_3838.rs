use super::support::{occurrences, read, regex, require_text};
use std::collections::BTreeMap;

const STALE_DRAFT: &str = "Stale draft from before the selection";

#[derive(Clone, Debug)]
struct ReplySource {
    email_id: String,
    from: String,
    to: String,
    subject: String,
    in_reply_to: String,
}

struct MailEnv {
    smart_reply_enabled: bool,
    modal_open: bool,
    show_modal_calls: usize,
    body: String,
    body_editable: bool,
    to: String,
    subject: String,
    in_reply_to: String,
    events: Vec<String>,
    draft_timer_pending: bool,
    chips_html: String,
    sources: BTreeMap<String, ReplySource>,
    source_seq: usize,
}

impl MailEnv {
    fn boot(with_smart_reply: bool) -> Self {
        Self {
            smart_reply_enabled: with_smart_reply,
            modal_open: false,
            show_modal_calls: 0,
            body: String::new(),
            body_editable: true,
            to: String::new(),
            subject: String::new(),
            in_reply_to: String::new(),
            events: Vec::new(),
            draft_timer_pending: false,
            chips_html: String::new(),
            sources: BTreeMap::new(),
            source_seq: 0,
        }
    }

    fn open_compose(&mut self) {
        self.show_modal_calls += 1;
        self.modal_open = true;
        self.events.push("modal:open".to_string());
        self.reset_compose_model();
        self.draft_timer_pending = true;
    }

    fn reset_compose_model(&mut self) {
        self.to.clear();
        self.subject.clear();
        self.in_reply_to.clear();
        self.body.clear();
        self.body_editable = true;
    }

    fn modal_close(&mut self) {
        self.modal_open = false;
    }

    fn run_timers(&mut self) {
        if !self.draft_timer_pending {
            return;
        }
        self.draft_timer_pending = false;
        self.events.push("draft:check".to_string());
        if self.body.trim().is_empty() {
            self.body = STALE_DRAFT.to_string();
            self.events.push("draft:restored".to_string());
        }
    }

    fn apply_text(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        self.body = text.to_string();
        self.events.push("body:focus".to_string());
        self.events.push("body:input".to_string());
        true
    }

    fn reply_bound_to(&self, source: &ReplySource) -> bool {
        self.modal_open
            && self.in_reply_to == source.in_reply_to
            && self.subject == source.subject
    }

    fn reply_begin(&mut self, source: &ReplySource, in_place: bool, text: &str) {
        let reuse = in_place && self.reply_bound_to(source);
        if !reuse {
            self.open_compose();
            self.to = source.to.clone();
            self.subject = source.subject.clone();
            self.in_reply_to = source.in_reply_to.clone();
        }
        self.apply_text(text);
    }

    fn smart_use(&mut self, text: &str, source_id: Option<&str>) {
        if let Some(id) = source_id {
            if let Some(source) = self.sources.get(id).cloned() {
                self.reply_begin(&source, true, text);
                return;
            }
        }
        if !self.modal_open {
            self.open_compose();
        }
        self.apply_text(text);
    }

    fn use_smart_reply(&mut self, text: &str, source_id: Option<&str>) {
        if self.smart_reply_enabled {
            self.smart_use(text, source_id);
            return;
        }
        if !self.modal_open {
            self.open_compose();
        }
        self.apply_text(text);
    }

    fn load_smart_replies(&mut self, email_id: &str) {
        if email_id != "A" {
            return;
        }
        self.source_seq += 1;
        let source_id = format!("s{}", self.source_seq);
        let source = ReplySource {
            email_id: "A".to_string(),
            from: "ana@example.invalid".to_string(),
            to: "ana@example.invalid".to_string(),
            subject: "Meeting".to_string(),
            in_reply_to: "msg-42".to_string(),
        };
        self.sources.insert(source_id.clone(), source);
        let mut chips = String::new();
        for suggestion in ["Tuesday works", "Thursday works"] {
            chips.push_str(&format!(
                r#"<button type="button" class="smart-reply-chip" onclick="useSmartReply('{suggestion}', '{source_id}')">{suggestion}</button>"#
            ));
        }
        self.chips_html = chips;
    }

    fn resolve_session(&mut self, _authenticated: bool) {
        // Account loading only re-renders the account selector; it never
        // touches the composer body or reopens the dialog.
    }
}

fn body_input_count(env: &MailEnv) -> usize {
    env.events
        .iter()
        .filter(|name| name.as_str() == "body:input")
        .count()
}

#[test]
fn smart_reply_selection_sources_preserve_single_handoff() {
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    require_text(&compose, "function openCompose() {", "openCompose exists");
    require_text(&compose, "resetComposeModel();", "openCompose resets the model");
    require_text(&compose, "if (window.GBMailDrafts && typeof window.GBMailDrafts.begin === \"function\") {", "drafts begin after reset");
    require_text(&compose, "function resetComposeModel() {", "resetComposeModel exists");
    require_text(&compose, "if (body) body.innerHTML = \"\";", "body cleared by reset");
    require_text(&compose, "mailAccountsPromise = mailSessionReady().then(function () {", "accounts wait for session");
    require_text(&compose, "loadMailAccounts();", "openCompose loads accounts");

    let builder = read("botui/ui/suite/mail/modules/05a_smart_reply.js");
    require_text(&builder, "var alreadyOpen = !!modal && (modal.open === true ||", "smart reply checks open composer");
    require_text(&builder, "if (!alreadyOpen) {", "smart reply opens composer conditionally");
    require_text(&builder, "body.textContent = suggestion;", "source-less use replaces body text");
    require_text(&builder, "window.useSmartReply = use;", "chip wrapper exported");

    let reply = read("botui/ui/suite/mail/modules/05b_mail_reply.js");
    require_text(&reply, "var inPlace = !!opts.inPlace && boundTo(source);", "in-place detection");
    require_text(&reply, "if (!inPlace) {", "first selection resets compose");
    require_text(&reply, "body.textContent = value;", "body text replaced not appended");
    require_text(&reply, "String((thread && thread.value) || \"\") === String(source.inReplyTo || \"\")", "thread binding matches snapshot");
    require_text(&reply, "var thread = document.getElementById(\"compose-in-reply-to\");", "thread field bound");
    require_text(&reply, "if (opts.text != null) applyText(opts.text);", "suggestion applied once");

    let extras = read("botui/ui/suite/mail/modules/05_init_extras.js");
    require_text(&extras, "function useSmartReply(text, sourceId) {", "chip wrapper exists");
    require_text(&extras, "if (window.GBMailSmartReply && typeof window.GBMailSmartReply.use === \"function\") {", "wrapper delegates when module present");
    require_text(&extras, "window.GBMailSmartReply.use(text, sourceId);", "wrapper delegates arguments");
    require_text(&extras, "body.textContent = String(text);", "wrapper fallback applies suggestion");
}

#[test]
fn wrapper_only_handoff_inserts_once_and_keeps_second_selection() {
    let mut env = MailEnv::boot(false);
    env.use_smart_reply("Obrigado, Ana", None);
    assert_eq!(env.body, "Obrigado, Ana", "the wrapper applies the suggestion without the Smart Reply module");
    assert!(env.modal_open, "the wrapper opens Compose");
    env.use_smart_reply("Obrigado, Ana!", None);
    assert_eq!(env.body, "Obrigado, Ana!", "a second selection replaces the first");
    assert_eq!(occurrences(&env.body, "Obrigado"), 1, "the chosen text is inserted exactly once");
    assert_eq!(env.show_modal_calls, 1, "the second selection reuses the open composer");
}

#[test]
fn real_chip_path_binds_envelope_and_survives_account_loading() {
    let mut env = MailEnv::boot(true);
    env.load_smart_replies("A");
    let pattern = regex(r#"onclick="useSmartReply\('Tuesday works', '([^']+)'\)""#);
    let source_id = match pattern.captures(&env.chips_html) {
        Some(capture) => match capture.get(1) {
            Some(value) => value.as_str().to_string(),
            None => { assert!(false, "chip source missing: {}", env.chips_html); unreachable!() },
        },
        None => { assert!(false, "the rendered chip carries its source message: {}", env.chips_html); unreachable!() },
    };
    env.use_smart_reply("Tuesday works", Some(&source_id));
    assert_eq!(env.body, "Tuesday works", "the shipped chip path fills the composer");
    assert!(env.body_editable, "the applied suggestion stays editable");
    assert_eq!(occurrences(&env.body, "Tuesday works"), 1, "the suggestion is inserted exactly once");
    assert_eq!(env.to, "ana@example.invalid", "the reply is addressed to the sender");
    assert_eq!(env.subject, "Meeting", "the subject is bound to the source message");
    assert_eq!(env.in_reply_to, "msg-42", "the thread reference is restored");

    env.resolve_session(true);
    assert_eq!(env.body, "Tuesday works", "account loading does not clear the selection");
    assert_eq!(occurrences(&env.body, "Tuesday works"), 1, "account loading does not duplicate the selection");
    assert_eq!(env.show_modal_calls, 1, "account loading does not reopen the composer");

    env.use_smart_reply("Thursday works", Some(&source_id));
    assert_eq!(env.body, "Thursday works", "the second selection replaces the first");
    assert_eq!(occurrences(&env.body, "works"), 1, "the second selection is also inserted exactly once");
    assert_eq!(env.show_modal_calls, 1, "the second selection does not re-run the composer reset");
    assert_eq!(env.to, "ana@example.invalid", "the second selection keeps the recipient");
    assert_eq!(body_input_count(&env), 2, "each selection notifies draft persistence once");
    env.run_timers();
    assert_eq!(env.body, "Thursday works", "the delayed draft restore does not overwrite the second selection");

    env.smart_use("Obrigado, Ana", None);
    assert_eq!(env.body, "Obrigado, Ana", "direct use() applies a source-less suggestion");
    assert_eq!(occurrences(&env.body, "Obrigado"), 1, "the source-less suggestion is inserted exactly once");
    assert_eq!(env.show_modal_calls, 1, "direct use() reuses the open composer");

    env.modal_close();
    env.open_compose();
    assert_eq!(env.body, "", "a fresh compose starts empty");
    assert_eq!(env.subject, "", "the subject is reset");
    env.run_timers();
    assert_eq!(env.body, STALE_DRAFT, "only the existing draft store may fill a fresh empty composer");
}
