//! Rust port of the GBToasts/#3668 checks (3423 half) from
//! botui/ui/suite/tests/3422_3423_shared_ui_test.js.
//!
//! Models the shared live regions, announcement queue/dedupe, toast coalescing
//! and retry state machine (synchronous throw, false, rejection, success) plus
//! the legacy toast-stack removal contracts and settings/GBAppKit delegation.

use std::collections::{HashMap, HashSet, VecDeque};
use std::mem;

use super::common::translate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RetryBehavior {
    Return(bool),
    Throw,
    Reject,
}

#[derive(Clone, Debug)]
pub(super) struct Region {
    pub(super) exists: bool,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) text: String,
    pub(super) history: Vec<String>,
}

impl Region {
    pub(super) fn get_attribute(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug)]
pub(super) struct Toast {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) message: String,
    pub(super) kind: String,
    pub(super) key: String,
    pub(super) persistent: bool,
    pub(super) class_name: String,
    pub(super) in_dom: bool,
    pub(super) count: usize,
    pub(super) body_count: Option<String>,
    pub(super) retry_button: bool,
    pub(super) retry_disabled: bool,
    pub(super) retry_busy: Option<String>,
    pub(super) role_attr: Option<String>,
}

impl Toast {
    pub(super) fn get_attribute(&self, name: &str) -> Option<String> {
        match name {
            "data-gb-toast-persistent" => Some(if self.persistent { "true" } else { "false" }.to_string()),
            "role" => self.role_attr.clone(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Timer {
    AnnounceWrite { target: &'static str, text: String },
    AnnounceFinish { target: &'static str, text: String },
    ToastRemove { toast_id: String },
    ToastAutoDismiss { toast_id: String },
}

#[derive(Clone, Debug)]
pub(super) enum Microtask {
    RetryResolved { toast_id: String, ok: bool },
    RetryRejected { toast_id: String },
}

pub(super) struct Toaster {
    pub(super) polite: Region,
    pub(super) assertive: Region,
    pub(super) toasts: Vec<Toast>,
    pub(super) recent_keys: HashSet<String>,
    pub(super) recent_announcements: HashSet<String>,
    pub(super) announce_queue: VecDeque<(String, String)>,
    pub(super) announce_busy: bool,
    pub(super) timers: Vec<Timer>,
    pub(super) microtasks: VecDeque<Microtask>,
    pub(super) next_id: usize,
    pub(super) retry_calls: usize,
    pub(super) retry_behaviors: HashMap<String, RetryBehavior>,
    pub(super) legacy_feedback_created: bool,
}

impl Toaster {
    pub(super) fn new() -> Self {
        Self {
            polite: Region {
                exists: true,
                attrs: vec![
                    ("role".to_string(), "status".to_string()),
                    ("aria-live".to_string(), "polite".to_string()),
                    ("aria-atomic".to_string(), "true".to_string()),
                ],
                text: String::new(),
                history: Vec::new(),
            },
            assertive: Region {
                exists: true,
                attrs: vec![
                    ("role".to_string(), "alert".to_string()),
                    ("aria-live".to_string(), "assertive".to_string()),
                    ("aria-atomic".to_string(), "true".to_string()),
                ],
                text: String::new(),
                history: Vec::new(),
            },
            toasts: Vec::new(),
            recent_keys: HashSet::new(),
            recent_announcements: HashSet::new(),
            announce_queue: VecDeque::new(),
            announce_busy: false,
            timers: Vec::new(),
            microtasks: VecDeque::new(),
            next_id: 0,
            retry_calls: 0,
            retry_behaviors: HashMap::new(),
            legacy_feedback_created: false,
        }
    }

    pub(super) fn region_mut(&mut self, target: &str) -> &mut Region {
        if target == "error" {
            &mut self.assertive
        } else {
            &mut self.polite
        }
    }

    pub(super) fn region(&self, id: &str) -> Option<&Region> {
        match id {
            "gb-toast-live-polite" => Some(&self.polite),
            "gb-toast-live-assertive" => Some(&self.assertive),
            _ => None,
        }
    }

    pub(super) fn set_region_text(&mut self, target: &str, text: &str) {
        let region = self.region_mut(target);
        region.text = text.to_string();
        region.history.push(text.to_string());
    }

    pub(super) fn announce(&mut self, text: &str, kind: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        let entry_kind = if kind == "error" { "error" } else { "info" };
        let key = format!("{entry_kind}\u{1}{text}");
        if self.recent_announcements.contains(&key) {
            return false;
        }
        self.recent_announcements.insert(key);
        self.announce_queue.push_back((text.to_string(), entry_kind.to_string()));
        if !self.announce_busy {
            self.pump_announcements();
        }
        true
    }

    pub(super) fn pump_announcements(&mut self) {
        let item = self.announce_queue.pop_front();
        let item = match item {
            Some(value) => value,
            None => {
                self.announce_busy = false;
                return;
            }
        };
        self.announce_busy = true;
        let (text, kind) = item;
        let target = if kind == "error" { "error" } else { "info" };
        let other = if kind == "error" { "info" } else { "error" };
        self.set_region_text(other, "");
        self.set_region_text(target, "");
        self.timers.push(Timer::AnnounceWrite { target, text });
    }

    pub(super) fn find_toast_index(&self, toast_id: &str) -> Option<usize> {
        self.toasts.iter().position(|toast| toast.id == toast_id)
    }

    pub(super) fn find_by_key(&self, key: &str) -> Option<usize> {
        self.toasts
            .iter()
            .rev()
            .position(|toast| toast.in_dom && toast.key == key)
            .map(|offset| self.toasts.len() - 1 - offset)
    }

    pub(super) fn bump_toast(&mut self, index: usize) -> String {
        let count = self.toasts[index].count + 1;
        self.toasts[index].count = count;
        let label = translate("toast-repeated", Some("Repeated {count} times"), &[("count", &count.to_string())]);
        self.toasts[index].body_count = Some(label);
        self.toasts[index].id.clone()
    }

    pub(super) fn show(
        &mut self,
        title: &str,
        message: &str,
        kind: &str,
        persistent_option: Option<bool>,
        retry: Option<RetryBehavior>,
    ) -> Option<String> {
        let kind = if kind.is_empty() { "info" } else { kind };
        let key = format!("{kind}\u{1}{title}\u{1}{message}");
        if self.recent_keys.contains(&key) {
            if let Some(index) = self.find_by_key(&key) {
                return Some(self.bump_toast(index));
            }
            return None;
        }
        self.recent_keys.insert(key.clone());
        let persistent = persistent_option.unwrap_or(false) || kind == "error" || kind == "warning";
        self.next_id += 1;
        let id = format!("gb-toast-{}", self.next_id);
        let toast = Toast {
            id: id.clone(),
            title: title.to_string(),
            message: message.to_string(),
            kind: kind.to_string(),
            key: key.clone(),
            persistent,
            class_name: format!("gb-toast gb-toast-{kind}"),
            in_dom: true,
            count: 1,
            body_count: None,
            retry_button: retry.is_some(),
            retry_disabled: false,
            retry_busy: None,
            role_attr: None,
        };
        self.toasts.push(toast);
        let announced = join_title_message(title, message);
        let target_kind = kind.to_string();
        let _ = self.announce(&announced, &target_kind);
        if !persistent {
            self.timers.push(Timer::ToastAutoDismiss { toast_id: id.clone() });
        }
        Some(id)
    }

    pub(super) fn show_with_retry(&mut self, title: &str, message: &str, kind: &str, retry: RetryBehavior) -> Option<String> {
        let id = self.show(title, message, kind, None, Some(retry))?;
        self.retry_behaviors.insert(id.clone(), retry);
        Some(id)
    }

    pub(super) fn dismiss(&mut self, toast_id: &str) {
        if let Some(index) = self.find_toast_index(toast_id) {
            if !self.toasts[index].in_dom {
                return;
            }
            if !self.toasts[index].class_name.contains("gb-toast-out") {
                self.toasts[index].class_name.push_str(" gb-toast-out");
            }
            self.timers.push(Timer::ToastRemove { toast_id: toast_id.to_string() });
        }
    }

    pub(super) fn release_retry(&mut self, toast_id: &str) {
        if let Some(index) = self.find_toast_index(toast_id) {
            self.toasts[index].retry_disabled = false;
            self.toasts[index].retry_busy = None;
        }
    }

    pub(super) fn click_retry(&mut self, toast_id: &str) {
        let index = match self.find_toast_index(toast_id) {
            Some(value) => value,
            None => return,
        };
        if !self.toasts[index].retry_button || self.toasts[index].retry_disabled {
            return;
        }
        self.toasts[index].retry_disabled = true;
        self.toasts[index].retry_busy = Some("true".to_string());
        let actual = self.behavior_for(toast_id);
        self.retry_calls += 1;
        match actual {
            RetryBehavior::Throw => {
                self.release_retry(toast_id);
            }
            RetryBehavior::Return(ok) => {
                self.microtasks.push_back(Microtask::RetryResolved { toast_id: toast_id.to_string(), ok });
            }
            RetryBehavior::Reject => {
                self.microtasks.push_back(Microtask::RetryRejected { toast_id: toast_id.to_string() });
            }
        }
    }

    pub(super) fn behavior_for(&self, toast_id: &str) -> RetryBehavior {
        self.retry_behaviors
            .get(toast_id)
            .cloned()
            .unwrap_or(RetryBehavior::Return(true))
    }

    pub(super) fn drain_microtasks(&mut self) {
        while let Some(task) = self.microtasks.pop_front() {
            match task {
                Microtask::RetryResolved { toast_id, ok } => {
                    if !ok {
                        self.release_retry(&toast_id);
                    } else {
                        if let Some(index) = self.find_toast_index(&toast_id) {
                            self.toasts[index].retry_busy = None;
                        }
                        self.dismiss(&toast_id);
                    }
                }
                Microtask::RetryRejected { toast_id } => {
                    self.release_retry(&toast_id);
                }
            }
        }
    }

    pub(super) fn flush(&mut self, rounds: usize) {
        for _ in 0..rounds {
            let timers = mem::take(&mut self.timers);
            for timer in timers {
                match timer {
                    Timer::AnnounceWrite { target, text } => {
                        self.set_region_text(target, &text);
                        self.timers.push(Timer::AnnounceFinish { target, text });
                    }
                    Timer::AnnounceFinish { target, text } => {
                        let needs_clear = self.region_mut(target).text == text;
                        if needs_clear {
                            self.set_region_text(target, "");
                        }
                        self.pump_announcements();
                    }
                    Timer::ToastRemove { toast_id } => {
                        if let Some(index) = self.find_toast_index(&toast_id) {
                            self.toasts[index].in_dom = false;
                        }
                    }
                    Timer::ToastAutoDismiss { toast_id } => {
                        self.dismiss(&toast_id);
                    }
                }
            }
        }
    }

    pub(super) fn toast_node(&self, toast_id: &str) -> Option<&Toast> {
        self.find_toast_index(toast_id).map(|index| &self.toasts[index])
    }

    pub(super) fn toast_nodes(&self) -> Vec<&Toast> {
        self.toasts.iter().filter(|toast| toast.in_dom).collect()
    }

    pub(super) fn toast_text_of_body_count(&self, toast_id: &str) -> Option<&str> {
        self.toast_node(toast_id).and_then(|toast| toast.body_count.as_deref())
    }

    pub(super) fn live_writes(&self, region_id: &str, text: &str) -> usize {
        self.region(region_id)
            .map(|region| region.history.iter().filter(|entry| entry.as_str() == text).count())
            .unwrap_or(0)
    }
}

fn join_title_message(title: &str, message: &str) -> String {
    match (title.is_empty(), message.is_empty()) {
        (true, true) => String::new(),
        (true, false) => message.to_string(),
        (false, true) => title.to_string(),
        (false, false) => format!("{title}: {message}"),
    }
}

