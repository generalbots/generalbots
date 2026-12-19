use super::support::OrAssert;
use super::support::{require_match, require_text, suite};
use serde_json::Value;
use std::collections::BTreeMap;

const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct LocalStorage {
    map: BTreeMap<String, String>,
    fail_prefix: Option<String>,
    fail_all: bool,
}

struct DraftHelper {
    storage: LocalStorage,
    scope: String,
}

impl DraftHelper {
    fn from_map(map: BTreeMap<String, String>) -> Self {
        let scope = map
            .get("gb-local-identity")
            .cloned()
            .unwrap_or_default();
        Self {
            storage: LocalStorage {
                map,
                fail_prefix: None,
                fail_all: false,
            },
            scope,
        }
    }

    fn save(&mut self, key: &str, content: &str) -> bool {
        if content.encode_utf16().count() > MAX_BYTES {
            return false;
        }
        if self.scope.is_empty() {
            return false;
        }
        let full_key = format!("gb-offline-draft:{key}");
        if self.storage.fail_all
            || self
                .storage
                .fail_prefix
                .as_deref()
                .is_some_and(|prefix| full_key.contains(prefix))
        {
            return false;
        }
        let record = serde_json::json!({
            "v": 2,
            "t": 1_700_000_000_000u64,
            "c": content,
            "s": self.scope,
        });
        self.storage.map.insert(full_key, record.to_string());
        true
    }

    fn load(&self, key: &str) -> Option<Value> {
        let raw = self
            .storage
            .map
            .get(&format!("gb-offline-draft:{key}"))?;
        let record: Value = serde_json::from_str(raw).ok()?;
        let content = record.get("c")?.as_str()?;
        let scope = record.get("s")?.as_str()?;
        if scope != self.scope {
            return None;
        }
        let _ = content;
        Some(record)
    }
}

#[derive(Clone, Debug)]
enum DraftWrite {
    Stored,
    Rejected,
    Throwing,
}

#[derive(Clone, Debug)]
enum ServerReply {
    Refuse(u16),
    Accept,
    Deny,
}

#[derive(Clone, Debug)]
struct FetchRecord {
    url: String,
    content: String,
}

#[derive(Clone, Debug)]
struct Download {
    name: String,
    html: String,
}

#[derive(Clone, Debug)]
struct DocsSaveApp {
    doc_id: String,
    pending_content: Option<String>,
    online: bool,
    draft_write: DraftWrite,
    replies: Vec<ServerReply>,
    reply_index: usize,
    status_text: String,
    color: String,
    buttons: Vec<String>,
    drafts: Vec<(String, String)>,
    banners: Vec<String>,
    downloads: Vec<Download>,
    fetches: Vec<FetchRecord>,
}

impl DocsSaveApp {
    fn new(replies: Vec<ServerReply>, draft_write: DraftWrite) -> Self {
        Self {
            doc_id: "doc-3732".to_string(),
            pending_content: None,
            online: true,
            draft_write,
            replies,
            reply_index: 0,
            status_text: String::new(),
            color: "ok".to_string(),
            buttons: Vec::new(),
            drafts: Vec::new(),
            banners: Vec::new(),
            downloads: Vec::new(),
            fetches: Vec::new(),
        }
    }

    fn schedule_save(&mut self, doc_id: &str, content: &str) {
        self.doc_id = doc_id.to_string();
        self.pending_content = Some(content.to_string());
        self.status_text = "Saving...".to_string();
        self.buttons.clear();
    }

    fn next_reply(&mut self) -> ServerReply {
        let reply = self
            .replies
            .get(self.reply_index)
            .cloned()
            .or_else(|| self.replies.last().cloned())
            .unwrap_or(ServerReply::Refuse(500));
        self.reply_index += 1;
        reply
    }

    fn set_failure_status(&mut self, text: &str, retry: bool, copy: bool) {
        self.status_text = text.to_string();
        self.color = "err".to_string();
        self.buttons.clear();
        if retry {
            self.buttons.push("Retry".to_string());
        }
        if copy {
            self.buttons.push("Save a copy".to_string());
        }
    }

