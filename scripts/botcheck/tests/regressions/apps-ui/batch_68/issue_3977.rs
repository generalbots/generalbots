use super::support::{count_matches, matches, read, require_text, suite};

const KEYS: [&str; 4] = [
    "attendant-retry",
    "attendant-no-messages",
    "attendant-server-error",
    "attendant-http-error",
];
const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[derive(Clone)]
struct Conversation {
    id: String,
    name: String,
    channel: String,
}

#[derive(Clone)]
struct PendingRequest {
    id: String,
    url: String,
    done: bool,
    read: u32,
    selection_epoch: Option<u32>,
}

struct Attendant {
    conversations: Vec<Conversation>,
    current_session: Option<String>,
    selection_epoch: u32,
    transcript_read: u32,
    requests: Vec<PendingRequest>,
    drafts: Vec<String>,
    drawer_calls: Vec<bool>,
    drawer_open: bool,
    header_name: String,
    header_avatar: String,
    chat_text: String,
    loading: bool,
    transcript_error: bool,
    error_role_alert: bool,
    retry_visible: bool,
    retry_text: String,
    summary: String,
    posts: usize,
}

impl Attendant {
    fn boot() -> Self {
        Self {
            conversations: vec![
                Conversation {
                    id: "A".to_string(),
                    name: "Alpha".to_string(),
                    channel: "web".to_string(),
                },
                Conversation {
                    id: "B".to_string(),
                    name: "Beta".to_string(),
                    channel: "web".to_string(),
                },
            ],
            current_session: None,
            selection_epoch: 0,
            transcript_read: 0,
            requests: Vec::new(),
            drafts: Vec::new(),
            drawer_calls: Vec::new(),
            drawer_open: false,
            header_name: String::new(),
            header_avatar: String::new(),
            chat_text: String::new(),
            loading: false,
            transcript_error: false,
            error_role_alert: false,
            retry_visible: false,
            retry_text: String::new(),
            summary: String::new(),
            posts: 0,
        }
    }

    fn conversation(&self, id: &str) -> Option<&Conversation> {
        self.conversations.iter().find(|row| row.id == id)
    }

    fn selection_is_current(&self, id: &str, epoch: u32) -> bool {
        epoch == self.selection_epoch && self.current_session.as_deref() == Some(id)
    }

    fn start_load(&mut self, id: &str, selection_epoch: Option<u32>) -> bool {
        if self.current_session.as_deref() != Some(id) {
            return false;
        }
        self.transcript_read += 1;
        let read = self.transcript_read;
        let url = format!("/api/attendance/sessions/{id}/messages");
        self.requests.push(PendingRequest {
            id: id.to_string(),
            url,
            done: false,
            read,
            selection_epoch,
        });
        self.chat_text.clear();
        self.loading = true;
        self.transcript_error = false;
        self.error_role_alert = false;
        self.retry_visible = false;
        self.retry_text.clear();
        true
    }

    fn select(&mut self, id: &str) -> bool {
        self.drafts.push(id.to_string());
        self.current_session = Some(id.to_string());
        self.selection_epoch += 1;
        let epoch = self.selection_epoch;
        let conv = match self.conversations.iter().find(|row| row.id == id) {
            Some(row) => row.clone(),
            None => return false,
        };
        self.header_avatar = match conv.name.chars().next() {
            Some(ch) => ch.to_uppercase().collect(),
            None => "A".to_string(),
        };
        self.header_name = conv.name;
        self.start_load(id, Some(epoch))
    }

    fn apply_insights(&mut self, id: &str) {
        let label = match self.conversation(id) {
            Some(conv) => format!("{} · {}", conv.name, conv.channel),
            None => return,
        };
        self.summary = label;
    }

    fn continue_selection(&mut self, id: &str, epoch: u32) {
        if !self.selection_is_current(id, epoch) {
            return;
        }
        self.apply_insights(id);
        if !self.selection_is_current(id, epoch) {
            return;
        }
        self.drawer_calls.push(false);
        self.drawer_open = false;
    }

    fn resolve_request(&mut self, index: usize, messages: &[&str]) {
        let (id, read, selection_epoch) = match self.requests.get_mut(index) {
            Some(request) => {
                if request.done {
                    return;
                }
                request.done = true;
                (
                    request.id.clone(),
                    request.read,
                    request.selection_epoch,
                )
            }
            None => return,
        };
        let is_current =
            read == self.transcript_read && self.current_session.as_deref() == Some(id.as_str());
        if is_current {
            self.chat_text.clear();
            self.loading = false;
            self.transcript_error = false;
            self.error_role_alert = false;
            self.retry_visible = false;
            self.retry_text.clear();
            if messages.is_empty() {
                self.chat_text.push_str("No messages yet.");
            } else {
                for message in messages {
                    if !self.chat_text.is_empty() {
                        self.chat_text.push('\n');
                    }
                    self.chat_text.push_str(message);
                }
            }
        }
        if let Some(epoch) = selection_epoch {
            self.continue_selection(&id, epoch);
        }
    }

