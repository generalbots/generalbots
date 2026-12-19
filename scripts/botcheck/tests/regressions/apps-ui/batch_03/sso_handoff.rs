//! Port of `botui/tests/cloud_auth_handoff.test.js` using `sso_core.rs`.

use crate::apps_ui::batch_03::folder_root::sso_core::{
    consume, cookie_domain, create, direct_destination, destination, trusted_origin, under_domain,
    valid, FakeDoc, Handoff, Identity, SelfTestResult, KEY,
};
use crate::apps_ui::batch_03::folder_root::util::{parse_query_pairs, read_or_record, Checks};
use crate::apps_ui::batch_03::folder_root::util_url::Url;
use std::path::Path;

pub fn self_test() -> SelfTestResult {
    let now = 1_700_000_000_000i64;
    let mut results: Vec<(String, bool)> = Vec::new();
    let mut check = |label: &str, pass: bool| results.push((label.to_string(), pass));

    let mut doc = FakeDoc::default();
    let handoff = create(now, Some(&mut doc), "localhost", false);
    check(
        "first use accepted",
        consume(&handoff.state, handoff.ts, Some(&mut doc), now + 10),
    );
    check(
        "replay of consumed state rejected",
        !consume(&handoff.state, handoff.ts, Some(&mut doc), now + 20),
    );
    check(
        "expired state rejected",
        !valid("s", &(now - 60001).to_string(), Some(&format!("s.{}", now - 60001)), now),
    );
    check(
        "future state rejected",
        !valid("s", &(now + 6000).to_string(), Some(&format!("s.{}", now + 6000)), now),
    );
    check(
        "mismatched state rejected",
        !valid("a", &now.to_string(), Some(&format!("b.{now}")), now),
    );
    check("missing cookie rejected", !valid("s", &now.to_string(), Some(""), now));
    check(
        "malformed cookie rejected",
        !valid("s", &now.to_string(), Some(&format!("s.{now}.x")), now),
    );
    let bad = ["", "..", "a.b.c", "abc", "-1", "999999999999999999999"];
    for entry in bad {
        check(
            &format!("hostile value {entry:?} rejected"),
            !valid("s", entry, Some(&format!("s.{entry}")), now),
        );
    }

    let identity = Identity {
        token: "SECRET".to_string(),
        email: "e@x".to_string(),
        name: "n".to_string(),
    };
    let handoff = Handoff {
        state: "s".to_string(),
        ts: now,
    };
    let url = destination(
        "https://cloud.example/dashboard?token=INJECTED#old",
        &identity,
        &handoff,
        "https://login.example",
    )
    .unwrap_or_default();
    let parsed = Url::parse(&url, None).ok();
    let search = parsed.as_ref().map(|value| value.search.clone()).unwrap_or_default();
    let hash = parsed.as_ref().map(|value| value.hash.clone()).unwrap_or_default();
    check("query carries no token", search.is_empty());
    check("fragment carries token", hash.contains("gb_token=SECRET"));
    check("fragment carries state", hash.contains("gb_state=s"));
    check("old fragment replaced", !hash.contains("old"));

    check(
        "subdomain under cookie domain",
        under_domain("pragmatismo.generalbots.org", ".generalbots.org"),
    );
    check(
        "apex under cookie domain",
        under_domain("generalbots.org", "generalbots.org"),
    );
    check(
        "lookalike domain rejected",
        !under_domain("evilgeneralbots.org", ".generalbots.org"),
    );
    check(
        "suffix inside foreign host rejected",
        !under_domain("generalbots.org.evil.example", ".generalbots.org"),
    );
    let direct = direct_destination(
        "https://pragmatismo.generalbots.org/suite/desktop.html?gb_token=SECRET&token=OLD&app=chat#gb_token=SECRET&view=home",
        "https://login.example",
    )
    .unwrap_or_default();
    let direct_url = Url::parse(&direct, None).ok();
    let direct_search = direct_url.as_ref().map(|value| value.search.clone()).unwrap_or_default();
    let direct_hash = direct_url.as_ref().map(|value| value.hash.clone()).unwrap_or_default();
    check(
        "direct destination has no query token",
        !direct_search.contains("gb_token") && !direct_search.contains("token="),
    );
    check(
        "direct destination keeps other params",
        parse_query_pairs(&direct_search)
            .iter()
            .any(|(key, value)| key == "app" && value == "chat"),
    );
    check("direct destination drops token hash", !direct_hash.contains("gb_token"));
    check("direct destination keeps deeplink hash", direct_hash == "#view=home");

    check(
        "javascript: origin rejected",
        trusted_origin("javascript:alert(1)", "https://login.example").is_none(),
    );
    check(
        "credentialed origin rejected",
        trusted_origin("https://u:p@cloud.example", "https://login.example").is_none(),
    );
    check(
        "trusted cloud origin accepted",
        trusted_origin("https://cloud.example", "https://login.example").as_deref()
            == Some("https://cloud.example"),
    );

    let passed = results.iter().filter(|(_, pass)| *pass).count();
    let failed = results.len() - passed;
    SelfTestResult {
        passed,
        failed,
        results,
    }
}

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    let source = read_or_record(root, "botui/ui/login/js/sso-handoff.js", &mut checks);
    for needle in ["gbSsoValid", "gbSsoConsume", "gbSsoDestination", "gbSsoTrustedOrigin"] {
        checks.check(
            source.contains(needle),
            &format!("sso-handoff source contains {needle}"),
        );
    }

    let now = 1_700_000_000_000i64;
    let mut doc = FakeDoc::default();
    let handoff = create(now, Some(&mut doc), "localhost", false);
    checks.check(
        consume(&handoff.state, handoff.ts, Some(&mut doc), now),
        "first state use accepted",
    );
    checks.check(
        !consume(&handoff.state, handoff.ts, Some(&mut doc), now),
        "replayed state rejected (one-time)",
    );
    checks.check(
        !valid("s", &(now - 60001).to_string(), Some(&format!("s.{}", now - 60001)), now),
        "expired state rejected",
    );
    checks.check(
        !valid("s", &(now + 6000).to_string(), Some(&format!("s.{}", now + 6000)), now),
        "future state rejected",
    );

    let now_text = now.to_string();
    let hostile = [
        "",
        "..",
        "a.b.c",
        "abc",
        "-1",
        "0",
        "99999999999999999999",
        "1e3",
        " 123 ",
        "null",
        "undefined",
        "[object Object]",
        "",
    ];
    for value in hostile {
        checks.check(
            !valid("s", value, Some(&format!("s.{value}")), now),
            &format!("hostile ts {value:?} rejected"),
        );
    }
    checks.check(
        !valid("", &now_text, Some(&format!("s.{now_text}")), now),
        "empty state rejected",
    );
    checks.check(
        !valid("s", &now_text, Some("%ZZ"), now),
        "malformed cookie rejected",
    );
    checks.check(
        !valid("s", &now_text, Some(&format!("s.{now_text}.extra")), now),
        "extra cookie parts rejected",
    );

    let identity = Identity {
        token: "SECRET".to_string(),
        email: "e@x".to_string(),
        name: "n".to_string(),
    };
    let handoff = Handoff {
        state: "s".to_string(),
        ts: now,
    };
    let dest = destination(
        "https://cloud.example/dashboard?token=INJECTED#old",
        &identity,
        &handoff,
        "https://login.example",
    )
    .map_err(|error| format!("destination parse failed: {error}"))?;
    let parsed = Url::parse(&dest, None).map_err(|error| format!("dest parse: {error}"))?;
    checks.eq(&parsed.search, "", "query string cleared (no bearer token sent to server)");
    checks.check(
        parsed.hash.contains("gb_token=SECRET"),
        "token present in fragment only",
    );
    checks.check(parsed.hash.contains("gb_state=s"), "state present in fragment");
    checks.check(
        !parsed.hash.contains("INJECTED") && !parsed.hash.contains("old"),
        "injected params discarded",
    );

    let mut browser_doc = FakeDoc::default();
    let bh = create(now, Some(&mut browser_doc), "login.generalbots.org", true);
    let browser_prefix = format!("{KEY}=");
    checks.check(
        browser_doc.cookie.starts_with(browser_prefix.as_str()),
        "browser handoff writes state cookie",
    );
    checks.check(
        consume(&bh.state, bh.ts, Some(&mut browser_doc), now),
        "browser-issued state is consumable",
    );
    checks.check(
        trusted_origin("javascript:alert(1)", "https://login.example").is_none(),
        "javascript: origin rejected",
    );
    checks.check(
        trusted_origin("https://u:p@cloud.example", "https://login.example").is_none(),
        "credentialed origin rejected",
    );
    checks.eq(
        trusted_origin("https://cloud.example", "https://login.example")
            .as_deref()
            .unwrap_or(""),
        "https://cloud.example",
        "cloud origin accepted",
    );
    checks.eq(&cookie_domain("localhost"), "", "localhost uses a host-only cookie");
    checks.eq(
        &cookie_domain("127.0.0.1"),
        "",
        "loopback IP uses a host-only cookie",
    );
    checks.eq(
        &cookie_domain("login.generalbots.org"),
        ".generalbots.org",
        "login host shares registrable domain",
    );
    checks.eq(
        &cookie_domain("cloud.generalbots.org"),
        ".generalbots.org",
        "cloud host shares registrable domain",
    );
    checks.check(
        cookie_domain("").is_empty() && cookie_domain("..").is_empty(),
        "hostile host yields no domain",
    );
    let outcome = self_test();
    checks.check(
        outcome.failed == 0,
        &format!(
            "in-browser self-test ({} passed, {} failed)",
            outcome.passed, outcome.failed
        ),
    );
    for (input, pass) in &outcome.results {
        if !*pass {
            checks.check(false, &format!("selfTest: {input}"));
        }
    }
    checks.finish("cloud_auth_handoff")
}

#[cfg(test)]
mod tests {
    #[test]
    fn cloud_auth_handoff_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }
}
