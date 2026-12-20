use super::check;
use super::edition_precedence::{FetchOutcome, Host, OS_IDS};
use serde_json::{json, Value};

const NAV_IDS: [&str; 11] = [
    "profile",
    "billing",
    "dns",
    "os-network",
    "os-power",
    "os-display",
    "os-sound",
    "os-keyboard",
    "os-storage-reset",
    "os-users",
    "os-diagnostics",
];

fn cloud_body() -> Value {
    json!({
        "name": "General Bots",
        "edition": "cloud",
        "shell_mode": false,
        "no_security": false
    })
}

fn tauri_browser() -> Value {
    json!({"available": false, "invoke": true})
}

fn tauri_real() -> Value {
    json!({"available": true, "invoke": true})
}

fn storage_admin_preview() -> Vec<(&'static str, &'static str)> {
    vec![
        ("gb-user", "{\"roles\":[\"admin\"]}"),
        ("gb-preview-mode", "1"),
    ]
}

pub fn run() {
    // profile cloud + GBTAURI defined (browser) => cloud
    let mut host = Host::load(
        &NAV_IDS,
        Some(Value::Null),
        Some(tauri_browser()),
        &[],
        &[("/api/product", FetchOutcome::Body(cloud_body()))],
    );
    check(host.edition() == "cloud", "before the profile lands: cloud");
    host.settle();
    check(host.calls.contains(&"/api/product".to_string()), "profile requested once");
    check(host.edition() == "cloud", "after the profile lands: cloud");
    check(
        host.body_attrs.get("data-gb-edition").map(String::as_str) == Some("cloud"),
        "nav re-applied with server answer",
    );

    // profile cloud wins over live Tauri bridge
    let mut host = Host::load(
        &NAV_IDS,
        Some(Value::Null),
        Some(tauri_real()),
        &[],
        &[("/api/product", FetchOutcome::Body(cloud_body()))],
    );
    host.settle();
    check(host.edition() == "cloud", "server profile beats GBTAURI");

    // profile cloud + GBTAURI browser + admin => OS hidden, dns/billing shown
    let mut host = Host::load(
        &NAV_IDS,
        Some(cloud_body()),
        Some(tauri_browser()),
        &storage_admin_preview(),
        &[],
    );
    host.apply_nav_visibility();
    check(host.edition() == "cloud", "edition cloud");
    for id in OS_IDS {
        check(host.is_hidden(id), &format!("{id} hidden on cloud"));
    }
    check(!host.is_hidden("dns"), "dns offered on cloud");
    check(!host.is_hidden("billing"), "billing offered on cloud");
    check(host.visible_flag("dns").as_deref() == Some("true"), "dns data-gb-visible true");
    check(
        host.visible_flag("billing").as_deref() == Some("true"),
        "billing data-gb-visible true",
    );

    // no profile + GBTAURI => desktop fallback, unreachable profile reported
    let mut host = Host::load(
        &NAV_IDS,
        Some(Value::Null),
        Some(tauri_real()),
        &storage_admin_preview(),
        &[("/api/product", FetchOutcome::Reject("offline".to_string()))],
    );
    host.settle();
    check(host.edition() == "desktop", "edition desktop fallback");
    check(
        host.logs.join(" ").contains("product profile"),
        "unreachable profile reported",
    );
    host.apply_nav_visibility();
    for id in OS_IDS {
        check(host.is_hidden(id), &format!("{id} hidden on desktop"));
    }
    check(host.is_hidden("dns"), "dns hidden on desktop");
    check(host.is_hidden("billing"), "billing hidden on desktop");

    // no profile + GBTAURI published without a bridge stays cloud
    let mut host = Host::load(
        &NAV_IDS,
        Some(Value::Null),
        Some(tauri_browser()),
        &[],
        &[("/api/product", FetchOutcome::Reject("offline".to_string()))],
    );
    host.settle();
    check(host.edition() == "cloud", "GBTAURI without bridge stays cloud");

    // profile os => os
    let mut host = Host::load(
        &NAV_IDS,
        Some(json!({"edition": "os", "shell_mode": true})),
        Some(tauri_browser()),
        &storage_admin_preview(),
        &[],
    );
    check(host.edition() == "os", "edition os");
    host.apply_nav_visibility();
    for id in OS_IDS {
        check(!host.is_hidden(id), &format!("{id} offered on os"));
    }
    check(!host.is_hidden("dns"), "dns offered on os");

    // a profile that answers makes no request
    let mut host = Host::load(
        &NAV_IDS,
        Some(json!({"edition": "cloud"})),
        Some(tauri_browser()),
        &[],
        &[("/api/product", FetchOutcome::Body(cloud_body()))],
    );
    host.settle();
    check(!host.calls.contains(&"/api/product".to_string()), "no product request expected");

    // legacy shell flags in a profile still mean os
    let host = Host::load(
        &NAV_IDS,
        Some(json!({"no_security": true})),
        Some(tauri_browser()),
        &[],
        &[],
    );
    check(host.edition() == "os", "legacy shell flag means os");

    // an empty config object is not a profile
    let mut host = Host::load(
        &NAV_IDS,
        Some(json!({})),
        Some(tauri_real()),
        &[],
        &[("/api/product", FetchOutcome::Body(cloud_body()))],
    );
    check(host.edition() == "desktop", "empty config does not silence fallback");
    host.settle();
    check(host.edition() == "cloud", "fetched profile still wins");
}
