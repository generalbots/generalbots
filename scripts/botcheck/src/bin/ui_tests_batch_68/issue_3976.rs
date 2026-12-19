use super::support::{require_absent, require_match, require_text, suite};

const SELECTION_KEY: &str = "gb:appr:selection";

#[derive(Clone)]
struct Record {
    id: String,
    owner: String,
}

fn record(id: &str) -> Record {
    Record {
        id: id.to_string(),
        owner: format!("{id}@example.com"),
    }
}

#[derive(Clone)]
struct DetailCall {
    id: String,
    turn: u32,
    done: bool,
}

struct Approvals {
    turn: u32,
    pending: bool,
    review_next: bool,
    records: Vec<Record>,
    selected_id: Option<String>,
    record_id: Option<String>,
    detail_calls: Vec<DetailCall>,
    storage_get: Option<String>,
    storage_set: Vec<(String, String)>,
    storage_removed: Vec<String>,
    revision_loads: Vec<String>,
    review_loads: Vec<Option<String>>,
    announces: Vec<String>,
    focus_id: Option<String>,
    actor: String,
    status_text: String,
    status_error: bool,
    note: String,
}

impl Approvals {
    fn boot() -> Self {
        Self {
            turn: 0,
            pending: false,
            review_next: true,
            records: vec![record("x"), record("a"), record("b")],
            selected_id: Some("x".to_string()),
            record_id: Some("x".to_string()),
            detail_calls: Vec::new(),
            storage_get: None,
            storage_set: Vec::new(),
            storage_removed: Vec::new(),
            revision_loads: Vec::new(),
            review_loads: Vec::new(),
            announces: Vec::new(),
            focus_id: None,
            actor: "x@example.com".to_string(),
            status_text: String::new(),
            status_error: false,
            note: String::new(),
        }
    }

    fn remember_selection(&mut self, id: &str) {
        self.storage_set
            .push((SELECTION_KEY.to_string(), id.to_string()));
        self.storage_get = Some(id.to_string());
    }

    fn forget_selection(&mut self) {
        self.storage_removed.push(SELECTION_KEY.to_string());
        self.storage_get = None;
    }

    fn view(&mut self, id: &str) {
        self.turn += 1;
        self.pending = true;
        if !self.review_next {
            self.pending = false;
            return;
        }
        self.review_loads.push(None);
        let turn = self.turn;
        self.detail_calls.push(DetailCall {
            id: id.to_string(),
            turn,
            done: false,
        });
    }

    fn refresh(&mut self, ids: &[&str]) {
        self.turn += 1;
        self.pending = true;
        if !self.review_next {
            self.pending = false;
            return;
        }
        self.records.clear();
        self.selected_id = None;
        self.record_id = None;
        self.review_loads.push(None);
        self.records = ids.iter().map(|id| record(id)).collect();
        let keep = self.storage_get.clone();
        let found = match &keep {
            Some(value) => self.records.iter().any(|row| &row.id == value),
            None => false,
        };
        let target = if found {
            keep
        } else {
            self.records.first().map(|row| row.id.clone())
        };
        match target {
            Some(id) => {
                let turn = self.turn;
                self.detail_calls.push(DetailCall {
                    id,
                    turn,
                    done: false,
                });
            }
            None => {
                self.pending = false;
                self.selected_id = None;
                self.record_id = None;
                self.forget_selection();
            }
        }
    }

    fn resolve_detail(&mut self, index: usize, approval: Record) {
        let (call_id, call_turn) = match self.detail_calls.get_mut(index) {
            Some(call) => {
                if call.done {
                    return;
                }
                call.done = true;
                (call.id.clone(), call.turn)
            }
            None => return,
        };
        if call_turn != self.turn {
            return;
        }
        if approval.id != call_id {
            self.pending = false;
            return;
        }
        self.pending = false;
        let id = approval.id.clone();
        self.selected_id = Some(id.clone());
        self.record_id = Some(id.clone());
        self.remember_selection(&id);
        self.announces.push(id.clone());
        self.revision_loads.push(id.clone());
        self.review_loads.push(Some(id.clone()));
        self.focus_id = Some(id);
        self.actor = approval.owner;
    }