    fn flush(&mut self) {
        let Some(content) = self.pending_content.clone() else {
            return;
        };
        let url = "/api/docs/autosave".to_string();
        self.fetches.push(FetchRecord {
            url,
            content: content.clone(),
        });
        match self.next_reply() {
            ServerReply::Accept => {
                self.drafts
                    .push(("clear".to_string(), format!("docs:{}", self.doc_id)));
                self.status_text = "All changes saved".to_string();
                self.color = "ok".to_string();
                self.buttons.clear();
                self.banners.clear();
                self.pending_content = None;
            }
            ServerReply::Deny => {
                let message = "You do not have permission to edit this document — your changes were not saved. Save a copy to keep them.";
                self.set_failure_status(message, false, true);
            }
            ServerReply::Refuse(_status) => {
                self.drafts
                    .push((format!("docs:{}", self.doc_id), content.clone()));
                let kept = match self.draft_write {
                    DraftWrite::Stored => true,
                    DraftWrite::Rejected | DraftWrite::Throwing => false,
                };
                if kept {
                    self.status_text = "Save failed — draft kept locally".to_string();
                    self.color = "err".to_string();
                    self.buttons.clear();
                    let banner = if self.online {
                        "Save failed. A local draft is available."
                    } else {
                        "You're offline — changes are saved locally"
                    };
                    self.banners.push(banner.to_string());
                } else {
                    let message = "Save failed — changes were not saved and no local copy could be kept";
                    self.set_failure_status(message, true, true);
                }
            }
        }
    }

    fn click_button(&mut self, label: &str) {
        if !self.buttons.iter().any(|item| item == label) {
            return;
        }
        match label {
            "Retry" => self.flush(),
            "Save a copy" => {
                let content = self.pending_content.clone().unwrap_or_default();
                self.downloads.push(Download {
                    name: "document.html".to_string(),
                    html: format!(
                        "<!doctype html><meta charset=\"utf-8\"><title>document</title>{content}"
                    ),
                });
            }
            _ => {}
        }
    }

    fn has_button(&self, label: &str) -> bool {
        self.buttons.iter().any(|item| item == label)
    }

    fn assert_no_recovery_promise(&self, label: &str) {
        assert!(
            !self.status_text.contains("draft kept"),
            "{label} must not report draft kept (got: {})",
            self.status_text
        );
        let lower = self.status_text.to_lowercase();
        assert!(
            lower.contains("not saved") || lower.contains("not kept"),
            "{label} must say changes were not saved (got: {})",
            self.status_text
        );
        assert_eq!(self.color, "err", "{label} shown as error");
        assert!(self.banners.is_empty(), "{label} raises no local banner");
    }
}

fn storage_with_scope() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("gb-local-identity".to_string(), "scope-3732".to_string());
    map
}

#[test]
fn docs_draft_source_contracts() {
    let conflict = suite("docs/modules/02a_save_conflict.js");
    let save = suite("docs/modules/02_save.js");
    let draft = suite("js/offline-draft.js");
    require_text(&conflict, "function docsSaveRecoverableCopy(content, title)", "copy helper");
    require_text(&conflict, "function docsSaveFailureAction(el, label, handler)", "button helper");
    require_text(&conflict, "function setSaveFailureStatus(text, options)", "failure status");
    require_text(&conflict, "button.className = \"save-status-retry\";", "retry style");
    require_text(&conflict, "docsT(\"docs-save-copy\", \"Save a copy\")", "copy label");
    require_text(&save, "You do not have permission to edit this document — your changes were not saved. Save a copy to keep them.", "denied message");
    require_text(&save, "Save failed — changes were not saved and no local copy could be kept", "lost draft message");
    require_text(&save, "Save failed — draft kept locally", "kept draft message");
    require_text(&save, "You're offline — changes are saved locally", "offline banner");
    require_text(&save, "Save failed. A local draft is available.", "online banner");
    require_match(&save, r"isOnline\(\) === false", "offline claim requires isOnline false");
    require_text(&save, "docsSaveRecoverableCopy(failedBody, entry.title)", "denial copy");
    require_match(&save, r"docsSaveFailureStatus\(\s*window\.GBOfflineDraft", "lost draft has recovery actions");
    require_text(&draft, "var MAX_BYTES = 4 * 1024 * 1024;", "draft byte boundary");
    require_text(&draft, "if (typeof content !== \"string\" || content.length > MAX_BYTES) return false;", "size guard");
    require_text(&draft, "} catch (_) { return false; }", "quota rejection returns false");
    require_match(&draft, r"s\.setItem\(key\(k\), JSON\.stringify\(record\)\)", "record write");
}

#[test]
fn rejected_draft_write_does_not_promise_recovery() {
    let mut app = DocsSaveApp::new(vec![ServerReply::Refuse(500)], DraftWrite::Rejected);
    app.schedule_save("doc-3732", "<p>edited</p>");
    app.flush();
    app.assert_no_recovery_promise("rejected draft write");
    assert_eq!(app.drafts.len(), 1);
    assert_eq!(app.drafts[0], ("docs:doc-3732".to_string(), "<p>edited</p>".to_string()));
    assert!(app.has_button("Retry"));
    assert!(app.has_button("Save a copy"));
    app.click_button("Save a copy");
    assert_eq!(app.downloads.len(), 1);
    assert!(app.downloads[0].html.contains("<p>edited</p>"));
    assert_eq!(app.downloads[0].name, "document.html");
}

