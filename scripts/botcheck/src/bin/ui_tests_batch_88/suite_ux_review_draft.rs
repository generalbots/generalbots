use super::support::{require_text, suite};

#[test]
fn ux_contract_review_draft_isolation_model() {
    let source = suite("js/review-draft.js");
    for snippet in [
        "window.GBReviewDraft",
        "var PREFIX = \"gb-review-draft:\";",
        "function switchCase(caseId, revision, accessChanged)",
        "function reloadRevision(revision, accessChanged)",
        "function compare(other)",
        "function snapshot()",
        "window.sessionStorage",
    ] {
        require_text(&source, snippet, "review draft contract");
    }
    let mut draft = ReviewDraft::create("case-a", "4");
    draft.update("check the forged signature");
    assert!(draft.saved_at.is_some(), "draft marks saved timestamp");
    draft.set_audience("private");
    assert_eq!(draft.get(), "check the forged signature", "a private note keeps its text");
    let snap = draft.snapshot();
    assert!(snap.is_private && !snap.will_send, "a private note is not an outward message");
    draft.set_audience("decision");
    assert_eq!(draft.snapshot().label, "Decision reason");
    draft.update("approved after document review");
    let switched = draft.switch_case("case-b", "1", false);
    assert_eq!(switched.text, "", "switching cases never carries the previous working text");
    draft.update("case b note");
    draft.switch_case("case-a", "4", false);
    assert_eq!(draft.get(), "approved after document review", "returning restores only its own draft");
    let changed = draft.reload_revision("5", true);
    assert_eq!(changed.text, "", "a new revision does not reuse stale private text");
    assert_eq!(changed.revision, "5");
    assert!(draft.compare("4", "old").needs_review, "comparison flags changed revision");
    draft.clear();
    assert!(draft.saved_at.is_none(), "clear resets saved timestamp");
    assert_eq!(draft.get(), "");
    assert!(
        !draft.store.keys().any(|key| key.contains("case-a:4")),
        "clear removes that case revision's stored draft"
    );
}

struct Snapshot {
    revision: String,
    text: String,
    is_private: bool,
    will_send: bool,
    label: &'static str,
}

struct CompareResult {
    needs_review: bool,
}

struct ReviewDraft {
    store: std::collections::BTreeMap<String, String>,
    case_id: String,
    revision: String,
    audience: String,
    text: String,
    saved_at: Option<String>,
}

impl ReviewDraft {
    fn create(case_id: &str, revision: &str) -> Self {
        let mut draft = Self {
            store: std::collections::BTreeMap::new(),
            case_id: case_id.to_string(),
            revision: revision.to_string(),
            audience: "private".to_string(),
            text: String::new(),
            saved_at: None,
        };
        draft.restore();
        draft
    }

    fn key_for(case_id: &str, revision: &str) -> String {
        format!("gb-review-draft:{case_id}:{revision}")
    }

    fn persist(&mut self) {
        self.saved_at = Some("saved".to_string());
        let key = Self::key_for(&self.case_id, &self.revision);
        if self.text.trim().is_empty() {
            self.store.remove(&key);
        } else {
            self.store.insert(key, format!("{}\u{1f}{}", self.audience, self.text));
        }
    }

    fn restore(&mut self) {
        let key = Self::key_for(&self.case_id, &self.revision);
        match self.store.get(&key).cloned() {
            Some(raw) => {
                let mut parts = raw.splitn(2, '\u{1f}');
                self.audience = match parts.next() {
                    Some(value) if !value.is_empty() => value.to_string(),
                    _ => "private".to_string(),
                };
                self.text = match parts.next() {
                    Some(value) => value.to_string(),
                    None => String::new(),
                };
                self.saved_at = Some("saved".to_string());
            }
            None => {
                self.text = String::new();
                self.audience = "private".to_string();
                self.saved_at = None;
            }
        }
    }

    fn get(&self) -> String {
        self.text.clone()
    }

    fn update(&mut self, text: &str) -> String {
        self.text = text.to_string();
        self.persist();
        self.text.clone()
    }

    fn set_audience(&mut self, id: &str) {
        self.audience = match id {
            "decision" | "outward" | "private" => id.to_string(),
            _ => "private".to_string(),
        };
        self.persist();
    }

    fn clear(&mut self) {
        self.text.clear();
        self.saved_at = None;
        let key = Self::key_for(&self.case_id, &self.revision);
        self.store.remove(&key);
    }

    fn switch_case(&mut self, case_id: &str, revision: &str, access_changed: bool) -> Snapshot {
        if case_id == self.case_id && revision == self.revision {
            return self.snapshot();
        }
        if access_changed {
            self.clear();
        }
        self.case_id = case_id.to_string();
        self.revision = revision.to_string();
        self.text.clear();
        self.saved_at = None;
        self.restore();
        self.snapshot()
    }

    fn reload_revision(&mut self, revision: &str, access_changed: bool) -> Snapshot {
        if revision == self.revision {
            return self.snapshot();
        }
        if access_changed {
            self.clear();
        }
        self.revision = revision.to_string();
        self.text.clear();
        self.saved_at = None;
        self.restore();
        self.snapshot()
    }

    fn snapshot(&self) -> Snapshot {
        let label = match self.audience.as_str() {
            "decision" => "Decision reason",
            "outward" => "Message to the requester",
            _ => "Private working note",
        };
        Snapshot {
            revision: self.revision.clone(),
            text: self.text.clone(),
            is_private: self.audience == "private",
            will_send: self.audience == "outward",
            label,
        }
    }

    fn compare(&self, revision: &str, other_text: &str) -> CompareResult {
        CompareResult {
            needs_review: revision != self.revision || other_text != self.text,
        }
    }
}
