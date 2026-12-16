//! Workspace-scoped Learn content drafts kept by the console.
//!
//! Course records, lessons, enrollments and completions are durable in the
//! `learn_*` tables; the simple creator content items keep their existing
//! response shape while being isolated by workspace and owner.

use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Clone)]
struct ContentItem {
    workspace: Option<Uuid>,
    owner: Uuid,
    value: Value,
}

static CONTENT_ITEMS: OnceLock<Mutex<Vec<ContentItem>>> = OnceLock::new();

fn with_items<T>(work: impl FnOnce(&mut Vec<ContentItem>) -> T) -> T {
    let lock = CONTENT_ITEMS.get_or_init(|| Mutex::new(Vec::new()));
    match lock.lock() {
        Ok(mut guard) => work(&mut guard),
        Err(poisoned) => work(&mut poisoned.into_inner()),
    }
}

pub fn save_content(
    workspace: Option<Uuid>,
    user_id: Uuid,
    title: String,
    description: Option<String>,
    content_type: Option<String>,
    status: Option<String>,
) -> Value {
    let item = json!({
        "id": Uuid::new_v4(),
        "title": title,
        "description": description,
        "type": content_type.unwrap_or_else(|| "lesson".to_string()),
        "status": status.unwrap_or_else(|| "draft".to_string()),
        "created_at": chrono::Utc::now(),
    });
    with_items(|items| {
        items.push(ContentItem {
            workspace,
            owner: user_id,
            value: item.clone(),
        });
    });
    item
}

pub fn list_content(workspace: Option<Uuid>, user_id: Uuid) -> Vec<Value> {
    with_items(|items| {
        items
            .iter()
            .filter(|item| item.owner == user_id && item.workspace == workspace)
            .map(|item| item.value.clone())
            .collect()
    })
}
