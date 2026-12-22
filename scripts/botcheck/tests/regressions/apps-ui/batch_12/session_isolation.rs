use super::session_core::*;
use super::support::{read_root_file, repo_root, MemoryStorage, Checker};
use regex::Regex;
use serde_json::{json, Value};

fn seeded() -> MemoryStorage {
    MemoryStorage::new(&[
        ("gb-theme", "dark"),
        ("gb-locale", "pt-BR"),
        ("gb-chat_old", "secret chat"),
        ("gb-docs-draft", "private draft"),
        ("gb-access-token", "stale-token"),
        ("gb-user-data", r#"{"id":"old"}"#),
    ])
}

pub fn run_isolation() -> Checker {
    let mut c = Checker::default();
    let a = json!({"id": "u1", "org_id": "o1"});

    // session_isolation.test.js fixtures
    {
        let mut local = seeded();
        let mut session = MemoryStorage::new(&[("gb-chat_live", "live chat")]);
        let result = apply_identity(&mut local, &mut session, &a);
        c.check(!result.changed, "first identity does not clear state");
        c.check(
            local.get_item("gb-chat_old").as_deref() == Some("secret chat"),
            "first identity keeps caches",
        );
        c.check(
            local.get_item(IDENTITY_KEY).as_deref() == Some("o1|u1"),
            "identity marker stored",
        );
    }
    {
        let mut local = seeded();
        let mut session = MemoryStorage::new(&[("gb-chat_live", "live chat")]);
        apply_identity(&mut local, &mut session, &a);
        local.set_item("gb-chat_old", "secret chat");
        local.set_item("gb-docs-draft", "private draft");
        local.set_item("gb-access-token", "stale-token");
        session.set_item("gb-chat_live", "live chat");
        let result = apply_identity(&mut local, &mut session, &json!({"id": "u2", "org_id": "o1"}));
        c.check(result.changed, "user change is detected");
        c.check(result.previous == "o1|u1", "previous identity is reported");
        c.check(
            local.get_item("gb-chat_old").is_none(),
            "chat cache cleared on user change",
        );
        c.check(
            local.get_item("gb-docs-draft").is_none(),
            "draft cleared on user change",
        );
        c.check(
            local.get_item("gb-access-token").is_none(),
            "token cleared on user change",
        );
        c.check(
            session.get_item("gb-chat_live").is_none(),
            "session cache cleared on user change",
        );
        c.check(
            local.get_item("gb-theme").as_deref() == Some("dark"),
            "theme preference survives",
        );
        c.check(
            local.get_item("gb-locale").as_deref() == Some("pt-BR"),
            "locale preference survives",
        );
        c.check(
            local.get_item(IDENTITY_KEY).as_deref() == Some("o1|u2"),
            "marker follows the new identity",
        );
    }
    {
        let mut local = seeded();
        let mut session = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session, &a);
        local.set_item("gb_chat_old", "secret chat");
        let result = apply_identity(
            &mut local,
            &mut session,
            &json!({"user_id": "u1", "organization_id": "o2"}),
        );
        c.check(result.changed, "workspace change is detected");
        c.check(
            local.get_item("gb_chat_old").is_none(),
            "workspace change clears caches",
        );
        c.check(
            local.get_item(IDENTITY_KEY).as_deref() == Some("o2|u1"),
            "marker includes the workspace",
        );
    }
    {
        let mut local = seeded();
        let mut session = MemoryStorage::new(&[]);
        apply_identity(&mut local, &mut session, &a);
        local.set_item("gb-chat_old", "still valid");
        let result = apply_identity(&mut local, &mut session, &a);
        c.check(!result.changed, "same identity is stable");
        c.check(
            local.get_item("gb-chat_old").as_deref() == Some("still valid"),
            "same identity keeps caches",
        );
    }
    {
        let mut local = seeded();
        let mut session = MemoryStorage::new(&[
            ("gb-access-token", "session-token"),
            ("gb-chat_live", "live chat"),
            ("gb-theme", "light"),
        ]);
        apply_identity(&mut local, &mut session, &a);
        let cleared = clear_all(&mut local, &mut session);
        c.check(cleared.len() >= 3, "clearAll reports what it removed");
        c.check(
            local.get_item("gb-access-token").is_none(),
            "local auth token removed",
        );
        c.check(
            session.get_item("gb-access-token").is_none(),
            "session auth token removed",
        );
        c.check(
            local.get_item("gb-chat_old").is_none(),
            "local cache removed",
        );
        c.check(
            session.get_item("gb-chat_live").is_none(),
            "session cache removed",
        );
        c.check(
            local.get_item(IDENTITY_KEY).is_none(),
            "identity marker removed",
        );
        c.check(
            local.get_item("gb-theme").as_deref() == Some("dark"),
            "theme preference survives logout",
        );
    }
    {
        c.check(identity_of(&Value::Null).is_empty(), "null user has no identity");
        c.check(identity_of(&json!({})).is_empty(), "identity requires an id");
        c.check(
            identity_of(&json!({"id": "u1", "org_id": "o1"})) == "o1|u1",
            "identity includes scope",
        );
    }

    // Auth service sign-in, persistence and account isolation.
    let root = repo_root();
    let login = read_root_file(&root, "botui/ui/suite/js/auth-service/01_auth_service.js");
    c.check(login.contains("attempt !== this.loginAttempt"), "discard superseded sign-ins");
    c.check(login.contains("url.origin !== window.location.origin"), "keep login returns on this host");
    c.check(login.contains("redirect: \"error\""), "refuse credential redirects");
    let auth = read_root_file(&root, "botui/ui/suite/js/auth-service/02_users.js");
    c.check(
        auth.contains("this.remember = !!remember;")
            && auth.contains("window.GBSecurity.setTokens(data.access_token, data.refresh_token, data.expires_in, this.remember)"),
        "the shared resolver receives the persistence choice",
    );
    let credential_store = Regex::new(r"\.setItem\(\s*AUTH_STORAGE_KEYS\.(ACCESS_TOKEN|REFRESH_TOKEN)")
        .ok()
        .map(|re| re.is_match(&auth))
        .unwrap_or(true);
    c.check(!credential_store, "credentials must stay out of browser storage");
    c.check(auth.contains("transient.delete(this)"), "discard transient credentials");
    c.check(auth.contains("key !== this.requestKey() || !data.access_token"), "reject late refreshes");
    c.check(
        auth.contains("GBSessionIsolation?.clearAll"),
        "logout clears identity-scoped local state",
    );
    c.check(
        auth.contains("GBSessionIsolation.applyIdentity"),
        "identity refresh applies isolation",
    );

    c
}
