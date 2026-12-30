use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(|path| path.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    match text.find(start) {
        Some(first) => {
            let rest = &text[first + start.len()..];
            match rest.find(end) {
                Some(last) => &rest[..last],
                None => rest,
            }
        }
        None => "",
    }
}

fn workspace_key(session: &HashMap<&str, &str>) -> String {
    let value = |key: &str| session.get(key).copied().unwrap_or("");
    let organization = if !value("organization_id").is_empty() {
        value("organization_id")
    } else {
        value("org_id")
    };
    let workspace = if !value("workspace_id").is_empty() {
        value("workspace_id")
    } else {
        value("workspace")
    };
    [
        value("user_id"),
        value("session_id"),
        organization,
        value("organization"),
        workspace,
        value("branch_id"),
        value("bot_id"),
        value("bot_name"),
    ]
    .join("\u{1f}")
}

#[derive(Clone, PartialEq, Eq)]
struct Draft {
    agent: String,
    reason: String,
    notes: String,
}

#[derive(Default)]
struct TransferDrafts {
    scope: String,
    drafts: HashMap<String, Draft>,
}

impl TransferDrafts {
    fn new(scope: &str) -> Self {
        Self {
            scope: scope.to_string(),
            drafts: HashMap::new(),
        }
    }

    fn sync(&mut self, scope: &str) {
        if self.scope == scope {
            return;
        }
        self.scope = scope.to_string();
        self.drafts.clear();
    }

    fn save(&mut self, id: &str, draft: Draft) {
        self.drafts.insert(id.to_string(), draft);
    }

    fn restore(&self, id: &str) -> Option<Draft> {
        self.drafts.get(id).cloned()
    }

    fn settle(&mut self, id: &str, sent: &Draft, live: Option<&Draft>) {
        if let Some(current) = live {
            self.save(id, current.clone());
        }
        if self.restore(id).as_ref() == Some(sent) {
            self.drafts.remove(id);
        }
    }
}

#[test]
fn workspace_scope_covers_every_session_boundary() {
    let ownership = suite("handoff/modules/06_ownership_transfer.js");
    let drafts = suite("handoff/modules/06a_reply_drafts.js");
    let briefing = suite("handoff/modules/06b_briefing_catchup.js");
    for (name, source) in [
        ("06_ownership_transfer.js", &ownership),
        ("06a_reply_drafts.js", &drafts),
        ("06b_briefing_catchup.js", &briefing),
    ] {
        for field in [
            "user_id",
            "session_id",
            "organization_id",
            "organization",
            "workspace_id",
            "branch_id",
            "bot_id",
            "bot_name",
        ] {
            require_text(source, field, &format!("{name} scopes {field}"));
        }
    }
    require_text(&ownership, "function workspaceIdentity()", "ownership keeps workspaceIdentity");
    require_text(&drafts, "function workspace()", "draft module keeps workspace()");
    require_text(&briefing, "function workspace()", "briefing module keeps workspace()");

    let mut session = HashMap::new();
    session.insert("user_id", "operator");
    session.insert("session_id", "s-1");
    session.insert("organization_id", "org");
    session.insert("bot_id", "bot-1");
    let before = workspace_key(&session);
    session.insert("workspace_id", "branch-b");
    let workspace_switch = workspace_key(&session);
    assert_ne!(before, workspace_switch, "workspace switch changes the scope");
    session.remove("workspace_id");
    session.insert("branch_id", "branch-c");
    let branch_switch = workspace_key(&session);
    assert_ne!(workspace_switch, branch_switch, "branch switch changes the scope");
    session.insert("bot_name", "second");
    let bot_switch = workspace_key(&session);
    assert_ne!(branch_switch, bot_switch, "bot switch changes the scope");
}