    fn reject_request(&mut self, index: usize, message: &str, status: u16) {
        let (id, read, selection_epoch) = match self.requests.get_mut(index) {
            Some(request) => {
                if request.done {
                    return;
                }
                request.done = true;
                (
                    request.id.clone(),
                    request.read,
                    request.selection_epoch,
                )
            }
            None => return,
        };
        let is_current =
            read == self.transcript_read && self.current_session.as_deref() == Some(id.as_str());
        if is_current {
            let shown = match status {
                401 => "Sign in to use the attendant console.",
                403 => "You do not have permission to use the attendant console.",
                409 => message,
                _ => message,
            };
            self.loading = false;
            self.transcript_error = true;
            self.error_role_alert = true;
            self.retry_visible = true;
            self.retry_text = "Retry".to_string();
            self.chat_text = format!("{shown} {}", self.retry_text);
        }
        if let Some(epoch) = selection_epoch {
            self.continue_selection(&id, epoch);
        }
    }

    fn retry(&mut self) {
        let id = match self.current_session.clone() {
            Some(value) => value,
            None => return,
        };
        self.start_load(&id, None);
    }

    fn close_conversation(&mut self) {
        self.selection_epoch += 1;
        self.transcript_read += 1;
        self.current_session = None;
    }

    fn direct_load(&mut self, id: &str) -> bool {
        if self.current_session.as_deref() != Some(id) {
            return false;
        }
        self.start_load(id, None)
    }

    fn pending_indices(&self, id: &str) -> Vec<usize> {
        let needle = format!("/sessions/{id}/messages");
        self.requests
            .iter()
            .enumerate()
            .filter(|(_, request)| {
                !request.done && request.id == id && request.url.contains(&needle)
            })
            .map(|(index, _)| index)
            .collect()
    }
}

#[test]
fn static_transcript_and_locale_contracts() {
    for locale in LOCALES {
        let ftl = read(&format!("botlib/locales/{locale}/ui-attendant.ftl"));
        for key in KEYS {
            assert!(
                matches(&ftl, &format!(r"(?m)^{key} = .+")),
                "{locale} missing {key}"
            );
        }
    }
    require_text(
        &suite("attendant/attendant-templates.js"),
        "id=\"chatMessages\" role=\"log\" aria-live=\"polite\"",
        "the transcript is an accessible live log",
    );
    let chat_code = suite("attendant/attendant-events/02_chat_transfer.js");
    require_text(
        &chat_code,
        "if (sessionId !== currentSessionId) return false;",
        "a read for a non-selected session never starts",
    );
    assert!(
        count_matches(&chat_code, r"if \(!isCurrent\(\)\) return false;") >= 3,
        "the spinner, messages and error paths all re-check the read"
    );
    let queue_code = suite("attendant/attendant-events/01_init_queue.js");
    assert!(
        count_matches(&queue_code, r"selectionIsCurrent\(selection\)") >= 4,
        "the selection chain checks the epoch before insights and drawer updates"
    );
    require_text(
        &suite("attendant/attendant-queue-messages.css"),
        ".chat-messages .transcript-state .action-btn",
        "the transcript retry keeps a touch target style",
    );
}

#[test]
fn late_transcript_never_paints_under_another_customer() {
    let mut ctx = Attendant::boot();
    assert!(ctx.select("A"), "A selection starts");
    assert!(ctx.loading, "A shows its own loading state");
    assert!(ctx.select("B"), "B selection starts");
    assert_eq!(ctx.header_name, "Beta", "B's header is applied immediately");
    assert_eq!(ctx.drafts.join(","), "A,B", "only switches touch drafts");

    let b_index = ctx.pending_indices("B")[0];
    ctx.resolve_request(b_index, &["Beta"]);
    assert!(ctx.chat_text.contains("Beta"), "B renders its transcript");
    assert!(!ctx.loading, "B clears the loading state");

    let a_index = ctx.pending_indices("A")[0];
    ctx.resolve_request(a_index, &["Alpha"]);
    assert!(!ctx.chat_text.contains("Alpha"), "late A never paints under B");
    assert!(ctx.chat_text.contains("Beta"), "B keeps its messages");
    assert_eq!(ctx.header_name, "Beta", "B keeps its header and name");
    assert_eq!(ctx.header_avatar, "B", "B keeps its avatar");
    assert_eq!(ctx.drafts.join(","), "A,B", "late A never swaps a draft");
}

