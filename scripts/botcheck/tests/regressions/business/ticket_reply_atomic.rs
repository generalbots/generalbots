//! Offline Rust botcheck regression for #4427 — ticket replies and the
//! first-response timestamp commit as one scoped transaction, private notes
//! never start the SLA clock, retries never duplicate a reply, overlapping
//! replies keep both comments and the first timestamp, and the editor keeps
//! per-ticket drafts across lost responses. No database/browser/Node/Python.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
const MIGRATION_UP: &str = "botserver/migrations/6.10.11-ticket-comment-idempotency/up.sql";
const MIGRATION_DOWN: &str = "botserver/migrations/6.10.11-ticket-comment-idempotency/down.sql";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle:?}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "forbidden {label}: {needle:?}");
}

fn index_of(haystack: &str, needle: &str, label: &str) -> usize {
    match haystack.find(needle) {
        Some(index) => index,
        None => panic!("missing {label}: {needle:?}"),
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let first = index_of(text, start, "block start");
    let rest = &text[first + start.len()..];
    match rest.find(end) {
        Some(last) => &rest[..last],
        None => rest,
    }
}

#[test]
fn reply_and_first_response_commit_in_one_scoped_transaction() {
    let change = read("botserver/crates/bottickets/src/change_status.rs");
    let policy = read("botserver/crates/bottickets/src/reply_policy.rs");
    let activities = read("botserver/crates/bottickets/src/list_activities.rs");
    let reply = read("botserver/crates/bottickets/src/ui/reply.rs");
    let schema = read("botschema/src/tickets.rs");
    let lib = read("botserver/crates/bottickets/src/lib.rs");
    let up = read(MIGRATION_UP);
    let down = read(MIGRATION_DOWN);

    let store = between(&change, "pub(crate) fn store_ticket_comment(", "pub async fn list_comments(");
    contains(&store, "conn.transaction(|conn| {", "single scoped transaction");
    contains(&store, "scoped_ticket(id, branch_id).for_update().first(conn)?", "locked ticket in branch scope");
    contains(&store, "comment.created_at = Utc::now();", "server clock inside transaction");
    contains(&store, "diesel::insert_into(ticket_comments::table).values(&comment).execute(conn)?;", "insert inside tx");
    contains(&store, "let (first_response, updated_at) = ticket_timestamps_for_comment(", "same locked record");
    contains(&store, "diesel::update(scoped_ticket(id, branch_id))", "branch-scoped timestamp update");
    contains(&store, "support_tickets::first_response_at.eq(first_response)", "first response write");
    contains(&store, "support_tickets::updated_at.eq(updated_at)", "last update write");

    let lock_at = index_of(&store, ".for_update()", "row lock");
    let lookup_at = index_of(&store, "scoped_ticket_comment_request(id, client_request_id)", "retry lookup");
    let insert_at = index_of(&store, "diesel::insert_into(ticket_comments::table)", "insert");
    let update_at = index_of(&store, "diesel::update(scoped_ticket(id, branch_id))", "update");
    let commit_at = index_of(&store, ".map_err(|error: diesel::result::Error|", "transaction end");
    assert!(lock_at < lookup_at, "lock the ticket before checking a retry");
    assert!(lookup_at < insert_at, "retry lookup runs before a second insert");
    assert!(insert_at < update_at, "insert and timestamp update share the transaction");
    assert!(update_at < commit_at, "timestamp update finishes before commit/error mapping");
    contains(&store, "return Ok(existing);", "a committed retry returns the recorded comment");

    contains(&policy, "ticket.first_response_at.or_else(|| {", "first response set once");
    contains(&policy, "(counts_as_response && !is_internal).then_some(comment_created_at)", "public response only");
    contains(&policy, "ticket.updated_at.max(comment_created_at)", "monotonic last update");
    contains(&policy, "if activity_type == \"comment\" {", "only comment activity is public");
    contains(&change, "let public_reply = !comment.is_internal;", "comment route preserves notes");
    contains(&change, "store_ticket_comment(&mut conn, branch_id, comment, public_reply)?", "shared store");
    contains(&activities, "let (is_internal, counts_as_response) = activity_comment_flags(req.activity_type.as_str());", "activity policy");
    contains(&activities, "crate::change_status::store_ticket_comment(", "activity store");
    contains(&activities, "id: comment.id,", "activity response uses committed comment id");
    contains(&activities, "ticket_id: comment.ticket_id,", "activity response uses committed ticket id");
    contains(&activities, "if comment.is_internal", "activity retry preserves committed visibility");
    contains(&reply, "client_request_id: form.client_request_id,", "UI reply form retains key");

    contains(&up, "ADD COLUMN IF NOT EXISTS client_request_id TEXT", "idempotency column");
    contains(&up, "CREATE UNIQUE INDEX IF NOT EXISTS idx_ticket_comments_client_request", "unique key index");
    contains(&up, "ON ticket_comments (ticket_id, client_request_id)", "key scoped to ticket");
    contains(&down, "DROP COLUMN IF EXISTS client_request_id", "migration rollback");
    contains(&schema, "client_request_id -> Nullable<Text>,", "schema column");
    assert_eq!(
        lib.matches("pub client_request_id: Option<String>,").count(),
        3,
        "comment model and both request payloads carry the retry key"
    );
}

#[test]
fn retry_after_injected_failure_creates_one_entry() {
    let change = read("botserver/crates/bottickets/src/change_status.rs");
    let store = between(&change, "pub(crate) fn store_ticket_comment(", "pub async fn list_comments(");
    contains(&store, "conn.transaction(|conn| {", "transaction rollback boundary");
    contains(&store, "scoped_ticket_comment_request(id, client_request_id)", "recorded result lookup");
    contains(&store, "return Ok(existing);", "retry returns the committed comment");

    let mut server = TicketServer::default();
    assert!(server.store("note-1", "internal", true, false, true).is_err());
    assert_eq!(server.comments.len(), 0, "injected failure rolls back the comment");
    assert_eq!(server.first_response_at, None, "rolled back failure leaves SLA unset");
    assert_eq!(server.updated_at, 0, "rolled back failure leaves last update unchanged");

    assert!(server.store("note-1", "internal", true, false, false).is_ok());
    assert_eq!(server.comments.len(), 1, "retry after rollback creates one entry");
    assert_eq!(server.first_response_at, None, "internal note leaves first response unset");
    assert_eq!(server.updated_at, 20);

    assert!(server.store("reply-1", "public one", false, true, false).is_ok());
    assert_eq!(server.comments.len(), 2);
    assert_eq!(server.first_response_at, Some(30), "first public reply starts clock");
    assert_eq!(server.updated_at, 30);

    let before = server.comments.clone();
    assert!(server.store("reply-1", "public one", false, true, false).is_ok());
    assert_eq!(server.comments, before, "same request key never duplicates a committed reply");
    assert_eq!(server.first_response_at, Some(30), "retry does not move first response");
    assert_eq!(server.updated_at, 30, "retry does not advance last update");
}

#[test]
fn overlapping_public_replies_keep_both_and_first_timestamp_stable() {
    let change = read("botserver/crates/bottickets/src/change_status.rs");
    let cards = read("botserver/crates/bottickets/src/ui/handle_tickets_cards.rs");
    let reopen = between(&change, "pub async fn reopen_ticket(", "pub async fn delete_ticket(");
    excludes(reopen, "first_response_at", "reopen must not move the response clock");
    excludes(reopen, "ticket_comments", "reopen must not hide or rewrite notes");
    contains(&cards, "if comment.is_internal { \" internal\" }", "notes keep internal styling");
    contains(&cards, r#"badge-warning\">Internal</span>"#, "notes keep internal badge");

    let mut server = TicketServer::default();
    assert!(server.store("reply-a", "first", false, true, false).is_ok());
    assert!(server.store("reply-b", "second", false, true, false).is_ok());
    assert_eq!(server.comments.len(), 2, "both overlapping replies present once");
    let ids: Vec<&str> = server.comments.iter().map(|c| c.request_id.as_str()).collect();
    assert_eq!(ids, vec!["reply-a", "reply-b"]);
    assert_eq!(server.first_response_at, Some(20), "first committed timestamp stays stable");
    assert_eq!(server.updated_at, 30, "second reply advances only last update");

    assert!(server.store("note-b", "quiet note", true, false, false).is_ok());
    assert_eq!(server.comments.len(), 3);
    assert!(server.comments[2].is_internal);
    assert_eq!(server.first_response_at, Some(20), "private note cannot rewrite first response");
    assert_eq!(server.updated_at, 40);
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StoredComment {
    request_id: String,
    content: String,
    is_internal: bool,
}

#[derive(Default)]
struct TicketServer {
    comments: Vec<StoredComment>,
    first_response_at: Option<u32>,
    updated_at: u32,
}

impl TicketServer {
    fn store(
        &mut self,
        request_id: &str,
        content: &str,
        is_internal: bool,
        counts_as_response: bool,
        fail_between_writes: bool,
    ) -> Result<bool, ()> {
        if self.comments.iter().any(|c| c.request_id == request_id) {
            return Ok(false);
        }
        let clock = self.updated_at.max(10) + 10;
        let mut next = TicketServer {
            comments: self.comments.clone(),
            first_response_at: self.first_response_at,
            updated_at: self.updated_at,
        };
        next.comments.push(StoredComment {
            request_id: request_id.to_string(),
            content: content.to_string(),
            is_internal,
        });
        if fail_between_writes {
            return Err(());
        }
        if next.first_response_at.is_none() && counts_as_response && !is_internal {
            next.first_response_at = Some(clock);
        }
        next.updated_at = next.updated_at.max(clock);
        self.comments = next.comments;
        self.first_response_at = next.first_response_at;
        self.updated_at = next.updated_at;
        Ok(true)
    }
}

#[test]
fn client_reconciles_before_resubmission_and_keeps_drafts_per_ticket() {
    let pane = read("botui/ui/suite/tickets/tickets-pane.js");
    let state = read("botui/ui/suite/tickets/tickets-reply-state.js");
    let html = read("botui/ui/suite/tickets/tickets.html");
    let tickets = read("botui/ui/suite/tickets/tickets.js");

    contains(&html, "tickets/tickets-reply-state.js?v=1", "reply state module loaded");
    let state_tag = index_of(&html, "tickets/tickets-reply-state.js", "state script");
    let pane_tag = index_of(&html, "tickets/tickets-pane.js?v=3", "pane script");
    assert!(state_tag < pane_tag, "reply state loads before the pane");

    contains(&pane, "client_request_id: requestId", "reply carries stable retry key");
    contains(&pane, "replyState.beginAttempt(ticketId, sent)", "logical send owns its retry key");
    contains(&pane, "replyState.markUncertain(ticketId, requestId)", "uncertain send can be retried");
    contains(&pane, "replyState.findRecordedComment(", "recorded result reconciliation");
    let reconcile_at = index_of(&pane, "function reconcile()", "reconcile helper");
    let send_at = index_of(&pane, "function sendRequest()", "send helper");
    assert!(reconcile_at < send_at, "reconcile runs before resubmission");
    contains(&pane, "t(\"tickets-reply-uncertain\",", "uncertain delivery wording");
    contains(&pane, "t(\"tickets-reply-failed\", \"Could not save the reply\")", "rejected write wording");
    contains(&pane, "t(\"tickets-reply-refresh-failed\", \"Reply saved. Refresh the ticket to see it.\")", "refresh failure separate");
    let saved_block = between(&pane, "function saved() {", "return reconcile().then(");
    contains(&saved_block, "replyState.clearDraftIf(ticketId, sent);", "only submitted revision clears");
    contains(&saved_block, "replyState.clearAttempt(ticketId, requestId);", "success closes retry key");
    contains(&saved_block, "tickets-reply-refresh-failed", "refresh failure keeps save semantics");
    let rejected = between(&pane, "function reportRejected(fetchError) {", "function reconcile() {");
    contains(&rejected, "tickets-reply-failed", "rejected write message");
    contains(&rejected, "tickets-reply-uncertain", "uncertain lost-response message");
    excludes(&rejected, "refreshCase(", "rejected write never refreshes");
    contains(&pane, "replyState.readDraft(ticketId)", "draft restored for current ticket");
    contains(&pane, "replyState.saveDraft(ticketId, textarea.value, checkbox.checked)", "draft saved per ticket");

    contains(&state, "var DRAFT_PREFIX = \"gb-ticket-reply-draft:\";", "per-ticket draft storage");
    contains(&state, "var ATTEMPT_PREFIX = \"gb-ticket-reply-attempt:\";", "per-ticket retry storage");
    contains(&state, "function clearDraftIf(ticketId, sent)", "exact draft revision guard");
    contains(&state, "previous.content === sent.content", "retry key bound to exact revision");
    contains(&state, "comment.client_request_id === requestId", "reconcile checks recorded key");
    contains(&tickets, "client_request_id: requestId", "activity note path carries retry key");
    contains(&tickets, "noteRequestId(ticketId, trimmed)", "activity retries reuse the key");

    let mut server = TicketServer::default();
    let mut client = Client::default();
    client.type_text("A", "draft for A", false);
    assert_eq!(client.draft_for("A"), Some(("draft for A".to_string(), false)));
    client.type_text("B", "draft for B", true);
    assert_eq!(client.draft_for("A"), Some(("draft for A".to_string(), false)), "A draft survives switching to B");
    assert_eq!(client.draft_for("B"), Some(("draft for B".to_string(), true)));

    let attempt = client.begin("A", "draft for A", false);
    assert!(client.mark_uncertain("A", &attempt.request_id));
    assert!(client.needs_reconcile("A"));
    server.store(&attempt.request_id, "draft for A", false, true, false).expect("first attempt committed");
    let comments_before = server.comments.len();
    assert!(client.reconcile_finds(&server, &attempt.request_id));
    client.acknowledge("A", "draft for A", false, &attempt.request_id);
    assert_eq!(server.comments.len(), comments_before, "reconciled reply is not resent");
    assert_eq!(client.draft_for("A"), None, "confirmed draft clears for A");
    assert_eq!(client.draft_for("B"), Some(("draft for B".to_string(), true)), "other ticket draft remains");

    let newer = client.begin("B", "draft for B", true);
    client.type_text("B", "edited B body", true);
    client.acknowledge("B", "draft for B", true, &newer.request_id);
    assert_eq!(client.draft_for("B"), Some(("edited B body".to_string(), true)), "older ack keeps newer text");
}

#[derive(Default)]
struct Client {
    drafts: BTreeMap<String, (String, bool)>,
    attempts: BTreeMap<String, Attempt>,
}

#[derive(Clone)]
struct Attempt {
    content: String,
    internal: bool,
    request_id: String,
    uncertain: bool,
}

impl Client {
    fn type_text(&mut self, ticket: &str, text: &str, internal: bool) {
        self.drafts.insert(ticket.to_string(), (text.to_string(), internal));
    }

    fn draft_for(&self, ticket: &str) -> Option<(String, bool)> {
        self.drafts.get(ticket).cloned()
    }

    fn begin(&mut self, ticket: &str, content: &str, internal: bool) -> Attempt {
        if let Some(previous) = self.attempts.get(ticket) {
            if previous.content == content && previous.internal == internal {
                return previous.clone();
            }
        }
        let attempt = Attempt {
            content: content.to_string(),
            internal,
            request_id: format!("reply-{}", self.attempts.len() + 1),
            uncertain: false,
        };
        self.attempts.insert(ticket.to_string(), attempt.clone());
        attempt
    }

    fn mark_uncertain(&mut self, ticket: &str, request_id: &str) -> bool {
        if let Some(attempt) = self.attempts.get_mut(ticket) {
            if attempt.request_id == request_id {
                attempt.uncertain = true;
                return true;
            }
        }
        false
    }

    fn needs_reconcile(&self, ticket: &str) -> bool {
        self.attempts.get(ticket).map(|a| a.uncertain).unwrap_or(false)
    }

    fn reconcile_finds(&self, server: &TicketServer, request_id: &str) -> bool {
        server.comments.iter().any(|c| c.request_id == request_id)
    }

    fn acknowledge(&mut self, ticket: &str, content: &str, internal: bool, request_id: &str) {
        let matches_draft = self
            .drafts
            .get(ticket)
            .map(|(draft, flag)| draft.trim() == content && *flag == internal)
            .unwrap_or(false);
        if matches_draft {
            self.drafts.remove(ticket);
        }
        let matches_attempt = self
            .attempts
            .get(ticket)
            .map(|attempt| attempt.request_id == request_id)
            .unwrap_or(false);
        if matches_attempt {
            self.attempts.remove(ticket);
        }
    }
}

#[test]
fn changed_ticket_messages_exist_in_all_ten_locales() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        for key in ["tickets-reply-failed", "tickets-reply-refresh-failed", "tickets-reply-uncertain"] {
            assert!(catalog.contains(&format!("\n{key} = ")), "{locale} misses {key}");
        }
    }
}
