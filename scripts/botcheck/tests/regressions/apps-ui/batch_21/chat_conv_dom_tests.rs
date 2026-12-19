use crate::apps_ui::batch_21::batch_common::common::require;
use super::{Document, Env, Reply};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn dom_semantics_match_conversation_fixture() -> Result<(), String> {
    let mut doc = Document::new();
    let chrome = doc.create_element("div");
    let input = doc.create_element("input");
    doc.set_attribute(input, "id", "gbConvSearch");
    let list = doc.create_element("div");
    doc.set_attribute(list, "id", "chatConversations");
    doc.append_child(chrome, input);
    doc.append_child(chrome, list);
    doc.append_child(doc.body, chrome);
    let appended = doc.create_element("div");
    doc.append_child(doc.body, appended);
    let badge = doc.create_element("span");
    doc.class_add(badge, "chat-sidebar-conv-item");
    doc.append_child(list, badge);
    require(doc.get_element_by_id("gbConvSearch") == Some(input), "getElementById finds input")?;
    require(doc.ready_state == "complete" && doc.listeners.is_empty(), "document defaults")?;
    let chrome_node = &doc.nodes[chrome];
    require(
        chrome_node.value.is_empty()
            && !chrome_node.disabled
            && chrome_node.style.is_empty()
            && chrome_node.dataset.is_empty(),
        "element field defaults",
    )?;
    require(
        chrome_node.scroll_top == 0.0
            && chrome_node.client_height == 240.0
            && chrome_node.scroll_height == 240.0,
        "element scroll defaults",
    )?;
    require(doc.query_selector(doc.body, ".chat-sidebar-conv-item") == Some(badge), "class query")?;
    require(doc.query_selector(doc.body, "input#gbConvSearch") == Some(input), "compound selector")?;
    require(doc.query_selector_all(doc.body, "div").contains(&chrome), "tag query")?;
    require(!doc.descendants(chrome).contains(&chrome), "contains excludes self")?;
    require(doc.is_connected(list), "isConnected walks to body")?;
    let detached = doc.create_element("div");
    require(!doc.is_connected(detached), "detached node not connected")?;
    Ok(())
}

#[test]
fn dom_mutations_and_text_content_match_fixture() -> Result<(), String> {
    let mut doc = Document::new();
    let parent = doc.create_element("div");
    let first = doc.create_element("span");
    let second = doc.create_element("b");
    let third = doc.create_element("i");
    doc.append_child(parent, first);
    doc.append_child(parent, third);
    doc.insert_before(parent, second, Some(third));
    require(
        doc.nodes[parent].children == vec![first, second, third],
        "insertBefore places before reference",
    )?;
    require(doc.next_sibling(first) == Some(second), "nextSibling follows parent order")?;
    doc.set_text_content(parent, "hello");
    require(doc.text_content(parent) == "hello", "textContent setter clears children")?;
    doc.append_child(parent, second);
    doc.set_text_content(second, " world");
    require(doc.text_content(parent) == "hello world", "textContent concatenates children")?;
    doc.set_inner_html(parent, "<div>raw</div>");
    require(doc.nodes[parent].html == "<div>raw</div>", "innerHTML stored raw")?;
    require(doc.nodes[parent].children.is_empty(), "innerHTML clears children")?;
    require(doc.class_toggle(parent, "open", None), "toggle adds missing class")?;
    require(!doc.class_toggle(parent, "open", None), "toggle removes present class")?;
    doc.class_add(parent, "open");
    doc.class_remove(parent, "open");
    require(!doc.nodes[parent].class_contains("open"), "class remove")?;
    require(doc.first_element_child(parent).is_none(), "firstElementChild after clear")?;
    require(!doc.dispatch_event(parent, "click"), "no listener returns false")?;
    doc.add_event_listener(parent, "click");
    require(doc.dispatch_event(parent, "click"), "registered listener dispatches")?;
    doc.set_attribute(parent, "data-id", "42");
    require(doc.get_attribute(parent, "data-id") == Some("42"), "attribute roundtrip")?;
    doc.remove_child(parent, second);
    require(doc.nodes[second].parent_node.is_none(), "removeChild clears parent")?;
    Ok(())
}

#[test]
fn env_fetch_queue_timers_and_helpers_match_fixture() -> Result<(), String> {
    let doc = Document::new();
    let mut env = Env::new(doc);
    let first = env.fetch("/api/one")?;
    require(
        first["sessions"].as_array().map_or(false, |a| a.is_empty()),
        "empty default response",
    )?;
    env.reply(Reply::Json(json!({ "ok": true })));
    require(env.fetch("/api/two")?["ok"] == true, "scripted JSON reply")?;
    env.reply(Reply::Throw("boom".to_string()));
    let rejected = env.fetch("/api/three");
    require(rejected == Err("boom".to_string()), "scripted throw rejects")?;
    require(
        env.requests == vec!["/api/one".to_string(), "/api/two".to_string(), "/api/three".to_string()],
        "requests recorded in order",
    )?;
    env.dispatch_window_event("gb:changed", json!({ "id": 1 }));
    require(
        env.fire_events == vec!["gb:changed:{\"id\":1}".to_string()],
        "window event fired with detail",
    )?;
    let a = env.set_timeout(10);
    let b = env.set_timeout(20);
    env.clear_timeout(a);
    require(
        env.timers.len() == 1 && env.timers[0].id == b,
        "clearTimeout removes matching timer",
    )?;
    require(env.flush() == 1 && env.timers.is_empty(), "flush drains timers")?;
    let mut params = BTreeMap::new();
    params.insert("count".to_string(), "3".to_string());
    require(
        env.gbt("k", Some("Found {count} items"), &params) == "Found 3 items",
        "gbT interpolates params",
    )?;
    require(env.gbt("k", Some("Fallback"), &params) == "Fallback", "gbT fallback")?;
    require(
        env.format_date("2026-12-13T10:00:00Z") == "2026-12-13",
        "gbFormatDate slices ISO date",
    )?;
    require(env.token == "harness-token" && env.active_bot == "default", "sandbox defaults")?;
    require(
        env.localStorage.is_empty() && env.sessionStorage.is_empty(),
        "storage defaults",
    )?;
    require(
        env.location_href == "http://localhost:3000/default",
        "location default",
    )?;
    Ok(())
}