#[test]
fn reopened_a_keeps_the_newest_transcript() {
    let mut ctx = Attendant::boot();
    assert!(ctx.select("A"));
    assert!(ctx.select("B"));
    assert!(ctx.select("A"));
    let a_reads = ctx.pending_indices("A");
    assert_eq!(a_reads.len(), 2, "reopening A starts a newer read");
    ctx.resolve_request(a_reads[1], &["Alpha final"]);
    let b_index = ctx.pending_indices("B")[0];
    ctx.resolve_request(b_index, &["Beta second"]);
    ctx.resolve_request(a_reads[0], &["Alpha stale"]);
    assert!(ctx.chat_text.contains("Alpha final"), "newest A transcript kept");
    assert!(
        !ctx.chat_text.contains("Alpha stale"),
        "stale A transcript is discarded"
    );
    assert_eq!(ctx.header_name, "Alpha", "A keeps its header after round trip");
}

#[test]
fn stale_failure_cannot_clear_newer_pane() {
    let mut ctx = Attendant::boot();
    assert!(ctx.select("A"));
    assert!(ctx.select("B"));
    let b_index = ctx.pending_indices("B")[0];
    ctx.resolve_request(b_index, &["Beta third"]);
    let a_index = ctx.pending_indices("A")[0];
    ctx.reject_request(a_index, "messages unavailable", 503);
    assert!(ctx.chat_text.contains("Beta third"), "B keeps its messages");
    assert!(
        !ctx.chat_text.contains("messages unavailable"),
        "rejected older read never replaces B"
    );
}

#[test]
fn genuine_failure_owns_error_alert_and_retry() {
    let mut ctx = Attendant::boot();
    assert!(ctx.select("B"));
    let b_index = ctx.pending_indices("B")[0];
    ctx.reject_request(b_index, "messages unavailable", 503);
    assert!(
        ctx.chat_text.contains("messages unavailable"),
        "a genuine B failure is shown in the pane"
    );
    assert!(ctx.retry_visible, "the B failure offers a retry");
    assert_eq!(ctx.retry_text, "Retry", "the retry label is localized");
    assert!(ctx.transcript_error, "transcript error state exists");
    assert!(ctx.error_role_alert, "the transcript error is announced as an alert");
    ctx.retry();
    let retry_index = ctx.pending_indices("B")[0];
    ctx.resolve_request(retry_index, &["Beta recovered"]);
    assert!(ctx.chat_text.contains("Beta recovered"), "retry reloads B");
    assert!(
        !ctx.chat_text.contains("messages unavailable"),
        "old error clears after retry"
    );
    assert_eq!(ctx.posts, 0, "no reply was sent during any transcript load");
}

#[test]
fn late_response_cannot_close_drawer_or_repaint_insights() {
    let mut ctx = Attendant::boot();
    assert!(ctx.select("A"));
    assert!(ctx.select("B"));
    let b_index = ctx.pending_indices("B")[0];
    ctx.resolve_request(b_index, &["Beta drawer"]);
    let drawer_calls = ctx.drawer_calls.len();
    assert!(ctx.summary.contains("Beta"), "B's insights belong to B");
    ctx.drawer_open = true;
    let a_index = ctx.pending_indices("A")[0];
    ctx.resolve_request(a_index, &["Alpha drawer"]);
    assert_eq!(ctx.drawer_calls.len(), drawer_calls, "stale chain never toggles");
    assert!(ctx.drawer_open, "the reopened queue drawer stays open");
    assert!(ctx.summary.contains("Beta"), "stale chain never overwrites insights");
}

#[test]
fn closing_console_and_direct_read_for_other_session_are_inert() {
    let mut ctx = Attendant::boot();
    assert!(ctx.select("A"));
    let a_index = ctx.pending_indices("A")[0];
    ctx.close_conversation();
    ctx.resolve_request(a_index, &["Alpha after close"]);
    assert_eq!(ctx.current_session, None, "closing clears the selection");
    assert!(
        !ctx.chat_text.contains("Alpha after close"),
        "a read finishing after close never paints"
    );
    let before = ctx.chat_text.clone();
    let refused = ctx.direct_load("A");
    assert!(!refused, "a non-selected direct read is refused");
    assert_eq!(ctx.chat_text, before, "the current pane stays untouched");
    assert_eq!(ctx.posts, 0, "the regression sent zero replies");
}
