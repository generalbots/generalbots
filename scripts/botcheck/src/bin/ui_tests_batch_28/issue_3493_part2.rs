use super::*;
use regex::Regex;
use super::super::util::{read, LOCALES};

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
