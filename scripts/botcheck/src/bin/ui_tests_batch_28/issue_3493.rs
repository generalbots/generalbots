use super::util::{read, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone)]
struct MemItem {
    id: String,
    kind: String,
    content: String,
    source: String,
    pinned: bool,
    created_at: String,
    updated_at: String,
}

fn fixture_items() -> Vec<MemItem> {
    vec![
        MemItem {
            id: "m1".to_string(),
            kind: "fact".to_string(),
            content: "First memory".to_string(),
            source: "manual".to_string(),
            pinned: false,
            created_at: "2026-12-13T10:00:00Z".to_string(),
            updated_at: "2026-12-13T10:00:00Z".to_string(),
        },
        MemItem {
            id: "m2".to_string(),
            kind: "preference".to_string(),
            content: "Second memory".to_string(),
            source: "conversation:s1".to_string(),
            pinned: false,
            created_at: "2026-12-13T11:00:00Z".to_string(),
            updated_at: "2026-12-13T11:00:00Z".to_string(),
        },
    ]
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

struct MemoryEnv {
    items: Vec<MemItem>,
    selected_id: Option<String>,
    draft: String,
    forgetting: bool,
    saving: bool,
    detail_state: String,
    detail_inner_html: String,
    detail_text_value: String,
    list_inner_html: String,
    mem_state_text: String,
    mem_state_error: bool,
    compare_hidden: bool,
    compare_before: String,
    compare_after: String,
    list_fail: bool,
    save_fail: bool,
    delete_deferred: bool,
    delete_resolved: bool,
    removed_m1: bool,
    fetch_seen: String,
    session_storage: BTreeMap<String, String>,
    listener_counts: BTreeMap<String, usize>,
    bound_state_click: bool,
    bound_review: bool,
    bound_modals: bool,
}

impl MemoryEnv {
    fn new_empty() -> Self {
        let mut env = Self {
            items: Vec::new(),
            selected_id: None,
            draft: String::new(),
            forgetting: false,
            saving: false,
            detail_state: String::new(),
            detail_inner_html: String::new(),
            detail_text_value: String::new(),
            list_inner_html: String::new(),
            mem_state_text: String::new(),
            mem_state_error: false,
            compare_hidden: true,
            compare_before: String::new(),
            compare_after: String::new(),
            list_fail: false,
            save_fail: false,
            delete_deferred: false,
            delete_resolved: false,
            removed_m1: false,
            fetch_seen: String::new(),
            session_storage: BTreeMap::new(),
            listener_counts: BTreeMap::new(),
            bound_state_click: false,
            bound_review: false,
            bound_modals: false,
        };
        env.attach_modules();
        env.render_detail();
        env
    }

    fn boot_ok() -> Self {
        let mut env = Self::new_empty();
        env.load_items();
        env
    }

    fn boot_failed() -> Self {
        let mut env = Self::new_empty();
        env.list_fail = true;
        env.load_items();
        env
    }

    fn attach_modules(&mut self) {
        if !self.bound_state_click {
            self.bound_state_click = true;
            *self.listener_counts.entry("click".to_string()).or_insert(0) += 1;
        }
        if !self.bound_review {
            self.bound_review = true;
            self.add_listener("input");
            self.add_listener("keydown");
            self.add_listener("gb:deep-link");
        }
        if !self.bound_modals {
            self.bound_modals = true;
            self.add_listener("click");
            self.add_listener("keydown");
        }
    }

    fn add_listener(&mut self, kind: &str) {
        *self.listener_counts.entry(kind.to_string()).or_insert(0) += 1;
    }

    fn reopen(&mut self) {
        self.attach_modules();
        self.load_items();
    }

    fn stored_selection(&self) -> String {
        self.session_storage
            .get("gb-memory-selected-id")
            .cloned()
            .unwrap_or_default()
    }

    fn store_selection(&mut self, id: Option<&str>) {
        match id {
            Some(value) if !value.is_empty() => {
                self.session_storage
                    .insert("gb-memory-selected-id".to_string(), value.to_string());
            }
            _ => {
                self.session_storage.remove("gb-memory-selected-id");
            }
        }
    }

    fn selected_item(&self) -> Option<MemItem> {
        let wanted = self.selected_id.as_deref()?;
        self.items.iter().find(|item| item.id == wanted).cloned()
    }

    fn set_state(&mut self, message: &str, is_error: bool) {
        self.mem_state_text = message.to_string();
        self.mem_state_error = is_error;
    }

    fn update_compare(&mut self) {
        let Some(item) = self.selected_item() else {
            return;
        };
        let original = item.content.clone();
        let draft = self.draft.clone();
        let changed = original != draft;
        self.compare_hidden = !changed;
        self.compare_before = original;
        self.compare_after = draft;
    }

    fn render_detail(&mut self) {
        let Some(item) = self.selected_item() else {
            self.detail_state = "empty".to_string();
            self.detail_inner_html =
                "<div class=\"mem-detail-empty\" role=\"status\">Select a memory to review it.</div>"
                    .to_string();
            self.detail_text_value.clear();
            self.compare_hidden = true;
            return;
        };
        if self.forgetting {
            self.detail_state = "forgetting".to_string();
        } else if self.saving {
            self.detail_state = "saving".to_string();
        } else {
            self.detail_state = "ready".to_string();
        }
        self.detail_text_value = self.draft.clone();
        self.detail_inner_html = format!(
            "<textarea id=\"mem-detail-text\">{}</textarea>",
            escape_html(&self.draft)
        );
        let _ = item;
        self.update_compare();
    }

    fn render_list(&mut self) {
        if self.list_fail && self.items.is_empty() {
            self.list_inner_html = "<div class=\"mem-empty error\" role=\"status\">Could not load memories. This is not an empty list; try again.</div>".to_string();
            return;
        }
        if self.items.is_empty() {
            self.list_inner_html =
                "<div class=\"mem-empty\" role=\"status\">Nothing remembered yet.</div>".to_string();
            return;
        }
        let mut html = String::new();
        for item in &self.items {
            html.push_str(&format!(
                "<button data-mem-row=\"{}\" data-kind=\"{}\" data-source=\"{}\" data-pinned=\"{}\" data-created=\"{}\" data-updated=\"{}\">{}</button>",
                escape_html(&item.id),
                escape_html(&item.kind),
                escape_html(&item.source),
                item.pinned,
                escape_html(&item.created_at),
                escape_html(&item.updated_at),
                escape_html(&item.content)
            ));
        }
        self.list_inner_html = html;
    }

    fn render_all(&mut self) {
        self.render_list();
        self.render_detail();
    }

    fn load_items(&mut self) {
        if self.list_fail {
            self.list_inner_html = "<div class=\"mem-empty error\" role=\"status\">Could not load memories. This is not an empty list; try again.</div>".to_string();
            self.set_state("Failed to load memories: offline", true);
            self.render_detail();
            return;
        }
        let mut page = fixture_items();
        if self.removed_m1 {
            page.retain(|item| item.id != "m1");
        }
        self.items = page;
        let preferred = self.stored_selection();
        let has = |items: &[MemItem], id: &str| items.iter().any(|item| item.id == id);
        let resolved = if !preferred.is_empty() && has(&self.items, &preferred) {
            Some(preferred.clone())
        } else if let Some(current) = &self.selected_id {
            if has(&self.items, current) {
                Some(current.clone())
            } else {
                self.items.first().map(|item| item.id.clone())
            }
        } else {
            self.items.first().map(|item| item.id.clone())
        };
        self.selected_id = resolved;
        let selected = self.selected_id.clone();
        self.store_selection(selected.as_deref());
        if let Some(item) = self.selected_item() {
            self.draft = item.content.clone();
        } else {
            self.draft.clear();
        }
        self.set_state("", false);
        self.render_all();
    }

    fn select(&mut self, id: &str) {
        let Some(item) = self.items.iter().find(|item| item.id == id).cloned() else {
            return;
        };
        self.selected_id = Some(item.id.clone());
        self.draft = item.content.clone();
        self.store_selection(Some(&item.id));
        self.render_all();
    }

    fn cancel(&mut self) {
        let Some(item) = self.selected_item() else {
            return;
        };
        self.draft = item.content.clone();
        self.set_state("", false);
        self.render_detail();
    }

    fn save_draft(&mut self) {
        let Some(item) = self.selected_item() else {
            return;
        };
        if self.saving {
            return;
        }
        let next = self.draft.trim().to_string();
        if next.is_empty() {
            self.set_state("Content is required.", true);
            return;
        }
        if next == item.content.trim() {
            self.draft = item.content.clone();
            self.set_state("", false);
            self.render_detail();
            return;
        }
        self.saving = true;
        self.detail_state = "saving".to_string();
        self.set_state("Saving…", false);
        if self.save_fail {
            self.saving = false;
            self.set_state("Save failed: offline", true);
            self.render_detail();
            return;
        }
        if let Some(entry) = self.items.iter_mut().find(|entry| entry.id == item.id) {
            entry.content = next;
        }
        self.draft = self
            .selected_item()
            .map(|entry| entry.content)
            .unwrap_or_default();
        self.saving = false;
        self.set_state("Memory saved.", false);
        self.render_all();
    }

    fn forget_selected(&mut self) {
        let Some(item) = self.selected_item() else {
            return;
        };
        if self.forgetting {
            return;
        }
        if self.delete_deferred && !self.delete_resolved {
            self.forgetting = true;
            self.detail_state = "forgetting".to_string();
            self.set_state("Removing…", false);
            return;
        }
        self.finish_forget(&item.id);
    }

    fn finish_forget(&mut self, id: &str) {
        let index = self
            .items
            .iter()
            .position(|entry| entry.id == id)
            .unwrap_or(0);
        self.items.retain(|entry| entry.id != id);
        let next = if self.items.is_empty() {
            None
        } else {
            let bounded = index.min(self.items.len() - 1);
            Some(self.items[bounded].clone())
        };
        self.selected_id = next.as_ref().map(|entry| entry.id.clone());
        self.draft = next
            .as_ref()
            .map(|entry| entry.content.clone())
            .unwrap_or_default();
        self.forgetting = false;
        let selected = self.selected_id.clone();
        self.store_selection(selected.as_deref());
        self.set_state("Memory forgotten.", false);
        self.render_all();
    }

    fn resolve_forget(&mut self) {
        self.delete_resolved = true;
        let Some(item) = self.selected_item() else {
            self.forgetting = false;
            return;
        };
        self.finish_forget(&item.id);
    }

    fn recheck(&mut self) -> bool {
        let Some(id) = self.selected_id.clone() else {
            return false;
        };
        self.fetch_seen = format!("/api/memory/items/{}", id);
        self.items.iter().any(|item| item.id == id)
    }
}

#[test]
fn issue_3493_memory_review_contract() {
    let mut env = MemoryEnv::boot_ok();
    env.select("m2");
    env.draft = "Edited text".to_string();
    env.update_compare();
    assert!(!env.compare_hidden);
    assert_eq!(env.compare_before, "Second memory");
    assert_eq!(env.compare_after, "Edited text");
    env.cancel();
    assert_eq!(env.draft, "Second memory");
    assert!(env.compare_hidden);
    assert_eq!(env.detail_text_value, "Second memory");

    let mut env = MemoryEnv::boot_ok();
    env.save_fail = true;
    env.draft = "Draft kept".to_string();
    env.save_draft();
    assert_eq!(env.draft, "Draft kept");
    assert_eq!(env.items[0].content, "First memory");
    assert!(Regex::new("Save failed")
        .map(|re| re.is_match(&env.mem_state_text))
        .unwrap_or(false));
    assert_eq!(env.detail_text_value, "Draft kept");
    env.save_fail = false;
    env.save_draft();
    assert_eq!(env.items[0].content, "Draft kept");
    assert!(Regex::new("Memory saved")
        .map(|re| re.is_match(&env.mem_state_text))
        .unwrap_or(false));

    let mut env = MemoryEnv::boot_ok();
    env.delete_deferred = true;
    env.selected_id = Some("m1".to_string());
    env.draft = "First memory".to_string();
    env.forget_selected();
    assert_eq!(env.items.len(), 2);
    assert_eq!(env.detail_state, "forgetting");
    env.resolve_forget();
    assert_eq!(env.items.len(), 1);
    assert_eq!(env.items[0].id, "m2");
    assert_ne!(env.selected_id.as_deref(), Some("m1"));
    env.removed_m1 = true;
    env.load_items();
    assert!(!env.items.iter().any(|item| item.id == "m1"));

    let mut env = MemoryEnv::boot_failed();
    assert!(Regex::new("not an empty list")
        .map(|re| re.is_match(&env.list_inner_html))
        .unwrap_or(false));
    assert!(!Regex::new("No memories match")
        .map(|re| re.is_match(&env.list_inner_html))
        .unwrap_or(false));
    assert!(env.mem_state_error);

    let mut env = MemoryEnv::boot_ok();
    env.select("m2");
    let listeners_before = env.listener_counts.clone();
    env.reopen();
    assert_eq!(env.selected_id.as_deref(), Some("m2"));
    assert_eq!(env.stored_selection(), "m2");
    assert_eq!(env.listener_counts, listeners_before);
    assert!(Regex::new("Second memory")
        .map(|re| re.is_match(&env.detail_inner_html))
        .unwrap_or(false));

    let mut env = MemoryEnv::boot_ok();
    env.selected_id = Some("m2".to_string());
    assert!(env.recheck());
    assert_eq!(env.fetch_seen, "/api/memory/items/m2");
    env.selected_id = Some("gone".to_string());
    assert!(!env.recheck());

    let html = read("botui/ui/suite/memory/memory.html");
    assert!(html.contains("/suite/memory/memory-review.js"));
    assert!(
        html.find("memory-state.js").unwrap_or(usize::MAX)
            < html.find("memory-review.js").unwrap_or(usize::MAX)
    );
    assert!(
        html.find("memory-review.js").unwrap_or(usize::MAX)
            < html.find("memory-modals.js").unwrap_or(usize::MAX)
    );
    let css = read("botui/ui/suite/memory/memory-review.css");
    assert!(css.contains("@container (max-width: 680px)"));
    let api = read("botserver/crates/botmemory/src/api.rs");
    assert!(api.contains("get(get_item)"));
    assert!(api.contains("async fn get_item"));
    let store = read("botserver/crates/botmemory/src/store.rs");
    assert!(store.contains("pub fn get_visible"));
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in [
            "memory-saving",
            "memory-forgetting",
            "memory-import-failed",
            "memory-import-invalid-file",
            "memory-export-failed",
        ] {
            assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
        }
    }
}
