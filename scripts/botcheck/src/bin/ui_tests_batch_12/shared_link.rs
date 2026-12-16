use super::shared_fixture::*;
use super::shared_guard::*;
use super::support::{read_root_file, repo_root, Checker};
use regex::Regex;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

pub fn run() -> Checker {
    let mut c = Checker::default();

    c.check(
        token_from_search("?link=abc123&x=1") == "abc123",
        "link token is extracted",
    );
    c.check(
        token_from_search("?x=1").is_empty(),
        "missing token yields empty",
    );
    c.check(
        token_from_search("?link=a%20b") == "a b",
        "token is percent-decoded",
    );

    for status in [401u16, 403, 404, 410] {
        let target = Rc::new(RefCell::new(Node::new()));
        let rendered = Rc::new(RefCell::new(false));
        let revoked = Rc::new(RefCell::new(false));
        let fetch = fetch_fn(move |_u: &str| Response::new(status, json!({})));
        let mut env = SharedLinkEnv::new(fetch);
        let t = target.clone();
        let rv = revoked.clone();
        let rd = rendered.clone();
        let ok = env.check(CheckOptions {
            endpoint: "/api/docs/shared/".to_string(),
            token: "revoked-token".to_string(),
            callbacks: Callbacks {
                on_document: Some(doc_cb(move |_| {
                    *rd.borrow_mut() = true;
                })),
                on_revoked: Some(void_cb(move || {
                    *rv.borrow_mut() = true;
                    clear_node(&t);
                })),
                on_error: None,
            },
            fetch: None,
        });
        c.check(!ok, &format!("status {status} is not a live link"));
        c.check(
            *revoked.borrow(),
            &format!("status {status} reports revocation"),
        );
        c.check(
            !*rendered.borrow(),
            &format!("status {status} never renders content"),
        );
        c.check(
            target.borrow().hidden && target.borrow().child.is_none(),
            &format!("status {status} clears the visible body"),
        );
    }

    // A successful revalidation can refresh the body.
    {
        let body = Rc::new(RefCell::new(Value::Null));
        let fetch = fetch_fn(|_u: &str| {
            Response::new(200, json!({"content": "<p>ok</p>"}))
        });
        let mut env = SharedLinkEnv::new(fetch);
        let b = body.clone();
        let ok = env.check(CheckOptions {
            endpoint: "/api/docs/shared/".to_string(),
            token: "live".to_string(),
            callbacks: Callbacks {
                on_document: Some(doc_cb(move |doc: &Value| {
                    *b.borrow_mut() = doc.clone();
                })),
                ..Default::default()
            },
            fetch: None,
        });
        c.check(ok, "a live link revalidates");
        c.check(
            body.borrow().get("content").and_then(Value::as_str) == Some("<p>ok</p>"),
            "fresh body is delivered",
        );
    }

    // Watch revalidates on focus/visibility and de-duplicates in-flight checks.
    {
        let calls = Rc::new(RefCell::new(0usize));
        let calls_f = calls.clone();
        let fetch = fetch_fn(move |_u: &str| {
            *calls_f.borrow_mut() += 1;
            Response::new(404, json!({}))
        });
        let mut env = SharedLinkEnv::new(fetch);
        let revoke = Rc::new(RefCell::new(None::<String>));
        let rv = revoke.clone();
        let watch = env.watch(WatchOptions {
            endpoint: "/api/slides/shared/".to_string(),
            token: "tok".to_string(),
            callbacks: Callbacks {
                on_revoked: Some(void_cb(move || {
                    *rv.borrow_mut() = Some("yes".to_string());
                })),
                ..Default::default()
            },
            interval_ms: 60000,
            fetch: None,
        });
        c.check(
            watch.borrow().interval_ms == 60000,
            "the default revalidation interval is bounded",
        );
        env.dispatch_window("focus");
        env.dispatch_window("focus");
        c.check(*calls.borrow() == 1, "one in-flight revalidation per moment");
        env.flush();
        c.check(
            revoke.borrow().as_deref() == Some("yes"),
            "focus-triggered revocation is reported",
        );
        env.visibility_state = "hidden".to_string();
        env.dispatch_document("visibilitychange");
        env.flush();
        c.check(*calls.borrow() == 1, "hidden tab does not revalidate");
        env.visibility_state = "visible".to_string();
        env.dispatch_document("visibilitychange");
        env.flush();
        c.check(*calls.borrow() == 2, "visible tab revalidates again");
        env.unwatch(&watch);
    }

    // Both reader pages use the shared guard and clear on error.
    let root = repo_root();
    let docs = read_root_file(&root, "botui/ui/suite/docs/shared-viewer.js");
    let slides = read_root_file(&root, "botui/ui/suite/slides/slides-shared.js");
    c.check(docs.contains("GBSharedLink.watch"), "docs viewer revalidates");
    c.check(
        slides.contains("GBSharedLink.watch"),
        "slides viewer revalidates",
    );
    let re_docs = Regex::new(r#"function showError[\s\S]*?article\.innerHTML = """#)
        .ok()
        .map(|re| re.is_match(&docs))
        .unwrap_or(false);
    let re_slides = Regex::new(r#"function showError[\s\S]*?deck\.innerHTML = """#)
        .ok()
        .map(|re| re.is_match(&slides))
        .unwrap_or(false);
    c.check(re_docs, "docs error path clears the article");
    c.check(re_slides, "slides error path clears the deck");
    c.check(
        read_root_file(&root, "botui/ui/suite/docs/shared.html").contains("shared-link-guard.js"),
        "docs page loads the guard",
    );
    c.check(
        read_root_file(&root, "botui/ui/suite/slides/shared.html").contains("shared-link-guard.js"),
        "slides page loads the guard",
    );

    run_fixture(&mut c, &root);
    c
}

fn run_fixture(c: &mut Checker, root: &Path) {
    // Two users, one document: delegate edits, then loses access.
    let store = Rc::new(RefCell::new(GrantStore::new()));
    {
        let mut s = store.borrow_mut();
        s.put_document("doc-1", "Quarterly plan", "OWNER_BODY");
        s.grant("owner-token", "doc-1", "owner");
        s.grant("delegate-token", "doc-1", "editor");
    }
    let mut owner = make_viewer(store.clone(), "owner-token");
    let mut delegate = make_viewer(store.clone(), "delegate-token");
    let owner_ok = viewer_check(&mut owner, "/api/docs/shared/", "owner-token");
    let delegate_ok = viewer_check(&mut delegate, "/api/docs/shared/", "delegate-token");
    c.check(
        owner_ok && delegate_ok,
        "both users can open the shared document",
    );
    c.check(
        owner.seen.borrow().errors == 0,
        "the owner view reports no transport errors",
    );
    c.check(
        first_child_text(&owner.node).as_deref() == Some("OWNER_BODY"),
        "the owner renders the original body",
    );
    c.check(
        first_child_text(&delegate.node).as_deref() == Some("OWNER_BODY"),
        "the delegate renders the shared body",
    );
    let edited_store = store.borrow_mut().edit("doc-1", "DELEGATE_EDIT");
    c.check(edited_store, "the delegate completes a normal edit");
    c.check(store.borrow().writes() == 1, "the edit writes the document once");
    let edited = viewer_check(&mut delegate, "/api/docs/shared/", "delegate-token");
    c.check(edited, "the edited body revalidates");
    c.check(
        first_child_text(&delegate.node).as_deref() == Some("DELEGATE_EDIT"),
        "the edit is visible to the delegate",
    );
    store.borrow_mut().revoke("delegate-token");
    let delegate_rendered_before = delegate.seen.borrow().rendered;
    delegate.env.tick();
    delegate.env.flush();
    c.check(
        delegate.seen.borrow().revoked == 1,
        "the idle delegate view receives the revocation",
    );
    c.check(
        delegate.node.borrow().hidden && delegate.node.borrow().child.is_none(),
        "the delegate cached body is cleared",
    );
    c.check(
        delegate.seen.borrow().rendered == delegate_rendered_before,
        "no private body is rendered after revocation",
    );
    let last_live = delegate
        .seen
        .borrow()
        .live
        .last()
        .cloned();
    c.check(
        last_live.as_deref() != Some("DELEGATE_EDIT"),
        "no further live document event is delivered after revocation",
    );
    owner.env.tick();
    owner.env.flush();
    c.check(
        owner.seen.borrow().revoked == 0,
        "the owner's grant is not revoked with the delegate's",
    );
    c.check(
        first_child_text(&owner.node).as_deref() == Some("DELEGATE_EDIT"),
        "revoking a delegate never destroys the authorized owner's copy",
    );

    // Reconnect: a hidden tab spends no requests; showing checks immediately.
    let reconnect_store = Rc::new(RefCell::new(GrantStore::new()));
    {
        let mut s = reconnect_store.borrow_mut();
        s.put_document("doc-2", "Reconnect plan", "RECONNECT_BODY");
        s.grant("reconnect-token", "doc-2", "viewer");
    }
    let mut reconnect = make_viewer(reconnect_store.clone(), "reconnect-token");
    c.check(
        viewer_check(&mut reconnect, "/api/docs/shared/", "reconnect-token"),
        "the reconnect viewer can open the shared document",
    );
    reconnect_store.borrow_mut().revoke("reconnect-token");

    let checks = Rc::new(RefCell::new(0usize));
    let checks_f = checks.clone();
    let store_f = reconnect_store.clone();
    let counting_fetch = fetch_fn(move |_u: &str| {
        *checks_f.borrow_mut() += 1;
        store_f.borrow().fetch_for("reconnect-token")
    });
    let mut counting = SharedLinkEnv::new(counting_fetch);
    counting.visibility_state = "hidden".to_string();
    counting.hidden = true;
    let reconnect_revoked = Rc::new(RefCell::new(0u32));
    let rr = reconnect_revoked.clone();
    let rnode = reconnect.node.clone();
    let counting_watch = counting.watch(WatchOptions {
        endpoint: "/api/docs/shared/".to_string(),
        token: "reconnect-token".to_string(),
        callbacks: Callbacks {
            on_revoked: Some(void_cb(move || {
                *rr.borrow_mut() += 1;
                clear_node(&rnode);
            })),
            ..Default::default()
        },
        interval_ms: 5000,
        fetch: None,
    });
    c.check(
        counting.interval_count() == 0,
        "a hidden tab opens no revalidation interval",
    );
    counting.dispatch_document("visibilitychange");
    counting.flush();
    c.check(
        *checks.borrow() == 0,
        "a hidden tab spends no revalidation requests",
    );
    counting.visibility_state = "visible".to_string();
    counting.hidden = false;
    counting.dispatch_document("visibilitychange");
    counting.flush();
    c.check(
        *checks.borrow() == 1 && *reconnect_revoked.borrow() == 1,
        "reconnecting a visible tab revalidates immediately and reports revocation",
    );
    c.check(
        reconnect.node.borrow().hidden && reconnect.node.borrow().child.is_none(),
        "reconnect clears the stale body the tab had cached",
    );
    counting.unwatch(&counting_watch);

    // Re-grant is a separate event: old token stays dead, new token renders.
    reconnect_store
        .borrow_mut()
        .grant("regrant-token", "doc-2", "viewer");
    let mut reconnect = make_viewer(reconnect_store.clone(), "reconnect-token");
    let old_still_dead = viewer_check(&mut reconnect, "/api/docs/shared/", "reconnect-token");
    let regranted = Rc::new(RefCell::new(None::<String>));
    let rg = regranted.clone();
    let store_r = reconnect_store.clone();
    let regrant_fetch = fetch_fn(move |_u: &str| store_r.borrow().fetch_for("regrant-token"));
    let new_live = reconnect.env.check(CheckOptions {
        endpoint: "/api/docs/shared/".to_string(),
        token: "regrant-token".to_string(),
        callbacks: Callbacks {
            on_document: Some(doc_cb(move |doc: &Value| {
                *rg.borrow_mut() =
                    doc.get("content").and_then(Value::as_str).map(str::to_string);
            })),
            ..Default::default()
        },
        fetch: Some(regrant_fetch),
    });
    c.check(
        !old_still_dead,
        "a revoked token stays revoked after a re-grant",
    );
    c.check(
        new_live && regranted.borrow().as_deref() == Some("RECONNECT_BODY"),
        "re-grant uses a new token and renders the document again",
    );

    // One regression per shared adapter.
    for (name, endpoint) in [
        ("docs", "/api/docs/shared/"),
        ("slides", "/api/slides/shared/"),
        ("sheets", "/api/sheet/shared/"),
        ("explorer", "/api/drive/shared/"),
    ] {
        let adapter_store = Rc::new(RefCell::new(GrantStore::new()));
        {
            let mut s = adapter_store.borrow_mut();
            let doc_id = format!("{name}-doc");
            let content = format!("{}_BODY", name.to_uppercase());
            s.put_document(&doc_id, name, &content);
            s.grant(&format!("{name}-token"), &doc_id, "viewer");
        }
        let mut view = make_viewer(adapter_store.clone(), &format!("{name}-token"));
        c.check(
            viewer_check(&mut view, endpoint, &format!("{name}-token")),
            &format!("{name} opens its shared link"),
        );
        c.check(
            first_child_exists(&view.node),
            &format!("{name} renders its shared body"),
        );
        adapter_store
            .borrow_mut()
            .revoke(&format!("{name}-token"));
        view.env.tick();
        view.env.flush();
        c.check(
            view.seen.borrow().revoked == 1,
            &format!("{name} receives the revocation"),
        );
        c.check(
            !first_child_exists(&view.node),
            &format!("{name} clears its cached body"),
        );
        let w = view.watch.clone();
        view.env.unwatch(&w);
    }

    // The shipped anonymous viewers are the only two capability surfaces.
    let docs = read_root_file(root, "botui/ui/suite/docs/shared-viewer.js");
    let slides = read_root_file(root, "botui/ui/suite/slides/slides-shared.js");
    c.check(
        docs.contains("GBSharedLink.watch"),
        "Docs viewer watches the link",
    );
    c.check(
        slides.contains("GBSharedLink.watch"),
        "Slides viewer watches the link",
    );
    c.check(
        read_root_file(root, "botui/ui/suite/docs/shared.html").contains("shared-link-guard.js"),
        "Docs shared page loads the guard",
    );
    c.check(
        read_root_file(root, "botui/ui/suite/slides/shared.html").contains("shared-link-guard.js"),
        "Slides shared page loads the guard",
    );
    let re_docs = Regex::new(r#"function showError[\s\S]*?article\.innerHTML = """#)
        .ok()
        .map(|re| re.is_match(&docs))
        .unwrap_or(false);
    let re_slides = Regex::new(r#"function showError[\s\S]*?deck\.innerHTML = """#)
        .ok()
        .map(|re| re.is_match(&slides))
        .unwrap_or(false);
    c.check(re_docs, "Docs error path clears the rendered article");
    c.check(re_slides, "Slides error path clears the rendered deck");

    for rel in [
        "ui/suite/sheet/shared.html",
        "ui/suite/drive/shared.html",
    ] {
        c.check(
            !root.join("botui").join(rel).exists(),
            &format!("{rel} does not expose an unguarded capability viewer"),
        );
    }
    c.check(
        !root
            .join("botui/ui/suite/sheet/shared-viewer.js")
            .exists(),
        "Sheets keeps revocation in the authenticated collab/routes path",
    );
    c.check(
        !root
            .join("botui/ui/suite/drive/shared-viewer.js")
            .exists(),
        "Explorer keeps revocation in the authenticated collab/routes path",
    );
}
