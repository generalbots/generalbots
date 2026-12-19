use super::session_core::*;
use super::session_draft::*;
use super::support::{read_root_file, repo_root, MemoryStorage, Checker};
use serde_json::{json, Value};

fn seed_session_state(local: &mut MemoryStorage, session: &mut MemoryStorage) {
    for (k, v) in [
        ("gb_token", "legacy-local-token"),
        ("gb_access_token", "legacy-local-access"),
        ("token", "legacy-local-bare"),
        ("id_token", "legacy-local-id"),
        ("gb-access-token", "current-local-token"),
        ("gb-notifications-delivered", r#"{"row-1":1}"#),
        ("gb-offline-draft:doc-1", r#"{"c":"A secret draft","s":"o1|u1"}"#),
        ("gb-workspace-tabs", r#"{"tabs":[]}"#),
        ("gb-workspace-layout", "two-columns"),
        ("drive-bucket", "a.gborg"),
        ("drive-scope", "private"),
        ("gb_selected_bot", "bot-a"),
        ("currentOrganizationId", "o1"),
        ("gb_chat_default", "chat for A"),
        ("gb.vibe.closed", "panel"),
        ("slides_insert_recent", "deck-a"),
        ("gb-media-permission-mic", "granted"),
    ] {
        local.set_item(k, v);
    }
    for (k, v) in [
        ("gb_token", "legacy-session-token"),
        ("gb-access-token", "current-session-token"),
        ("gb-notifications-delivered", r#"{"row-2":1}"#),
        ("gb-offline-draft:doc-2", r#"{"c":"A session draft","s":"o1|u1"}"#),
        ("gb-chat_live", "live chat for A"),
        ("gb-workspace-tabs", r#"{"tabs":[]}"#),
    ] {
        session.set_item(k, v);
    }
}

fn assert_session_state_gone(
    c: &mut Checker,
    local: &MemoryStorage,
    session: &MemoryStorage,
    where_: &str,
) {
    for key in [
        "gb_token",
        "gb_access_token",
        "token",
        "id_token",
        "gb-access-token",
        "gb-notifications-delivered",
        "gb-workspace-tabs",
        "gb-workspace-layout",
        "drive-bucket",
        "drive-scope",
        "gb_selected_bot",
        "currentOrganizationId",
        "gb_chat_default",
        "gb.vibe.closed",
        "slides_insert_recent",
        "gb-media-permission-mic",
    ] {
        c.check(
            local.get_item(key).is_none(),
            &format!("{where_}: local {key} removed"),
        );
    }
    for key in [
        "gb_token",
        "gb-access-token",
        "gb-notifications-delivered",
        "gb-chat_live",
        "gb-workspace-tabs",
    ] {
        c.check(
            session.get_item(key).is_none(),
            &format!("{where_}: session {key} removed"),
        );
    }
    c.check(
        draft_keys(local).is_empty(),
        &format!("{where_}: no local draft survives"),
    );
    c.check(
        draft_keys(session).is_empty(),
        &format!("{where_}: no session draft survives"),
    );
}

pub fn run_purge() -> Checker {
    let mut c = Checker::default();
    let a = json!({"id": "u1", "org_id": "o1"});
    let b = json!({"id": "u2", "org_id": "o1"});
    let a_other_workspace = json!({"id": "u1", "org_id": "o2"});

    // session_isolation_purge.test.js fixtures
    // 1. User switch
    {
        let mut local = MemoryStorage::new(&[
            ("gb-theme", "dark"),
            ("gb-locale", "pt-BR"),
            ("gb-accent", "#123456"),
            ("gb_launcher_disabled_apps:o1:u1", r#"["mail"]"#),
            ("gb_launcher_disabled_apps", r#"["docs"]"#),
        ]);
        let mut session = MemoryStorage::new(&[]);
        let first = apply_identity(&mut local, &mut session, &a);
        c.check(!first.changed, "first identity claims the scope");
        seed_session_state(&mut local, &mut session);
        local.set_item("gb-user-settings:o1:u1:sidebar", "expanded");
        let result = apply_identity(&mut local, &mut session, &b);
        c.check(result.changed, "user switch is detected");
        c.check(result.previous == "o1|u1", "previous identity is reported");
        c.check(result.current == "o1|u2", "new identity is recorded");
        c.check(
            result.cleared.len() >= 20,
            "switch reports every scoped key it removed",
        );
        assert_session_state_gone(&mut c, &local, &session, "user switch");
        c.check(
            local.get_item("gb-theme").as_deref() == Some("dark"),
            "theme preference survives a switch",
        );
        c.check(
            local.get_item("gb-locale").as_deref() == Some("pt-BR"),
            "locale preference survives a switch",
        );
        c.check(
            local.get_item("gb-accent").as_deref() == Some("#123456"),
            "accent preference survives a switch",
        );
        c.check(
            local.get_item("gb_launcher_disabled_apps:o1:u1").as_deref() == Some(r#"["mail"]"#),
            "user setting namespaced by user id is preserved",
        );
        c.check(
            local.get_item("gb-user-settings:o1:u1:sidebar").as_deref() == Some("expanded"),
            "user settings namespace is preserved",
        );
        c.check(
            local.get_item("gb_launcher_disabled_apps").is_none(),
            "legacy user setting without a user id is removed",
        );
        c.check(
            local.get_item(IDENTITY_KEY).as_deref() == Some("o1|u2"),
            "marker follows the new identity",
        );
    }
    // 2. Workspace change
    {
        let mut local = MemoryStorage::new(&[("gb_launcher_disabled_apps:o1:u1", r#"["mail"]"#)]);
        let mut session = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session, &a);
        local.set_item("gb-offline-draft:doc-1", r#"{"c":"org one draft","s":"o1|u1"}"#);
        local.set_item("gb_token", "workspace-one-token");
        local.set_item("gb-workspace-tabs", "workspace one tabs");
        let result = apply_identity(&mut local, &mut session, &a_other_workspace);
        c.check(result.changed, "workspace switch is detected");
        c.check(
            local.get_item("gb-offline-draft:doc-1").is_none(),
            "workspace switch removes the old draft",
        );
        c.check(
            local.get_item("gb_token").is_none(),
            "workspace switch removes the old token",
        );
        c.check(
            local.get_item("gb-workspace-tabs").is_none(),
            "workspace switch removes per-workspace caches",
        );
        c.check(
            local.get_item("gb_launcher_disabled_apps:o1:u1").as_deref() == Some(r#"["mail"]"#),
            "user-level setting survives a workspace switch",
        );
        c.check(
            local.get_item(IDENTITY_KEY).as_deref() == Some("o2|u1"),
            "marker includes the workspace",
        );
    }
    // 3. Logout
    {
        let mut local =
            MemoryStorage::new(&[("gb-theme", "dark"), ("gb_launcher_disabled_apps:o1:u1", r#"["mail"]"#)]);
        let mut session = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session, &a);
        seed_session_state(&mut local, &mut session);
        let cleared = clear_all(&mut local, &mut session);
        c.check(
            cleared.len() >= 20,
            "clearAll reports every scoped key it removed",
        );
        assert_session_state_gone(&mut c, &local, &session, "logout");
        c.check(
            local.get_item(IDENTITY_KEY).is_none(),
            "identity marker removed on logout",
        );
        c.check(
            local.get_item("gb-theme").as_deref() == Some("dark"),
            "theme preference survives logout",
        );
        c.check(
            local.get_item("gb_launcher_disabled_apps:o1:u1").as_deref() == Some(r#"["mail"]"#),
            "namespaced user setting survives logout",
        );
    }
    // 4. Two tabs: stale queued draft write rejected
    {
        let mut local = MemoryStorage::new(&[]);
        let mut session_a = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session_a, &a);
        let mut draft_a = OfflineDraft::load(&local);
        c.check(
            draft_a.save(&mut local, "doc-1", "A secret draft", 1_000),
            "tab A saves a draft under identity A",
        );
        c.check(
            draft_keys(&local).len() == 1,
            "the draft is queued in storage",
        );
        let mut session_b = MemoryStorage::new(&[]);
        let switched = apply_identity(&mut local, &mut session_b, &b);
        c.check(switched.changed, "tab B switches to identity B");
        c.check(
            draft_keys(&local).is_empty(),
            "switching purges identity A's draft",
        );
        c.check(
            !draft_a.save(&mut local, "doc-1", "A late queued write", 2_000),
            "tab A refuses its stale queued write",
        );
        c.check(
            draft_keys(&local).is_empty(),
            "the queued write cannot resurrect A's draft",
        );
        c.check(
            draft_a.load_draft(&mut local, "doc-1", 3_000).is_none(),
            "tab A can no longer read the draft",
        );
        let mut draft_b = OfflineDraft::load(&local);
        c.check(
            draft_b.save(&mut local, "doc-2", "B draft", 4_000),
            "identity B writes its own draft after reload",
        );
        c.check(
            draft_keys(&local).join(",") == "gb-offline-draft:doc-2",
            "only identity B's draft is stored",
        );
        let parsed: Value = serde_json::from_str(
            &local.get_item("gb-offline-draft:doc-2").unwrap_or_default(),
        )
        .unwrap_or(Value::Null);
        c.check(
            parsed.get("s").and_then(Value::as_str) == Some("o1|u2"),
            "draft records the identity that wrote it",
        );
    }
    // 5. Draft scoped to another identity is never returned
    {
        let mut local = MemoryStorage::new(&[]);
        let mut session = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session, &b);
        local.set_item(
            "gb-offline-draft:legacy",
            &json!({"c": "A draft", "s": "o1|u1"}).to_string(),
        );
        let mut draft = OfflineDraft::load(&local);
        c.check(
            draft.load_draft(&mut local, "legacy", 5_000).is_none(),
            "a draft scoped to another identity is not loaded",
        );
    }
    // 6. Stale notification poll cannot recreate dedupe
    {
        let mut local = MemoryStorage::new(&[]);
        let mut session_a = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session_a, &a);
        let mut page_a = NotificationsSync::load(&local);
        let mut session_b = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session_b, &b);
        c.check(
            local.get_item("gb-notifications-delivered").is_none(),
            "notification dedupe is purged on the switch",
        );
        let feed = json!({
            "items": [{"id": "row-9", "state": "delivered", "title": "A notification"}],
            "unread": 1
        });
        let saved = page_a.poll(&mut local, &feed, 6_000);
        c.check(
            !saved,
            "the stale poll cannot recreate notification dedupe",
        );
        c.check(
            local.get_item("gb-notifications-delivered").is_none(),
            "notification dedupe stays purged after stale poll",
        );
    }

    // Static wiring checks: the writers consult the isolation scope.
    let root = repo_root();
    let draft = read_root_file(&root, "botui/ui/suite/js/offline-draft.js");
    let notifications = read_root_file(&root, "botui/ui/suite/js/gb-notifications-sync.js");
    let isolation = read_root_file(&root, "botui/ui/suite/js/session-isolation.js");
    c.check(
        isolation.contains("\"gb-offline-draft:\""),
        "isolation lists the draft prefix",
    );
    c.check(
        isolation.contains("\"gb-notifications-\""),
        "isolation lists the notification prefix",
    );
    c.check(
        isolation.contains("\"gb_token\""),
        "isolation lists the legacy gb_token key",
    );
    c.check(
        isolation.contains("\"gb_access_token\""),
        "isolation lists the legacy gb_access_token key",
    );
    c.check(
        isolation.contains("\"token\""),
        "isolation lists the legacy token key",
    );
    c.check(
        isolation.contains("\"id_token\""),
        "isolation lists the legacy id_token key",
    );
    c.check(
        draft.contains("scopeIsCurrent"),
        "offline drafts reject stale writers",
    );
    c.check(
        notifications.contains("scopeIsCurrent"),
        "notification dedupe rejects stale writers",
    );
    c

}