    fn reject_detail(&mut self, index: usize, message: &str) {
        let call_turn = match self.detail_calls.get_mut(index) {
            Some(call) => {
                if call.done {
                    return;
                }
                call.done = true;
                call.turn
            }
            None => return,
        };
        if call_turn != self.turn {
            return;
        }
        self.pending = false;
        self.status_text = message.to_string();
        self.status_error = true;
    }

    fn action_disabled(&self) -> bool {
        self.pending || self.record_id.is_none()
    }

    fn list_ids(&self) -> Vec<String> {
        self.records.iter().map(|row| row.id.clone()).collect()
    }

    fn review_has(&self, id: &str) -> bool {
        self.review_loads
            .iter()
            .any(|entry| entry.as_deref() == Some(id))
    }
}

#[test]
fn first_completion_selects_its_case_and_stale_answer_is_ignored() {
    let mut h = Approvals::boot();
    h.view("a");
    assert!(h.pending, "pending navigation is marked while A resolves");
    assert!(
        h.action_disabled(),
        "decision controls are disabled while the target is unresolved"
    );
    assert_eq!(h.revision_loads.len(), 0, "no revision load before commit");
    h.view("b");
    assert_eq!(h.detail_calls.len(), 2, "A and B each issued one detail read");

    h.resolve_detail(1, record("b"));
    assert_eq!(h.selected_id.as_deref(), Some("b"), "B is selected");
    assert_eq!(h.record_id.as_deref(), Some("b"), "the record is B");
    assert_eq!(h.focus_id.as_deref(), Some("b"), "focus stays on B's View");
    assert_eq!(h.storage_get.as_deref(), Some("b"), "B is remembered");
    assert_eq!(h.revision_loads, vec!["b".to_string()], "only B loads a revision");
    assert!(h.review_has("b"), "B starts its review load");
    assert_eq!(h.announces, vec!["b".to_string()], "only B announces");
    assert!(!h.pending, "the pending flag clears after B commits");
    assert!(!h.action_disabled(), "decision controls return for B");
    assert_eq!(h.actor, "b@example.com", "the decision target is B");

    h.resolve_detail(0, record("a"));
    assert_eq!(h.selected_id.as_deref(), Some("b"), "A's late success leaves B");
    assert_eq!(h.record_id.as_deref(), Some("b"), "A leaves B as the record");
    assert_eq!(h.focus_id.as_deref(), Some("b"), "focus stays on B");
    assert_eq!(h.storage_get.as_deref(), Some("b"), "remembered ID stays B");
    assert_eq!(h.revision_loads, vec!["b".to_string()], "A starts no revision load");
    assert!(!h.review_has("a"), "A starts no review load");
    assert_eq!(h.announces, vec!["b".to_string()], "A announces nothing");
    assert_eq!(h.actor, "b@example.com", "the decision target stays B");
}

#[test]
fn earlier_completion_never_commits_while_newer_intent_is_pending() {
    let mut h = Approvals::boot();
    h.view("a");
    h.view("b");
    h.resolve_detail(0, record("a"));
    assert_eq!(h.selected_id.as_deref(), Some("x"), "earlier case stays");
    assert_eq!(h.record_id.as_deref(), Some("x"), "no intermediate record swap");
    assert!(h.pending, "B is still pending");
    assert!(
        h.revision_loads.is_empty() && h.announces.is_empty(),
        "no revision or announcement before B"
    );
    h.resolve_detail(1, record("b"));
    assert_eq!(h.selected_id.as_deref(), Some("b"), "B wins when it resolves");
    assert_eq!(h.announces, vec!["b".to_string()], "only B announces");
}

