//! Catalog and resolver tests for `issue3555.rs`.

use super::{ids_in, product_list, registry_block, Compat};
use crate::apps_ui::batch_33::batch_common::common::repo_root;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn client_and_server_catalogs_carry_the_same_stable_id_set() {
    let client = ids_in(&registry_block());
    let server_text = format!(
        "{}\n{}",
        crate::apps_ui::batch_33::batch_common::common::read_repo("botserver/src/apps/registry/entries.rs"),
        crate::apps_ui::batch_33::batch_common::common::read_repo("botserver/src/apps/registry/entries_extra.rs")
    );
    let server = ids_in(&server_text);
    let client_set: BTreeSet<String> = client.iter().cloned().collect();
    let server_set: BTreeSet<String> = server.iter().cloned().collect();
    assert_eq!(client.len(), client_set.len(), "duplicate client registry ids");
    assert_eq!(server.len(), server_set.len(), "duplicate server registry ids");
    let only_client: Vec<&String> = client.iter().filter(|id| !server_set.contains(*id)).collect();
    let only_server: Vec<&String> = server.iter().filter(|id| !client_set.contains(*id)).collect();
    assert!(only_client.is_empty(), "client-only ids: {only_client:?}");
    assert!(only_server.is_empty(), "server-only ids: {only_server:?}");
    assert!(client_set.len() > 60, "catalog unexpectedly small: {}", client_set.len());
}

#[test]
fn product_profiles_classify_same_surviving_ids_exactly_once() {
    let client: BTreeSet<String> = ids_in(&registry_block()).into_iter().collect();
    for file in ["botserver/.product", "botserver/.product.desktop-local"] {
        let text = crate::apps_ui::batch_33::batch_common::common::read_repo(file);
        let mut all = product_list(&text, "apps");
        all.extend(product_list(&text, "preview_apps"));
        all.extend(product_list(&text, "hidden_apps"));
        let mut seen = BTreeSet::new();
        for id in all {
            assert!(seen.insert(id.clone()), "{file} classifies {id} twice");
            assert!(client.contains(&id) || id == "sources", "{file} names unknown id {id}");
        }
        for id in &client {
            if id == "about" || id == "settings" || id == "auth" {
                continue;
            }
            assert!(seen.contains(id), "{file} does not classify registry app {id}");
        }
    }
}

#[test]
fn host_only_routes_point_only_at_permitted_destinations() {
    let mut compat = Compat::load();
    let ids: BTreeSet<String> = compat.registry_ids.clone();
    let surface = |compat: &mut Compat, id: &str| compat.resolve_app_id(id, &BTreeMap::new(), "test");

    assert_eq!(surface(&mut compat, "clock").status, "registered");
    assert_eq!(surface(&mut compat, "auth").id, "settings");
    assert_eq!(surface(&mut compat, "assistant").id, "chat");
    assert_eq!(surface(&mut compat, "widgets").id, "clock");
    let dashboards = surface(&mut compat, "dashboards");
    assert_eq!(dashboards.status, "host-only");
    assert_eq!(dashboards.url.as_deref(), Some("/suite/dashboards/dashboards.html"));
    assert_eq!(surface(&mut compat, "ghost-id").status, "unknown");
    assert!(compat.unmatched_app_ids().iter().any(|key| key.as_str() == "test:ghost-id"));

    let routes = compat.host_only.clone();
    for (id, route) in routes {
        if let Some(app) = &route.app {
            assert!(ids.contains(app), "host-only {id} targets missing app {app}");
        }
        if let Some(url) = &route.url {
            assert!(url.starts_with("/suite/"), "host-only {id} has a suite URL");
            assert!(
                repo_root().join("botui/ui").join(url.trim_start_matches('/')).exists(),
                "host-only {id} URL exists"
            );
        }
        assert!(
            route.app.is_some() != route.url.is_some(),
            "host-only {id} names exactly one destination"
        );
    }
}

#[test]
fn stored_pins_keep_live_ids_and_drop_unknown_ids() {
    let mut compat = Compat::load();
    let stored = vec![
        json!({"kind": "app", "appId": "campaigns"}),
        json!({"kind": "app", "appId": "clock"}),
        json!({"kind": "app", "appId": "ghost-pin"}),
    ];
    let pins: Vec<Value> = stored
        .into_iter()
        .filter_map(|item| compat.migrate_pinned_item(item))
        .collect();
    let app_ids: Vec<String> = pins
        .iter()
        .filter(|pin| pin.get("kind").and_then(Value::as_str) == Some("app"))
        .filter_map(|pin| pin.get("appId").and_then(Value::as_str).map(str::to_string))
        .collect();
    for expected in ["campaigns", "clock"] {
        assert!(
            app_ids.iter().any(|id| id.as_str() == expected),
            "missing pin for {expected}"
        );
    }
    assert!(!app_ids.iter().any(|id| id.as_str() == "ghost-pin"));
    for id in &app_ids {
        assert!(compat.registry_ids.contains(id), "pin has no registry entry: {id}");
    }
    assert!(compat.unmatched_app_ids().iter().any(|key| key.as_str() == "pin:ghost-pin"));
}
