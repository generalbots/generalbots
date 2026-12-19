use super::support::{read, require_locale_key, require_text, suite};

#[derive(Clone, Debug)]
struct ThreadMsg {
    id: String,
    from: String,
    subject: String,
    open: bool,
    active: bool,
}

struct MailThread {
    msgs: Vec<ThreadMsg>,
    compose_opened: bool,
    compose_to: String,
    compose_subject: String,
    compose_in_reply_to: String,
    chip: Option<String>,
    facts: String,
    announced: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DraftResult {
    opened: bool,
    to: String,
    subject: String,
    thread: String,
    chip_present: bool,
    facts: String,
}

impl MailThread {
    fn build() -> Self {
        Self {
            msgs: vec![
                ThreadMsg {
                    id: "msg1".to_string(),
                    from: "ana@example.test".to_string(),
                    subject: "Re: Beta".to_string(),
                    open: false,
                    active: false,
                },
                ThreadMsg {
                    id: "msg2".to_string(),
                    from: "bia@example.test".to_string(),
                    subject: "Re: Beta".to_string(),
                    open: true,
                    active: true,
                },
            ],
            compose_opened: false,
            compose_to: String::new(),
            compose_subject: String::new(),
            compose_in_reply_to: String::new(),
            chip: None,
            facts: String::new(),
            announced: Vec::new(),
        }
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.msgs.iter().position(|message| message.id == id)
    }

    fn selected_index(&self) -> Option<usize> {
        self.msgs.iter().position(|message| message.active)
    }

    fn active_id(&self) -> Option<&str> {
        self.selected_index()
            .map(|index| self.msgs[index].id.as_str())
    }

    fn reply_action_id(&self) -> Option<&str> {
        self.selected_index()
            .map(|index| self.msgs[index].id.as_str())
    }

    fn newest_open(&self, skip: Option<&str>) -> Option<usize> {
        for (index, message) in self.msgs.iter().enumerate().rev() {
            if message.open && skip != Some(message.id.as_str()) {
                return Some(index);
            }
        }
        None
    }

    fn remember(&mut self, chosen: Option<usize>) {
        for (index, message) in self.msgs.iter_mut().enumerate() {
            message.active = Some(index) == chosen;
        }
    }

    fn set_target(&mut self, chosen: Option<usize>) {
        let open = chosen.filter(|index| self.msgs[*index].open);
        self.remember(open);
    }

    fn reveal(&mut self, id: &str) {
        if let Some(index) = self.index_of(id) {
            self.msgs[index].open = true;
            self.set_target(Some(index));
        }
    }

    fn hide(&mut self, id: &str) {
        let index = match self.index_of(id) {
            Some(index) => index,
            None => return,
        };
        self.msgs[index].open = false;
        if self.selected_index() == Some(index) {
            let next = self.newest_open(Some(id));
            self.set_target(next);
        }
    }

    fn collapse_all(&mut self) {
        let last = self.msgs.len().saturating_sub(1);
        for (index, message) in self.msgs.iter_mut().enumerate() {
            message.open = index == last;
        }
        if !self.msgs.is_empty() {
            self.set_target(Some(last));
        }
    }

    fn expand_all(&mut self) {
        let before = self.selected_index();
        for message in &mut self.msgs {
            message.open = true;
        }
        let chosen = before.or_else(|| self.newest_open(None));
        self.set_target(chosen);
    }

    fn click_header(&mut self, id: &str) {
        let index = match self.index_of(id) {
            Some(index) => index,
            None => return,
        };
        if self.msgs[index].open {
            if self.selected_index() == Some(index) {
                let next = self.newest_open(Some(id));
                self.remember(next);
            }
            return;
        }
        self.remember(Some(index));
    }

    fn draft(&mut self) -> DraftResult {
        self.compose_opened = false;
        self.compose_to.clear();
        self.compose_subject.clear();
        self.compose_in_reply_to.clear();
        self.chip = None;
        self.facts.clear();
        let selected = match self.selected_index() {
            Some(index) => index,
            None => {
                self.announced
                    .push("Choose a message to reply to.".to_string());
                return DraftResult {
                    opened: false,
                    to: String::new(),
                    subject: String::new(),
                    thread: String::new(),
                    chip_present: false,
                    facts: String::new(),
                };
            }
        };
        let id = self.msgs[selected].id.clone();
        let from = self.msgs[selected].from.clone();
        let subject = self.msgs[selected].subject.clone();
        self.compose_opened = true;
        self.compose_to = from.clone();
        self.compose_subject = subject.clone();
        self.compose_in_reply_to = id.clone();
        self.chip = Some(from.clone());
        self.facts = format!("<{from}> {subject}");
        DraftResult {
            opened: true,
            to: from,
            subject,
            thread: id,
            chip_present: self.chip.is_some(),
            facts: self.facts.clone(),
        }
    }

    fn open_newest(&self) -> bool {
        self.msgs.last().map(|message| message.open).unwrap_or(false)
    }

