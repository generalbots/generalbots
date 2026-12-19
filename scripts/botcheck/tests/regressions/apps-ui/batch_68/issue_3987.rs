use super::support::{read, require_absent, require_match, require_text};
use std::collections::BTreeMap;

const DRAFT_PREFIX: &str = "gb-chat-draft:";
const SAVE_DELAY: i64 = 200;
const RESTORE_DELAY: i64 = 180;
const DRAFTS: &str = "botui/ui/suite/chat/chat-ask-drafts.js";
const CHAT_HTML: &str = "botui/ui/suite/partials/chat.html";
const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimerKind {
    Save,
    Restore,
}

#[derive(Clone)]
struct Timer {
    id: u64,
    at: i64,
    order: u64,
    kind: TimerKind,
    key: String,
    generation: u64,
    keep_focus: bool,
}

struct ChatDrafts {
    now: i64,
    timer_seq: u64,
    timers: Vec<Timer>,
    storage: BTreeMap<String, String>,
    chat_session: String,
    chat_bot: String,
    key: String,
    bootstrapped: bool,
    timer: Option<u64>,
    restore_timer: Option<u64>,
    gen: u64,
    shown: bool,
    restoring: bool,
    input_value: String,
    active_input: bool,
    live_text: String,
    sidebar: Vec<(String, String)>,
}