#[test]
fn throwing_draft_write_still_offers_retry_and_copy() {
    let mut app = DocsSaveApp::new(vec![ServerReply::Refuse(500)], DraftWrite::Throwing);
    app.schedule_save("doc-3732", "<p>edited</p>");
    app.flush();
    app.assert_no_recovery_promise("throwing draft write");
    assert!(app.has_button("Retry"));
    assert!(app.has_button("Save a copy"));
}

#[test]
fn denied_write_names_permission_and_offers_copy_only() {
    let mut app = DocsSaveApp::new(vec![ServerReply::Deny], DraftWrite::Rejected);
    app.schedule_save("doc-3732", "<p>edited</p>");
    app.flush();
    assert!(app.status_text.contains("permission"));
    assert!(app.status_text.contains("not saved"));
    assert!(app.drafts.is_empty(), "denial keeps no draft guard write");
    assert!(app.banners.is_empty());
    assert!(!app.has_button("Retry"), "denial offers no impossible retry");
    assert!(app.has_button("Save a copy"));
    app.click_button("Save a copy");
    assert_eq!(app.downloads.len(), 1);
    assert!(app.downloads[0].html.contains("<p>edited</p>"));
}

#[test]
fn stored_draft_online_reports_kept_without_claiming_offline() {
    let mut app = DocsSaveApp::new(vec![ServerReply::Refuse(500)], DraftWrite::Stored);
    app.schedule_save("doc-3732", "<p>edited</p>");
    app.flush();
    assert_eq!(app.status_text, "Save failed — draft kept locally");
    assert!(!app.has_button("Retry"));
    assert_eq!(app.banners.len(), 1);
    assert!(app.banners[0].contains("local draft"));
    assert!(!app.banners[0].contains("offline"));
}

#[test]
fn stored_draft_offline_may_say_saved_locally() {
    let mut app = DocsSaveApp::new(vec![ServerReply::Refuse(500)], DraftWrite::Stored);
    app.online = false;
    app.schedule_save("doc-3732", "<p>edited</p>");
    app.flush();
    assert_eq!(app.banners.len(), 1);
    assert!(app.banners[0].contains("offline"));
}

#[test]
fn retry_recovers_same_pending_revision() {
    let mut app = DocsSaveApp::new(
        vec![ServerReply::Refuse(500), ServerReply::Accept],
        DraftWrite::Rejected,
    );
    app.schedule_save("doc-3732", "<p>edited</p>");
    app.flush();
    assert!(app.has_button("Retry"));
    app.click_button("Retry");
    assert_eq!(app.reply_index, 2, "retry sends save again");
    assert_eq!(app.status_text, "All changes saved");
    assert!(!app.has_button("Retry"));
    assert_eq!(app.fetches.len(), 2);
    assert_eq!(app.fetches[1].content, "<p>edited</p>");
}

#[test]
fn offline_draft_helper_stores_and_reads_body() {
    let storage = storage_with_scope();
    let mut helper = DraftHelper::from_map(storage);
    assert!(helper.save("docs:doc-3732", "<p>one</p>"));
    let raw = helper
        .storage
        .map
        .get("gb-offline-draft:docs:doc-3732")
        .cloned()
        .or_assert("draft stored");
    let record: Value = serde_json::from_str(&raw).or_assert("json record");
    assert_eq!(record["c"], "<p>one</p>");
    let reloaded = DraftHelper::from_map(helper.storage.map.clone());
    assert_eq!(reloaded.load("docs:doc-3732").or_assert("draft")["c"], "<p>one</p>");
}

#[test]
fn offline_draft_quota_keeps_older_draft() {
    let map = storage_with_scope();
    let mut helper = DraftHelper::from_map(map);
    assert!(helper.save("docs:doc-3732", "<p>older</p>"));
    helper.storage.fail_prefix = Some("gb-offline-draft:".to_string());
    assert!(!helper.save("docs:doc-3732", "<p>newer</p>"));
    let record: Value = serde_json::from_str(
        helper
            .storage
            .map
            .get("gb-offline-draft:docs:doc-3732")
            .or_assert("older record"),
    )
    .or_assert("json");
    assert_eq!(record["c"], "<p>older</p>");
}

#[test]
fn offline_draft_size_boundary_is_utf16_code_units() {
    let map = storage_with_scope();
    let mut helper = DraftHelper::from_map(map);
    let boundary = "a".repeat(MAX_BYTES);
    assert!(helper.save("docs:doc-3732", &boundary));
    assert!(!helper.save("docs:doc-3732", &format!("{boundary}a")));
    let record: Value = serde_json::from_str(
        helper
            .storage
            .map
            .get("gb-offline-draft:docs:doc-3732")
            .or_assert("boundary record"),
    )
    .or_assert("json");
    assert_eq!(
        record["c"].as_str().map(|s| s.encode_utf16().count()),
        Some(MAX_BYTES),
        "accepted boundary draft stays intact"
    );
}
