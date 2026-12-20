//! Offline Rust botcheck regression for #4431.
//!
//! App Store Enable/Remove must wait for an affirmative response for the
//! selected app, confirm the browser-local write, and only then announce the
//! local transition or request a launcher pin.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const KEYS: [&str; 4] = [
    "store-action-enabling",
    "store-action-removing",
    "store-enable-failed",
    "store-remove-failed",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

#[test]
fn store_requires_affirmative_ack_for_selected_app() {
    let store = read("botui/ui/suite/store/store.js");
    let handler = read("botserver/src/apps/install_handler.rs");

    contains(&store, "function ack(response, expectedId)", "acknowledgment signature");
    excludes(
        &store,
        "response.json().catch(function () { return {}; })",
        "empty-body fallback",
    );
    contains(&store, "if (body.ok === false)", "explicit denial rejection");
    contains(&store, "if (body.ok !== true)", "missing affirmation rejection");
    contains(
        &store,
        "if (body.app_id !== expectedId)",
        "selected identifier check",
    );
    assert!(
        count(&store, "return ack(r, id);") >= 2,
        "both install and confirmed uninstall validate the mounted response"
    );
    contains(
        &store,
        "if (r.status === 404 || r.status === 405)",
        "legacy local-only uninstall branch",
    );
    contains(
        &store,
        "return { ok: true, localOnly: true };",
        "local-only outcome stays distinct",
    );
    contains(&handler, "\"ok\": true", "mounted install response affirms ok");
    contains(
        &handler,
        "\"app_id\": app.id",
        "mounted install response echoes the selected id",
    );
}

#[test]
fn store_confirms_local_mutation_before_announcing() {
    let store = read("botui/ui/suite/store/store.js");

    contains(&store, "let installedSnapshot = null;", "last known list cache");
    contains(&store, "const pendingActions = {};", "per-entry serialization");
    contains(&store, "if (pendingActions[id]) return pendingActions[id];", "pending dedupe");
    contains(&store, "function mutateInstalled(id, shouldExist)", "verifiable mutation");
    contains(&store, "const verified = readInstalledState();", "write readback");
    contains(
        &store,
        "if (!verified.ok || !sameList(verified.list, list)) {\n      return { ok: false, list: verified.list };",
        "failed readback or mismatched stored list rejects the mutation",
    );
    contains(&store, "if (!mutation.ok) throw", "write failure breaks transition");
    contains(&store, "if (!mutation.changed)", "no event without local transition");
    assert_eq!(
        count(&store, "gb-app-installed"),
        1,
        "one install announcement exists"
    );
    assert_eq!(
        count(&store, "gb-launcher-pin-request"),
        1,
        "one pin request exists"
    );
    assert_eq!(
        count(&store, "gb-app-uninstalled"),
        1,
        "one removal announcement exists"
    );
    contains(&store, "focusAction(id);", "failure/removal restores focus");
    contains(&store, "store-enable-failed", "enable failure explanation");
    contains(&store, "store-remove-failed", "removal failure explanation");
    excludes(
        &store,
        "writeInstalled(list);\n      render();",
        "announcement after unverified write",
    );
    let action = match (store.find("function actionFor(app)"), store.find("function actionLabel")) {
        (Some(start), Some(end)) if start < end => &store[start..end],
        _ => panic!("missing actionFor boundary"),
    };
    excludes(action, "serverInstalls", "entitlement inferred from popularity");
    let request = match (store.find("else if (action.key === \"request\")"), store.find("function detailNode")) {
        (Some(start), Some(end)) if start < end => &store[start..end],
        _ => panic!("missing request access boundary"),
    };
    contains(
        request,
        "This app is available on request. Ask an administrator to enable it for this account.",
        "informational access hint",
    );
    excludes(request, "received", "no fabricated administrator receipt");
    let html = read("botui/ui/suite/store/store.html");
    contains(
        &html,
        "id=\"storeActionStatus\" role=\"status\" aria-live=\"polite\"",
        "persistent action status region",
    );
}

#[test]
fn store_confirmation_keys_cover_all_ten_locales() {
    for locale in LOCALES {
        let apps = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in KEYS {
            contains(
                &apps,
                &format!("{key} ="),
                &format!("{locale} {key}"),
            );
        }
    }
}
