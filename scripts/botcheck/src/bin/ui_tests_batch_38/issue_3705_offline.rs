use super::issue_3705_client::sheet_hash;
use super::issue_3705_harness::{fixture, normalized_hash};
use super::issue_3705_world::World;
use crate::support::require_text;
use serde_json::{json, Value};

fn server_value(world: &mut World, id: &str, ws: usize, row: i64, col: i64) -> String {
    let dump = world.server.dump("checker", id);
    let cell = dump
        .get("worksheets")
        .and_then(Value::as_array)
        .and_then(|items| items.get(ws))
        .and_then(|worksheet| worksheet.get("data"))
        .and_then(|data| data.get(&format!("{row},{col}")))
        .cloned()
        .unwrap_or_else(|| json!({}));
    let formula = cell.get("formula").and_then(Value::as_str).unwrap_or("");
    if !formula.is_empty() {
        return formula.to_string();
    }
    match cell.get("value") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn paste(world: &mut World, id: &str, row: i64, col: i64, values: &[&str]) {
    let mut changes = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let r = row + (index as i64) / 3;
        let c = col + (index as i64) % 3;
        let key = format!("{r},{c}");
        let before = world.client(id).cell_text(r, c);
        changes.push((key, Some(before), Some((*value).to_string())));
        world.write(id, r, c, Some((*value).to_string()), true);
    }
    world.client_mut(id).engine.note_bulk(changes);
}