#[test]
fn newest_intent_commits_once_across_a_b_a() {
    let mut h = Approvals::boot();
    h.view("a");
    h.view("b");
    h.view("a");
    assert_eq!(h.detail_calls.len(), 3, "A_B_A: three detail reads");
    h.resolve_detail(1, record("b"));
    h.resolve_detail(0, record("a"));
    assert_eq!(h.selected_id.as_deref(), Some("x"), "stale B and A never commit");
    h.resolve_detail(2, record("a"));
    assert_eq!(h.selected_id.as_deref(), Some("a"), "the latest A commits");
    assert_eq!(h.focus_id.as_deref(), Some("a"), "focus ends on A's View");
    assert_eq!(h.review_loads.last(), Some(&Some("a".to_string())));
    assert_eq!(h.actor, "a@example.com", "decision target ends on A");
    assert_eq!(h.announces, vec!["a".to_string()], "exactly one event");
    assert_eq!(h.revision_loads, vec!["a".to_string()], "one revision load");
    let writes = h
        .storage_set
        .iter()
        .filter(|entry| entry.1 == "a")
        .count();
    assert_eq!(writes, 1, "the remembered ID is written once");
}

#[test]
fn stale_rejection_shows_no_obsolete_error() {
    let mut h = Approvals::boot();
    h.view("a");
    h.view("b");
    h.resolve_detail(1, record("b"));
    h.reject_detail(0, "slow A failure");
    assert_eq!(h.selected_id.as_deref(), Some("b"), "B stays selected");
    assert_eq!(h.status_text, "", "no obsolete error is shown");
    assert!(!h.status_error, "the page is not painted as an error");
    assert!(
        !h.status_text.contains("slow A failure"),
        "the old message never reaches the page"
    );
}

#[test]
fn refresh_invalidates_open_case_and_removed_case_stays_out() {
    let mut h = Approvals::boot();
    h.view("a");
    assert_eq!(h.detail_calls.len(), 1, "A's detail read is open");
    h.refresh(&["x", "b"]);
    h.resolve_detail(0, record("a"));
    assert_ne!(h.selected_id.as_deref(), Some("a"), "A's late success is ignored");
    assert_eq!(h.record_id, None, "A never becomes the record");
    h.resolve_detail(1, record("x"));
    assert_eq!(h.selected_id.as_deref(), Some("x"), "the survivor is selected");
    assert!(!h.list_ids().iter().any(|id| id == "a"), "removed case stays out");
    assert_eq!(h.revision_loads, vec!["x".to_string()], "only survivor loads");
    assert_eq!(h.announces, vec!["x".to_string()], "only survivor announces");
    assert_eq!(h.status_text, "", "no obsolete error is shown");
}

#[test]
fn cancelled_leave_keeps_note_focus_and_current_case() {
    let mut h = Approvals::boot();
    h.note = "unsaved private reasoning".to_string();
    h.focus_id = Some("x".to_string());
    h.review_next = false;
    h.view("b");
    assert_eq!(h.detail_calls.len(), 0, "no case opens when leave is refused");
    assert_eq!(h.selected_id.as_deref(), Some("x"), "current selection survives");
    assert_eq!(h.note, "unsaved private reasoning", "unsaved note survives");
    assert_eq!(h.focus_id.as_deref(), Some("x"), "keyboard focus survives");
    assert!(!h.pending, "the pending flag clears");
    assert!(!h.action_disabled(), "decision controls are usable again");
}

#[test]
fn empty_queue_settles_navigation_and_forgets_selection() {
    let mut h = Approvals::boot();
    h.refresh(&[]);
    assert!(!h.pending, "the pending flag clears");
    assert_eq!(h.selected_id, None, "no case stays selected");
    assert!(
        h.storage_removed.iter().any(|key| key == SELECTION_KEY),
        "the remembered selection is forgotten"
    );
}

#[test]
fn refresh_and_view_share_one_navigation_contract() {
    let events = suite("approvals/modules/04_events.js");
    require_match(
        &events,
        r"function refresh\(\)[\s\S]*A\.navigation\.begin\(\)",
        "refresh starts one navigation generation",
    );
    require_match(
        &events,
        r"function select\(id\)[\s\S]*A\.navigation\.begin\(\)",
        "select starts the same navigation generation",
    );
    require_text(
        &events,
        "payload.approval.id !== id",
        "select rejects a response for another case",
    );
    require_absent(&events, "BeforeLeave", "capitalised guard typo is absent");
    require_text(
        &events,
        "beforeLeave",
        "the leave guard runs before the generation commits",
    );
}
