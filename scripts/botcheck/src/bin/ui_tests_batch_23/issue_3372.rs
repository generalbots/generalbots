use super::support::{contains, order, suite};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    key: String,
    objective_id: String,
    key_result_id: String,
}

fn target_key(objective_id: &str, key_result_id: &str) -> String {
    format!("{objective_id}::{key_result_id}")
}

fn consent_target(objective_id: &str, key_result_id: &str) -> Option<Target> {
    if objective_id.is_empty() || key_result_id.is_empty() {
        return None;
    }
    Some(Target {
        key: target_key(objective_id, key_result_id),
        objective_id: objective_id.to_string(),
        key_result_id: key_result_id.to_string(),
    })
}

fn consent_matches(target: Option<&Target>, current: Option<&Target>) -> bool {
    match (target, current) {
        (Some(a), Some(b)) => {
            a.key == b.key
                && a.objective_id == b.objective_id
                && a.key_result_id == b.key_result_id
        }
        _ => false,
    }
}

#[derive(Debug, Clone)]
struct Draft {
    hash: String,
    description: String,
    objective: String,
    key_result: String,
    kr_title: String,
}

#[derive(Debug, Clone)]
struct Wrapper {
    id: usize,
    target: Target,
    status_text: String,
    status_kind: String,
}

#[derive(Debug, Clone)]
struct PendingDraft {
    target: Target,
    kr_title: String,
    draft: Draft,
}

struct WizardVm {
    objective_select: String,
    kr_select: String,
    description: String,
    interval: String,
    auto_check_in: bool,
    drafts: HashMap<String, Draft>,
    descriptions: HashMap<String, String>,
    wrapper_ids: HashMap<String, usize>,
    wrappers: HashMap<usize, Wrapper>,
    result_children: Vec<usize>,
    next_wrapper_id: usize,
    requests: Vec<Value>,
    pending: Vec<PendingDraft>,
    status_text: String,
    status_kind: String,
    deferred: bool,
}

impl WizardVm {
    fn new() -> Self {
        Self {
            objective_select: String::new(),
            kr_select: String::new(),
            description: String::new(),
            interval: "3600".into(),
            auto_check_in: false,
            drafts: HashMap::new(),
            descriptions: HashMap::new(),
            wrapper_ids: HashMap::new(),
            wrappers: HashMap::new(),
            result_children: Vec::new(),
            next_wrapper_id: 1,
            requests: Vec::new(),
            pending: Vec::new(),
            status_text: String::new(),
            status_kind: String::new(),
            deferred: false,
        }
    }

    fn form_target(&self) -> Option<Target> {
        consent_target(&self.objective_select, &self.kr_select)
    }

    fn save_description(&mut self) {
        if let Some(target) = self.form_target() {
            self.descriptions
                .insert(target.key, self.description.clone());
        }
    }

    fn load_description(&mut self) -> Option<String> {
        match self.form_target() {
            Some(target) => match self.descriptions.get(&target.key) {
                Some(value) => Some(value.clone()),
                None => None,
            },
            None => None,
        }
    }

    fn sync_target(&mut self) {
        match self.form_target() {
            Some(target) if self.drafts.contains_key(&target.key) => {
                self.show_draft(&target);
            }
            _ => self.result_children.clear(),
        }
    }

    fn show_draft(&mut self, target: &Target) {
        if !self.drafts.contains_key(&target.key) {
            self.result_children.clear();
            return;
        }
        let id = match self.wrapper_ids.get(&target.key) {
            Some(id) => *id,
            None => {
                let id = self.next_wrapper_id;
                self.next_wrapper_id += 1;
                self.wrapper_ids.insert(target.key.clone(), id);
                self.wrappers.insert(
                    id,
                    Wrapper {
                        id,
                        target: target.clone(),
                        status_text: String::new(),
                        status_kind: String::new(),
                    },
                );
                id
            }
        };
        self.result_children = vec![id];
    }

    fn set_objective(&mut self, value: &str) {
        self.objective_select = value.to_string();
        self.save_description();
        if let Some(saved) = self.load_description() {
            self.description = saved;
        } else {
            self.description.clear();
        }
        self.sync_target();
    }

    fn set_kr(&mut self, value: &str) {
        self.kr_select = value.to_string();
        self.save_description();
        if let Some(saved) = self.load_description() {
            self.description = saved;
        } else {
            self.description.clear();
        }
        self.sync_target();
    }