#[test]
fn workspace_switch_discards_drafts_thread_and_briefing() {
    let core = suite("handoff/modules/01_core.js");
    require_text(&core, "currentEvents: []", "core initializes thread events");
    require_text(&core, "conversationSelection: null", "core initializes selection");

    let ownership = suite("handoff/modules/06_ownership_transfer.js");
    let sync = between(&ownership, "function syncTransferWorkspace()", "var baseOpenTransfer");
    require_text(sync, "app.state.lastTransfer = null;", "scope reset drops the last transfer");
    require_text(sync, "app.closeConversation()", "scope reset closes the previous thread");

    let drafts = suite("handoff/modules/06a_reply_drafts.js");
    let draft_sync = between(&drafts, "function syncScope()", "// #4103");
    require_text(
        &draft_sync,
        "document.getElementById(\"conversation-reply\")",
        "scope reset clears the composer even without a binding",
    );
    require_text(&draft_sync, "input.value = \"\";", "scope reset clears composer text");
    require_text(&draft_sync, "app.closeConversation()", "draft scope reset closes the thread");

    let briefing = suite("handoff/modules/06b_briefing_catchup.js");
    let brief_sync = between(&briefing, "function syncScope()", "const baseOpen");
    require_text(&brief_sync, "hidePanel();", "scope reset hides the briefing");
    require_text(&brief_sync, "app.state.current = null;", "scope reset clears current conversation");
    require_text(&brief_sync, "app.state.currentEvents = [];", "scope reset clears events");
    require_text(&brief_sync, "thread.textContent = '';", "scope reset clears the thread DOM");
    require_text(&briefing, "review.scope === workspace()", "briefing rejects a review from another scope");

    let mut store = TransferDrafts::new("org|user|bot-a");
    store.save(
        "a",
        Draft {
            agent: "agent-b".to_string(),
            reason: "workload".to_string(),
            notes: "Case A notes".to_string(),
        },
    );
    store.save(
        "b",
        Draft {
            agent: "agent-c".to_string(),
            reason: "vip".to_string(),
            notes: "Case B notes".to_string(),
        },
    );
    store.sync("org|user|workspace-b|bot-a");
    assert!(store.restore("a").is_none(), "workspace switch drops A's draft");
    assert!(store.restore("b").is_none(), "workspace switch drops B's draft");
}

#[test]
fn transfer_success_clears_only_the_submitted_snapshot() {
    let ownership = suite("handoff/modules/06_ownership_transfer.js");
    let success = between(&ownership, "if (updated) adoptQueueEntry(updated);", "app.showFeedback");
    require_text(&success, "if (ownsDialog) captureTransfer(id);", "success captures newer edits");
    let capture_at = success.find("if (ownsDialog) captureTransfer(id);").unwrap_or(0);
    let delete_at = success
        .find("if (transferDrafts.get(id) === sent) transferDrafts.delete(id);")
        .unwrap_or(0);
    assert!(capture_at < delete_at, "newer edits are captured before clearing the sent draft");
    let open = between(&ownership, "const draft = transferDrafts.get(activeTransfer.id);", "if (confirm)");
    require_text(&open, "draft ? draft.reason :", "saved reason is restored verbatim");
    require_text(&open, "draft ? draft.notes :", "saved note is restored verbatim");
    require_text(&open, "draft ? draft.agent :", "saved recipient is restored verbatim");

    let mut store = TransferDrafts::new("scope");
    let sent_a = Draft {
        agent: "agent-b".to_string(),
        reason: "workload".to_string(),
        notes: "Case A notes".to_string(),
    };
    let draft_b = Draft {
        agent: "agent-c".to_string(),
        reason: "vip".to_string(),
        notes: "Case B notes".to_string(),
    };
    store.save("a", sent_a.clone());
    store.save("b", draft_b.clone());
    store.settle("a", &sent_a, None);
    assert!(store.restore("a").is_none(), "submitted A draft clears");
    assert_eq!(store.restore("b"), Some(draft_b), "B's draft is untouched");

    let newer_a = Draft {
        notes: "Case A update".to_string(),
        ..sent_a.clone()
    };
    store.save("a", sent_a.clone());
    store.settle("a", &sent_a, Some(&newer_a));
    assert_eq!(
        store.restore("a"),
        Some(newer_a),
        "edits typed while A's transfer was pending stay for the retry/reopen"
    );
}

#[test]
fn internal_transfer_note_stays_out_of_the_transcript() {
    let ownership = suite("handoff/modules/06_ownership_transfer.js");
    let timeline = between(&ownership, "function appendTimeline(transfer)", "function reasonLabel");
    require_text(timeline, "transfer.reason", "timeline shows the reason");
    assert!(
        !timeline.contains("transfer.notes") && !timeline.contains("payload.notes"),
        "internal transfer notes never reach the transcript timeline"
    );
    let transcripts = suite("handoff/modules/03_sla_transcripts.js");
    let detail = between(&transcripts, "events.forEach(function (event)", "if (row.notes)");
    require_text(detail, "payload.reason", "transcript timeline shows the reason");
    assert!(
        !detail.contains("payload.notes"),
        "transcript detail never renders the internal transfer note"
    );
}