impl ChatDrafts {
    fn make_env(seed: &[(&str, &str)], items: &[(&str, &str)]) -> Self {
        let mut storage = BTreeMap::new();
        for (id, value) in seed {
            storage.insert(format!("{DRAFT_PREFIX}{id}"), (*value).to_string());
        }
        let mut env = Self {
            now: 0,
            timer_seq: 0,
            timers: Vec::new(),
            storage,
            chat_session: "A".to_string(),
            chat_bot: "default".to_string(),
            key: String::new(),
            bootstrapped: false,
            timer: None,
            restore_timer: None,
            gen: 0,
            shown: false,
            restoring: false,
            input_value: String::new(),
            active_input: true,
            live_text: String::new(),
            sidebar: items
                .iter()
                .map(|(id, title)| ((*id).to_string(), (*title).to_string()))
                .collect(),
        };
        env.boot();
        env
    }
    fn boot(&mut self) {
        if self.key.is_empty() {
            self.key = self.session_key();
        }
        self.bootstrapped = true;
        let key = self.key.clone();
        self.restore_key(&key, None);
    }
    fn session_key(&self) -> String {
        if !self.chat_session.is_empty() {
            self.chat_session.clone()
        } else {
            format!("bot:{}", self.chat_bot)
        }
    }
    fn draft_key(&self, key: &str) -> String {
        let target = if !key.is_empty() {
            key.to_string()
        } else if !self.key.is_empty() {
            self.key.clone()
        } else {
            self.session_key()
        };
        format!("{DRAFT_PREFIX}{target}")
    }
    fn read_storage(&self, key: &str) -> String {
        match self.storage.get(key) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }
    fn save(&mut self, key: &str) {
        if !self.bootstrapped {
            return;
        }
        let target = self.draft_key(key);
        if !self.input_value.trim().is_empty() {
            let value = self.input_value.clone();
            self.storage.insert(target, value);
        } else {
            self.storage.remove(&target);
        }
    }
    fn draft(&self, id: &str) -> Option<String> {
        match self.storage.get(&format!("{DRAFT_PREFIX}{id}")) {
            Some(value) => Some(value.clone()),
            None => None,
        }
    }
    fn set_timer(
        &mut self,
        kind: TimerKind,
        delay: i64,
        key: &str,
        generation: u64,
        keep_focus: bool,
    ) -> u64 {
        self.timer_seq += 1;
        let id = self.timer_seq;
        let timer = Timer {
            id,
            at: self.now + delay,
            order: id,
            kind,
            key: key.to_string(),
            generation,
            keep_focus,
        };
        self.timers.push(timer);
        id
    }
    fn clear_timer(&mut self, id: u64) {
        self.timers.retain(|timer| timer.id != id);
    }
    fn dispatch_input_event(&mut self) {
        if self.restoring {
            return;
        }
        self.shown = true;
        let key = if self.key.is_empty() {
            self.session_key()
        } else {
            self.key.clone()
        };
        if let Some(id) = self.timer.take() {
            self.clear_timer(id);
        }
        let id = self.set_timer(TimerKind::Save, SAVE_DELAY, &key, 0, false);
        self.timer = Some(id);
    }
    fn type_text(&mut self, value: &str) {
        self.input_value = value.to_string();
        self.dispatch_input_event();
    }
    fn composer_owned(&self) -> bool {
        self.shown || !self.input_value.trim().is_empty()
    }
    fn blur(&mut self) {
        if self.composer_owned() {
            let key = self.key.clone();
            self.save(&key);
        }
    }
    fn restore_key(&mut self, key: &str, generation: Option<u64>) {
        if let Some(gen) = generation {
            if gen != self.gen || key != self.key {
                return;
            }
        }
        let value = self.read_storage(&self.draft_key(key));
        if self.shown || !self.input_value.trim().is_empty() {
            self.shown = true;
            return;
        }
        if value.is_empty() {
            self.shown = true;
            return;
        }
        self.restoring = true;
        self.input_value = value;
        self.dispatch_input_event();
        self.restoring = false;
        self.shown = true;
    }
    fn conversation_title(&self, key: &str) -> String {
        for (id, title) in &self.sidebar {
            if id == key {
                let trimmed = title.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
        }
        "Untitled conversation".to_string()
    }
    fn announce_active(&mut self, key: &str) {
        let title = self.conversation_title(key);
        self.live_text = format!("Active conversation: {title}");
    }
    fn focus_if_retained(&mut self, keep_focus: bool) {
        if keep_focus {
            self.active_input = true;
        }
    }
    fn on_maybe_changed(&mut self) {
        let key = self.session_key();
        if self.key.is_empty() {
            self.key = key.clone();
            self.bootstrapped = true;
            self.restore_key(&key, None);
            return;
        }
        if key == self.key {
            return;
        }
        if let Some(id) = self.timer.take() {
            self.clear_timer(id);
        }
        if let Some(id) = self.restore_timer.take() {
            self.clear_timer(id);
        }
        let keep_focus = self.active_input;
        if self.composer_owned() {
            let old = self.key.clone();
            self.save(&old);
        }
        self.key = key.clone();
        self.gen += 1;
        self.shown = false;
        self.input_value.clear();
        let generation = self.gen;
        let id = self.set_timer(
            TimerKind::Restore,
            RESTORE_DELAY,
            &key,
            generation,
            keep_focus,
        );
        self.restore_timer = Some(id);
    }
    fn switch_to(&mut self, session_id: &str) {
        self.chat_session = session_id.to_string();
        self.on_maybe_changed();
    }
    fn run_timer(&mut self, timer: Timer) {
        match timer.kind {
            TimerKind::Save => {
                if self.timer == Some(timer.id) {
                    self.timer = None;
                }
                if timer.key != self.key || !self.shown {
                    return;
                }
                let key = timer.key.clone();
                self.save(&key);
            }
            TimerKind::Restore => {
                if self.restore_timer == Some(timer.id) {
                    self.restore_timer = None;
                }
                if timer.generation != self.gen || timer.key != self.key {
                    return;
                }
                let key = timer.key.clone();
                self.restore_key(&key, Some(timer.generation));
                self.focus_if_retained(timer.keep_focus);
                self.announce_active(&key);
            }
        }
    }
    fn advance(&mut self, ms: i64) {
        let target = self.now + ms;
        loop {
            let mut choice: Option<usize> = None;
            for (index, timer) in self.timers.iter().enumerate() {
                if timer.at > target {
                    continue;
                }
                match choice {
                    None => choice = Some(index),
                    Some(best) => {
                        let current = &self.timers[best];
                        if timer.at < current.at
                            || (timer.at == current.at && timer.order < current.order)
                        {
                            choice = Some(index);
                        }
                    }
                }
            }
            let index = match choice {
                Some(value) => value,
                None => break,
            };
            let timer = self.timers.remove(index);
            self.now = timer.at;
            self.run_timer(timer);
        }
        self.now = target;
    }
}
#[test]
fn debounce_left_by_departing_thread_never_erases_target() {
    for delay in [20_i64, 120, 199, 250] {
        let mut env = ChatDrafts::make_env(&[("B", "Beta")], &[]);
        assert_eq!(env.draft("A"), None, "{delay}ms: A starts without draft");
        env.type_text("Alpha");
        env.advance(delay);
        assert_eq!(env.input_value, "Alpha", "{delay}ms: A shows Alpha before switch");
        env.switch_to("B");
        env.advance(400);
        assert_eq!(env.input_value, "Beta", "{delay}ms: B restores its saved draft");
        assert_eq!(env.draft("A"), Some("Alpha".to_string()), "{delay}ms: A keeps Alpha");
        assert_eq!(env.draft("B"), Some("Beta".to_string()), "{delay}ms: B keeps Beta");
        env.switch_to("A");
        env.advance(400);
        assert_eq!(env.input_value, "Alpha", "{delay}ms: returning to A restores Alpha");
        assert_eq!(env.draft("B"), Some("Beta".to_string()), "{delay}ms: B survives return");
    }
}
#[test]
fn rapid_switch_and_typing_during_restore() {
    let mut env = ChatDrafts::make_env(&[("A", "Alpha"), ("B", "Beta"), ("C", "Gamma")], &[]);
    env.switch_to("B");
    env.advance(50);
    env.switch_to("C");
    env.advance(50);
    env.type_text("Edited in C");
    env.advance(100);
    assert_eq!(env.input_value, "Edited in C", "typing during restore is kept");
    env.advance(200);
    assert_eq!(env.input_value, "Edited in C", "stale timer does not replace text");
    assert_eq!(env.draft("C"), Some("Edited in C".to_string()), "C saves deliberate edit");
    assert_eq!(env.draft("B"), Some("Beta".to_string()), "skipped restore never blanked B");
    assert_eq!(env.draft("A"), Some("Alpha".to_string()), "A untouched by rapid switch");
    env.switch_to("B");
    env.advance(400);
    assert_eq!(env.input_value, "Beta", "B still restores after burst");
    env.switch_to("A");
    env.advance(400);
    assert_eq!(env.input_value, "Alpha", "A still restores after burst");
}
#[test]
fn clearing_one_draft_stays_local() {
    let mut env = ChatDrafts::make_env(
        &[("A", "Alpha"), ("B", "Beta")],
        &[("B", "Beta plan")],
    );
    env.switch_to("B");
    env.advance(400);
    assert_eq!(env.input_value, "Beta", "B opens with Beta");
    assert_eq!(
        env.live_text, "Active conversation: Beta plan",
        "active conversation is announced"
    );
    assert!(env.active_input, "focus stays in composer");
    env.type_text("");
    env.advance(250);
    assert_eq!(env.draft("B"), None, "deliberate clear removes only B");
    env.switch_to("A");
    env.advance(400);
    assert_eq!(env.input_value, "Alpha", "A reopens with Alpha");
    assert_eq!(env.draft("A"), Some("Alpha".to_string()), "A not cleared with B");
    assert!(env.active_input, "focus retained when A reopens");
    env.switch_to("B");
    env.advance(400);
    assert_eq!(env.input_value, "", "B reopens empty");
    assert_eq!(env.draft("B"), None, "B stays empty");
    assert_eq!(env.draft("A"), Some("Alpha".to_string()), "A survives B empty reopen");
}
#[test]
fn destination_edits_beat_the_restore() {
    let mut blurred = ChatDrafts::make_env(&[("B", "Beta")], &[]);
    blurred.switch_to("B");
    blurred.advance(60);
    blurred.blur();
    blurred.advance(400);
    assert_eq!(blurred.input_value, "Beta", "blur during restore keeps Beta");
    assert_eq!(blurred.draft("B"), Some("Beta".to_string()), "blur never deletes Beta");

    let mut emptied = ChatDrafts::make_env(&[("B", "Beta")], &[]);
    emptied.switch_to("B");
    emptied.advance(60);
    emptied.type_text("");
    emptied.advance(400);
    assert_eq!(emptied.input_value, "", "clearing during restore stays empty");
    assert_eq!(emptied.draft("B"), None, "clearing during restore removes B");
}
#[test]
fn static_wiring_and_catalog_contract() {
    let html = read(CHAT_HTML);
    require_match(&html, r"chat-ask-drafts\.js\?v=\d+", "chat.html loads draft module");
    let drafts = read(DRAFTS);
    for needle in [
        "gbChatDraftLive",
        "region.className = \"sr-only\"",
        "setAttribute(\"role\", \"status\")",
        "setAttribute(\"aria-live\", \"polite\")",
        "clearTimeout(STATE.timer)",
        "clearTimeout(STATE.restoreTimer)",
        "generation !== STATE.gen",
        "composerOwned",
    ] {
        require_text(&drafts, needle, "draft module contract");
    }
    require_absent(&drafts, r"sendMessage\s*\(", "draft module never sends");
    require_absent(&drafts, r"\bfetch\s*\(", "draft module never calls network");
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-chat.ftl"));
        assert!(
            catalog.contains("chat-conversation-active ="),
            "{locale} carries chat-conversation-active"
        );
    }
}