    fn submit(&mut self) {
        let Some(target) = self.form_target() else {
            return;
        };
        let description = self.description.trim().to_string();
        if description.is_empty() {
            return;
        }
        self.descriptions.insert(target.key.clone(), description.clone());
        let body = json!({
            "objective_id": target.objective_id,
            "key_result_id": target.key_result_id,
            "description": description,
            "program": "",
            "interval_seconds": self.interval.parse::<u64>().unwrap_or(3600),
            "auto_check_in": self.auto_check_in,
        });
        let kr_title = match target.key_result_id.as_str() {
            "kr-1" => "KR one",
            "kr-2" => "KR two",
            _ => target.key_result_id.as_str(),
        }
        .to_string();
        let draft = Draft {
            hash: format!("hash-{}", target.key_result_id),
            description,
            objective: "Objective one".into(),
            key_result: target.key_result_id.clone(),
            kr_title: kr_title.clone(),
        };
        if self.deferred {
            self.pending.push(PendingDraft {
                target,
                kr_title,
                draft,
            });
            return;
        }
        self.complete_draft(PendingDraft {
            target,
            kr_title,
            draft,
        });
    }

    fn complete_draft(&mut self, pending: PendingDraft) {
        self.requests.push(json!({
            "key_result_id": pending.target.key_result_id,
            "description": pending.draft.description,
        }));
        self.drafts
            .insert(pending.target.key.clone(), pending.draft.clone());
        let current = self.form_target();
        if consent_matches(Some(&pending.target), current.as_ref()) {
            self.show_draft(&pending.target);
            self.status_text.clear();
            self.status_kind.clear();
        } else {
            self.status_text = format!(
                "A draft for {} is ready. Select that key result to review it.",
                pending.kr_title
            );
            self.status_kind = "info".into();
        }
    }

    fn stored_draft(&self, objective_id: &str, key_result_id: &str) -> Option<&Draft> {
        self.drafts.get(&target_key(objective_id, key_result_id))
    }

    fn wrapper(&self, id: usize) -> Option<&Wrapper> {
        self.wrappers.get(&id)
    }

    fn click_approve(&mut self, wrapper_id: usize) -> (bool, bool) {
        let Some(wrapper) = self.wrappers.get(&wrapper_id).cloned() else {
            return (false, false);
        };
        let target = consent_target(&wrapper.target.objective_id, &wrapper.target.key_result_id);
        let current = self.form_target();
        if consent_matches(target.as_ref(), current.as_ref()) {
            return (false, false);
        }
        if let Some(entry) = self.wrappers.get_mut(&wrapper_id) {
            entry.status_text =
                "The target changed. Generate a draft for this key result before approving.".into();
            entry.status_kind = "error".into();
        }
        (true, true)
    }
}