#[test]
fn five_editors_offline_regression() {
    let source = crate::support::suite("tests/issue_3705_sheet_five_editors_offline.js");
    for marker in [
        "five independent editors",
        "offline_replay",
        "closeDuringSave",
        "row insert/undo has no sheet UI",
    ] {
        require_text(&source, marker, "sheet offline regression harness");
    }
    let mut seed = fixture();
    seed["acl"]["observer-3705"] = json!("viewer");
    let fixture_hash = normalized_hash(&seed);
    assert!(!fixture_hash.is_empty());
    let mut world = World::new(seed.clone());
    let saved_id = "wb-3705-five-editors";
    let ids = [
        ("alice-3705", "Alice"),
        ("bob-3705", "Bob"),
        ("carol-3705", "Carol"),
        ("dave-3705", "Dave"),
        ("erin-3705", "Erin"),
        ("observer-3705", "Olga"),
    ];
    for (id, name) in ids {
        world.add_client(id, name, false);
    }

    // 1. Cold opens, presence, cookie-only socket identity and scratch.
    for (id, _) in ids {
        let workbook = world.server.load(id, saved_id);
        world.client_mut(id).seed(&workbook);
        world.init_client(id, saved_id);
    }
    assert_eq!(world.server.metrics.materializations, 1, "five cold opens materialize once");
    assert_eq!(world.server.sessions.len(), 1, "one live session for saved id");
    assert_eq!(world.server.metrics.loads, 6, "each editor loaded once");
    for (id, _) in ids {
        assert_eq!(world.client(id).doc_id.as_deref(), Some(saved_id));
        assert!(world.client(id).connected, "{id} collaboration socket open");
    }
    assert_eq!(world.client("alice-3705").presence_len(), 5, "Alice sees other five identities");

    world.add_client("cookie-3705", "Cookie", true);
    world.init_client("cookie-3705", saved_id);
    assert!(world.client("cookie-3705").connected, "cookie-only session connects");
    assert!(
        !world.client("cookie-3705").last_socket_url.contains("token="),
        "no token in WS URL when cookie is credential"
    );
    assert!(
        world.client("alice-3705").last_socket_url.contains("token=test-token"),
        "legacy readable token still passed outside cookie domain"
    );
    world.disconnect_client("cookie-3705");

    let scratch_a = world.server.scratch("alice-3705");
    let scratch_b = world.server.scratch("bob-3705");
    assert_eq!(scratch_a["id"], "current");
    assert_eq!(scratch_b["id"], "current");
    assert_ne!(scratch_a["name"], scratch_b["name"], "scratch namespace private per user");
    assert_eq!(world.server.metrics.scratch_sessions, 2);
    assert_eq!(world.server.store.workbook["id"], saved_id);
    let denied = world.write("observer-3705", 0, 2, Some("observer-write".to_string()), false);
    assert_eq!(denied.get("ok").and_then(Value::as_bool), Some(false));
    assert_eq!(denied.get("error").and_then(Value::as_str), Some("forbidden"));
    assert_eq!(server_value(&mut world, saved_id, 0, 2, 0), "seed-a");
    assert_eq!(world.client("observer-3705").grid_value(2, 0), "seed-a");

    // 2. A edits inputs, B changes formulas.
    let a1 = world.write("alice-3705", 0, 0, Some("10".to_string()), false);
    let a2 = world.write("alice-3705", 1, 0, Some("20".to_string()), false);
    assert_eq!(a1["ok"], true);
    assert_eq!(a2["ok"], true);
    assert!(a2["seq"].as_i64() > a1["seq"].as_i64(), "A revisions increase");
    assert_eq!(server_value(&mut world, saved_id, 0, 0, 0), "10");
    assert_eq!(server_value(&mut world, saved_id, 0, 1, 0), "20");
    let b1 = world.write("bob-3705", 0, 1, Some("=A1*2".to_string()), false);
    let b2 = world.write("bob-3705", 1, 1, Some("=A1+A2".to_string()), false);
    let accepted = [
        a1["seq"].as_i64().unwrap_or(0),
        a2["seq"].as_i64().unwrap_or(0),
        b1["seq"].as_i64().unwrap_or(0),
        b2["seq"].as_i64().unwrap_or(0),
    ];
    for index in 1..accepted.len() {
        assert!(accepted[index] > accepted[index - 1], "unique strictly increasing seqs");
    }
    assert_eq!(b1["ok"], true);
    assert_eq!(b2["ok"], true);
    let dump = world.server.dump("checker", saved_id);
    let cell1 = &dump["worksheets"][0]["data"]["0,1"];
    assert_eq!(cell1["formula"], "=A1*2");
    assert_eq!(cell1["value"], "20");
    let cell2 = &dump["worksheets"][0]["data"]["1,1"];
    assert_eq!(cell2["formula"], "=A1+A2");
    assert_eq!(cell2["value"], "30");
    assert_eq!(world.client("alice-3705").grid_value(0, 1), "=A1*2");

    // 3. C pastes a range.
    paste(&mut world, "carol-3705", 2, 0, &["p1", "p2", "p3"]);
    for (index, value) in ["p1", "p2", "p3"].iter().enumerate() {
        assert_eq!(server_value(&mut world, saved_id, 0, 2, index as i64), *value);
        assert_eq!(world.client("alice-3705").grid_value(2, index as i64), *value);
    }
    let undo_depth = world
        .client_mut("carol-3705")
        .engine
        .undo_depth("carol-3705");
    assert!(undo_depth >= 1, "C paste is one per-author undo group");

    // 4. D drives row-shift anchors.
    let anchor = world
        .client_mut("dave-3705")
        .engine
        .create_anchor(0, 3, 1);
    world.client_mut("dave-3705").engine.insert_rows(0, 0, 1);
    let shifted = world.client("dave-3705").engine.resolve_anchor(anchor);
    assert_eq!(shifted.map(|(_, row, _)| row), Some(4), "insert shifts stable anchor");
    world.client_mut("dave-3705").engine.delete_rows(0, 0, 1);
    let restored = world.client("dave-3705").engine.resolve_anchor(anchor);
    assert_eq!(restored.map(|(_, row, _)| row), Some(3), "delete returns anchor");

    // 5. E edits worksheet 1 without painting Alice's tab 0.
    let workbook_e = world.reload("erin-3705");
    world.client_mut("erin-3705").switch_tab(1, &workbook_e);
    let tab_edit = world.write(
        "erin-3705",
        0,
        0,
        Some("summary-tab-edit".to_string()),
        false,
    );
    assert_eq!(tab_edit["ok"], true);
    assert_eq!(server_value(&mut world, saved_id, 1, 0, 0), "summary-tab-edit");
    assert_eq!(world.client("alice-3705").grid_value(0, 0), "10");
    assert_eq!(world.client("alice-3705").grid_value(0, 1), "=A1*2");

    // 6. Per-author undo never reverts a peer.
    world.write("alice-3705", 4, 0, Some("A-undo".to_string()), false);
    world.write("bob-3705", 4, 1, Some("B-undo".to_string()), false);
    let ack_a = world.undo("alice-3705");
    assert_eq!(ack_a["msg_type"], "undo_ack");
    assert_eq!(world.client("alice-3705").grid_value(0, 0), "10");
    assert_eq!(world.client("alice-3705").grid_value(4, 0), "");
    assert_eq!(world.client("bob-3705").grid_value(4, 1), "B-undo");
    let ack_b = world.undo("bob-3705");
    assert_eq!(ack_b["msg_type"], "undo_ack");
    assert_eq!(world.client("bob-3705").grid_value(4, 1), "");
    world.write("alice-3705", 4, 2, Some("A-guard".to_string()), false);
    world.write("bob-3705", 4, 2, Some("B-wins".to_string()), false);
    let guard = world.undo("alice-3705");
    assert_eq!(guard["msg_type"], "undo_refused");
    assert_eq!(guard["reason"], "overwritten");
    assert_eq!(server_value(&mut world, saved_id, 0, 4, 2), "B-wins");

    // 7. Two stale writes: take theirs and keep mine.
    let stale_base = world.client("bob-3705").version.cursor(saved_id);
    world.write("alice-3705", 3, 0, Some("A-first".to_string()), false);
    world.client_mut("bob-3705").version.reset(saved_id, stale_base);
    let stale_one = world.write("bob-3705", 3, 0, Some("B-loses".to_string()), false);
    assert_eq!(stale_one["stale"], true);
    assert_eq!(stale_one["conflict"]["current_actor"], "alice-3705");
    assert_eq!(stale_one["conflict"]["current_value"], "A-first");
    let took = world
        .click_conflict("bob-3705", "Take theirs")
        .expect("Take theirs offered");
    assert_eq!(took.kind, "take");
    assert_eq!(server_value(&mut world, saved_id, 0, 3, 0), "A-first");
    assert_eq!(world.client("bob-3705").grid_value(3, 0), "A-first");

    let keep_base = world.client("bob-3705").version.cursor(saved_id);
    world.write("alice-3705", 3, 1, Some("A-second".to_string()), false);
    world.client_mut("bob-3705").version.reset(saved_id, keep_base);
    let stale_two = world.write("bob-3705", 3, 1, Some("B-second".to_string()), false);
    assert_eq!(stale_two["stale"], true);
    let kept = world
        .click_conflict("bob-3705", "Keep mine")
        .expect("Keep mine offered");
    assert_eq!(kept.kind, "keep");
    let kept_result = kept.result.clone().unwrap_or_else(|| json!({}));
    assert_ne!(kept_result["ok"], false);
    assert_eq!(server_value(&mut world, saved_id, 0, 3, 1), "B-second");
    assert!(
        kept_result["seq"].as_i64() > stale_two["conflict"]["current_seq"].as_i64(),
        "rebased revision newer than rejected base"
    );
    assert_eq!(world.client("alice-3705").grid_value(3, 1), "B-second");

    // 8. E disconnects, edits offline, reconnects with pending intent.
    world.block_client("erin-3705", true);
    world.drop_client("erin-3705", 1006, "deterministic disconnect");
    assert!(!world.client("erin-3705").connected, "E is disconnected");
    world.offline_edit("erin-3705", 0, 1, "offline-intent");
    let workbook_c = world.reload("carol-3705");
    world.client_mut("carol-3705").switch_tab(1, &workbook_c);
    world.write("carol-3705", 0, 1, Some("peer-online".to_string()), false);
    assert_eq!(server_value(&mut world, saved_id, 1, 0, 1), "peer-online");
    assert_eq!(world.client("alice-3705").grid_value(0, 1), "=A1*2");
    assert_eq!(world.client("erin-3705").engine.queue_size(), 1);
    world.advance("erin-3705", 29000);
    assert!(!world.client("erin-3705").connected, "stays offline through backoff window");
    world.block_client("erin-3705", false);
    world.advance("erin-3705", 2000);
    assert!(world.client("erin-3705").connected, "reconnects after blocked backoff");
    assert_eq!(world.client("erin-3705").engine.queue_size(), 0, "offline queue flushed");
    assert_eq!(server_value(&mut world, saved_id, 1, 0, 1), "offline-intent");
    assert_eq!(world.client("erin-3705").grid_value(0, 1), "offline-intent");
    assert_eq!(world.client("carol-3705").grid_value(0, 1), "offline-intent");
    assert_eq!(world.server.metrics.replays, 1, "one batched offline_replay frame");

    // 9. Durable save, identity, restart handoff, independent reader.
    let stale_snapshot = world.reload("alice-3705");
    let workbook_c2 = world.reload("carol-3705");
    world.client_mut("carol-3705").switch_tab(0, &workbook_c2);
    world.write(
        "carol-3705",
        7,
        0,
        Some("newer-than-snapshot".to_string()),
        false,
    );
    let save_reply = world
        .server
        .save("alice-3705", saved_id, Some("Five editors"));
    assert_eq!(server_value(&mut world, saved_id, 0, 7, 0), "newer-than-snapshot");
    assert_ne!(
        normalized_hash(&world.server.dump("checker", saved_id)),
        normalized_hash(&stale_snapshot)
    );
    assert_eq!(save_reply["id"], saved_id);
    assert_eq!(world.server.store.workbook["id"], saved_id);
    assert!(!world.server.sessions.contains_key("current"));
    let durable_before_restart = normalized_hash(&world.server.store.workbook);
    let durable_version = world.server.store.oplog_version;
    let scenario_metrics = world.server.metrics.clone();
    assert_eq!(scenario_metrics.materializations, 1);
    assert_eq!(scenario_metrics.scratch_sessions, 2);
    assert_eq!(scenario_metrics.accepted, 19);
    assert_eq!(scenario_metrics.stale, 2);
    assert_eq!(scenario_metrics.replays, 1);
    assert_eq!(scenario_metrics.undo, 2);
    assert!(scenario_metrics.saves >= 1);

    world.restart();
    for (id, _) in ids {
        world.advance(id, 6000);
    }
    for (id, _) in ids {
        assert!(world.client(id).connected, "{id} reconnects after restart");
    }
    assert_eq!(world.server.metrics.materializations, 1);
    assert!(world.server.store.oplog_version >= durable_version);
    assert_eq!(normalized_hash(&world.server.store.workbook), durable_before_restart);
    assert_eq!(
        normalized_hash(&world.server.dump("independent-reader", saved_id)),
        durable_before_restart
    );
    let reader = world.server.dump("independent-reader", saved_id);
    assert_eq!(reader["comments"].as_array().map(|items| items.len()), Some(1));
    assert_eq!(reader["comments"][0]["text"], "seed comment");
    assert_eq!(reader["worksheets"][0]["data"]["0,0"]["style"]["bold"], true);

    for (id, _) in ids {
        let workbook = world.reload(id);
        world.client_mut(id).switch_tab(0, &workbook);
        assert_eq!(
            world.client(id).grid.grid_hash(),
            sheet_hash(&workbook, 0),
            "{id} converges on worksheet 0 after restart"
        );
        world.client_mut(id).switch_tab(1, &workbook);
        assert_eq!(
            world.client(id).grid.grid_hash(),
            sheet_hash(&workbook, 1),
            "{id} converges on worksheet 1 after restart"
        );
    }

    // 10. Ack/durability boundary and dirty close.
    let workbook_a = world.reload("alice-3705");
    world.client_mut("alice-3705").switch_tab(0, &workbook_a);
    let after_checkpoint = world.write(
        "alice-3705",
        9,
        0,
        Some("acked-before-durable".to_string()),
        false,
    );
    assert_eq!(after_checkpoint["ok"], true);
    assert_eq!(server_value(&mut world, saved_id, 0, 9, 0), "acked-before-durable");
    let store_before_crash = normalized_hash(&world.server.store.workbook);
    world.restart();
    let after_crash = world.server.dump("independent-reader", saved_id);
    assert_eq!(normalized_hash(&after_crash), store_before_crash);
    let uncheckpointed = after_crash["worksheets"][0]["data"]["9,0"]
        .get("value")
        .cloned()
        .unwrap_or(Value::Null);
    assert_ne!(uncheckpointed, json!("acked-before-durable"));
    world
        .server
        .update_cell("alice-3705", saved_id, 0, 9, 1, Some("dirty-close".to_string()), None, false);
    let close_before = normalized_hash(&world.server.store.workbook);
    let closed = world.server.close_during_save(saved_id);
    assert_eq!(closed["skipped"], true);
    assert_eq!(normalized_hash(&world.server.store.workbook), close_before);
}