    fn open_state(&self, id: &str) -> bool {
        self.index_of(id)
            .map(|index| self.msgs[index].open)
            .unwrap_or(false)
    }
}

#[test]
fn mail_thread_selection_static_contract_and_locales() {
    let reply = read("botui/ui/suite/mail/modules/05b_mail_reply.js");
    let reader = read("botui/ui/suite/mail/modules/11_mail_reader.js");
    let html = suite("mail/mail.html");

    require_text(&reply, "data-mail-collapse", "thread selection owns Collapse all");
    assert!(!reader.contains("markActiveMessage"), "click-only active class is gone");
    assert!(
        !reader.contains(".thread-reply-primary"),
        "reader no longer falls back to newest reply"
    );
    require_text(
        &reader,
        "mail-reply-target-required",
        "reply without an expanded message is refused",
    );
    let reply_at = html
        .find("05b_mail_reply.js")
        .unwrap_or_else(|| { assert!(false, "mail page loads the reply module"); unreachable!() });
    let reader_at = html
        .find("11_mail_reader.js")
        .unwrap_or_else(|| { assert!(false, "mail page loads the reader"); unreachable!() });
    assert!(reply_at < reader_at, "selection module loads before the reader");
    require_locale_key("botlib/locales/{locale}/email.ftl", "mail-reply-target-required");
}

#[test]
fn newest_expanded_message_is_the_initial_reply_target() {
    let mut env = MailThread::build();
    assert!(!env.open_state("msg1"), "older message starts collapsed");
    assert!(env.open_state("msg2"), "newest message starts expanded");
    assert_eq!(env.active_id(), Some("msg2"));
    assert_eq!(env.reply_action_id(), Some("msg2"));

    let draft = env.draft();
    assert!(draft.opened, "drafting opens the composer");
    assert!(env.compose_opened);
    assert_eq!(env.compose_to, "bia@example.test");
    assert_eq!(env.compose_subject, "Re: Beta");
    assert_eq!(env.compose_in_reply_to, "msg2");
    assert_eq!(draft.to, "bia@example.test", "recipient is the newest sender");
    assert_eq!(draft.thread, "msg2", "In-Reply-To is the newest message");
    assert_eq!(draft.subject, "Re: Beta", "subject comes from the selected message");
    assert!(draft.chip_present);
    assert!(draft.facts.contains("bia@example.test"));
}

#[test]
fn collapse_all_selects_newest_and_never_keeps_the_older_sender() {
    let mut env = MailThread::build();
    env.reveal("msg1");
    assert_eq!(env.active_id(), Some("msg1"), "expanding older makes it the target");
    env.collapse_all();
    assert!(!env.open_state("msg1"), "Collapse all closes the older message");
    assert!(env.open_state("msg2"), "Collapse all keeps only the newest open");
    assert_eq!(env.active_id(), Some("msg2"), "Collapse all selects the newest expanded");
    let draft = env.draft();
    assert_eq!(draft.to, "bia@example.test");
    assert_eq!(draft.thread, "msg2");
    assert!(!draft.facts.contains("ana@example.test"));
}

#[test]
fn expanding_or_clicking_header_after_collapse_targets_the_older_message() {
    let mut env = MailThread::build();
    env.reveal("msg1");
    env.collapse_all();
    env.click_header("msg1");
    assert_eq!(env.active_id(), Some("msg1"), "a header click selects the opened message");
    env.reveal("msg1");
    assert_eq!(env.reply_action_id(), Some("msg1"));
    let draft = env.draft();
    assert_eq!(draft.to, "ana@example.test");
    assert_eq!(draft.thread, "msg1");
    assert!(draft.facts.contains("ana@example.test"));
}

#[test]
fn closing_the_last_message_clears_target_and_explains_the_refusal() {
    let mut env = MailThread::build();
    env.collapse_all();
    env.hide("msg2");
    assert_eq!(env.active_id(), None, "closing the last message clears the target");
    assert_eq!(env.reply_action_id(), None, "keyboard reply has no stale target");
    let draft = env.draft();
    assert!(!draft.opened, "no composer opens without a target");
    assert!(!draft.chip_present, "no reply chip is built without a target");
    assert_eq!(env.announced, vec!["Choose a message to reply to.".to_string()]);
}

#[test]
fn repeated_cycles_always_agree_with_the_open_message() {
    let mut env = MailThread::build();
    for next in ["msg1", "msg2", "msg1", "msg2"] {
        env.reveal(next);
        assert_eq!(env.active_id(), Some(next), "revealed message is the target");
        env.collapse_all();
        assert_eq!(env.active_id(), Some("msg2"), "Collapse all returns to newest");
        assert!(!env.open_state("msg1"), "no older message stays open");
    }
    assert!(env.open_newest(), "newest message stays expanded");
}

#[test]
fn expand_all_keeps_existing_target_or_selects_newest() {
    let mut env = MailThread::build();
    env.reveal("msg1");
    env.expand_all();
    assert!(env.open_state("msg1"), "Expand all opens the older message");
    assert_eq!(env.active_id(), Some("msg1"), "does not retarget existing selection");

    let mut fresh = MailThread::build();
    fresh.collapse_all();
    fresh.hide("msg2");
    assert_eq!(fresh.active_id(), None);
    fresh.expand_all();
    assert_eq!(
        fresh.active_id(),
        Some("msg2"),
        "Expand all without a target selects the newest message"
    );
}