#[test]
fn autotask_consent_contracts_and_bound_selection() {
    let consent = suite("goals/modules/15a_autotask_consent.js");
    let wizard = suite("goals/modules/15_autotask_wizard.js");
    contains(&consent, "String(objectiveId || \"\") + \"::\" + String(keyResultId || \"\")", "target key");
    contains(&consent, "if (!objectiveId || !keyResultId) return null;", "missing target is null");
    contains(&consent, "String(target.key) === String(current.key)", "key comparison");
    contains(&consent, "String(target.objectiveId) === String(current.objectiveId)", "objective comparison");
    contains(&consent, "String(target.keyResultId) === String(current.keyResultId)", "key result comparison");
    contains(&consent, "autotaskConsentTarget", "consent target exported");
    contains(&consent, "autotaskConsentMatches", "consent match exported");

    contains(&wizard, "const drafts = new Map();", "drafts keyed map");
    contains(&wizard, "const descriptions = new Map();", "descriptions keyed map");
    contains(&wizard, "wrapper.setAttribute(\"data-target-objective\", target.objectiveId)", "wrapper objective attr");
    contains(&wizard, "wrapper.setAttribute(\"data-target-kr\", target.keyResultId)", "wrapper kr attr");
    contains(&wizard, "The target changed. Generate a draft for this key result before approving.", "target changed copy");
    contains(&wizard, "A draft for { $kr } is ready. Select that key result to review it.", "draft ready copy");
    contains(&wizard, "event.preventDefault();", "stale approval prevented");
    contains(&wizard, "event.stopPropagation();", "stale approval stopped");
    contains(&wizard, "}, true);", "capture listener registered");
    contains(&wizard, "if (current && current.key === target.key)", "late draft only replaces matching target");
    contains(&wizard, "if (consentMatches(target, current)) return;", "capture guard rechecks target");
    contains(&wizard, "drafts.set(target.key, { draft: draft, options: options });", "draft stored by target key");
    contains(&wizard, "app.autotaskStoredDraft = function (objectiveId, keyResultId)", "test hook exported");
    contains(&wizard, "requestedTarget = params;", "deep link target request");
    contains(&wizard, "/api/autotask/compile", "compile endpoint");
    contains(&wizard, "/api/goals/automation/draft", "draft endpoint");
    order(&wizard, "const drafts = new Map();", "function submit(", "drafts map precedes submit");
    contains(&suite("goals/modules/01_state_utils.js"), "window.__gbGoals", "goals namespace shared");

    let kr1 = consent_target("obj-1", "kr-1");
    let kr2 = consent_target("obj-1", "kr-2");
    let Some(kr1_target) = kr1.as_ref() else { assert!(false, "kr1 target"); return; };
    let Some(kr2_target) = kr2.as_ref() else { assert!(false, "kr2 target"); return; };
    assert_eq!(kr1_target.key, "obj-1::kr-1");
    assert_ne!(kr1_target.key, kr2_target.key);
    assert!(consent_matches(Some(kr1_target), Some(kr1_target)));
    assert!(!consent_matches(Some(kr1_target), Some(kr2_target)));

    let mut vm = WizardVm::new();
    vm.set_objective("obj-1");
    vm.set_kr("kr-1");
    vm.description = "Review invoices for KR one".into();
    vm.submit();
    assert_eq!(vm.requests.len(), 1);
    assert_eq!(vm.requests[0]["key_result_id"], json!("kr-1"));
    assert_eq!(
        vm.stored_draft("obj-1", "kr-1").map(|draft| draft.hash.as_str()),
        Some("hash-kr-1")
    );
    assert_eq!(vm.result_children.len(), 1, "kr-1 draft mounted");
    let kr1_wrapper_id = vm.result_children[0];
    let kr1_wrapper = vm.wrapper(kr1_wrapper_id).cloned();
    let Some(kr1_wrapper_data) = kr1_wrapper else { assert!(false, "kr1 wrapper"); return; };
    assert_eq!(kr1_wrapper_data.target.objective_id, "obj-1");
    assert_eq!(kr1_wrapper_data.target.key_result_id, "kr-1");

    vm.set_kr("kr-2");
    assert_eq!(vm.result_children.len(), 0, "kr-1 consent not shown for kr-2");

    let (prevented, stopped) = vm.click_approve(kr1_wrapper_id);
    assert!(prevented, "stale approval prevented");
    assert!(stopped, "stale approval never reaches card");
    assert_eq!(
        vm.wrapper(kr1_wrapper_id).map(|wrapper| wrapper.status_text.as_str()),
        Some("The target changed. Generate a draft for this key result before approving.")
    );
    vm.set_kr("kr-1");
    assert_eq!(vm.result_children, vec![kr1_wrapper_id], "kr-1 card returns with kr-1");

    // A late kr-2 draft cannot replace the kr-1 card on screen.
    vm.deferred = true;
    vm.set_kr("kr-2");
    vm.description = "Review invoices for KR two".into();
    vm.submit();
    assert_eq!(vm.pending.len(), 1, "kr-2 draft response is pending");
    vm.set_kr("kr-1");
    let pending = vm.pending.remove(0);
    vm.complete_draft(pending);
    assert_eq!(vm.requests.len(), 2);
    assert_eq!(vm.requests[1]["key_result_id"], json!("kr-2"));
    assert_eq!(
        vm.stored_draft("obj-1", "kr-2").map(|draft| draft.hash.as_str()),
        Some("hash-kr-2")
    );
    assert_eq!(vm.result_children, vec![kr1_wrapper_id], "kr-1 card stays on screen");
    assert_eq!(
        vm.wrapper(kr1_wrapper_id).map(|wrapper| wrapper.target.key_result_id.as_str()),
        Some("kr-1"),
        "late kr-2 draft did not move card"
    );
    assert!(vm.status_text.contains("KR two"), "user told which KR has the draft");

    vm.set_kr("kr-2");
    assert_eq!(vm.result_children.len(), 1);
    let kr2_wrapper_id = vm.result_children[0];
    let kr2_wrapper = vm.wrapper(kr2_wrapper_id).cloned();
    let Some(kr2_data) = kr2_wrapper else { assert!(false, "kr2 wrapper"); return; };
    assert_eq!(kr2_data.target.key_result_id, "kr-2");
    let (prevented_live, stopped_live) = vm.click_approve(kr2_wrapper_id);
    assert!(!prevented_live && !stopped_live, "matching approval not blocked");

    vm.set_kr("");
    assert_eq!(vm.result_children.len(), 0, "no key result means no consent");
    assert!(consent_target("obj-1", "").is_none());
}
