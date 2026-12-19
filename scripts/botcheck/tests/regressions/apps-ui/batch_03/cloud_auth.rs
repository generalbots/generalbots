//! Port of `botui/tests/cloud_auth_redirect.test.js` using `cloud_auth_core.rs`.

use crate::apps_ui::batch_03::folder_root::cloud_auth_core::{
    build_auth_destination, resolve_redirect, validate_redirect, CloudContext, RedirectSelfTest,
};
use crate::apps_ui::batch_03::folder_root::sso_core::{Handoff, Identity};
use crate::apps_ui::batch_03::folder_root::util::{read_or_record, Checks};
use crate::apps_ui::batch_03::folder_root::util_url::Url;
use std::path::Path;

pub fn run_redirect_self_test() -> RedirectSelfTest {
    let ctx = CloudContext::new("https://login.example", "login.example", "https:", "");
    let origin = "https://login.example";
    let cloud = "https://cloud.example";
    let cases = [
        ("https://evil.example/dashboard?token=STOLEN", None),
        ("//evil.example/dashboard", None),
        ("https://login.example@evil.example/dashboard", None),
        ("javascript:alert(1)", None),
        ("https://cloud.example/dashboard", Some("https://cloud.example/dashboard")),
        ("/drive", Some("https://login.example/drive")),
        ("https://login.example/login", None),
    ];
    let mut checks = Checks::new();
    let mut results: Vec<(String, String, bool)> = Vec::new();
    for (input, expected) in cases {
        let validated = validate_redirect(Some(input), Some(origin), Some(cloud), None, &ctx);
        let actual = validated.as_ref().map(|value| value.href.clone());
        let pass = actual == expected.map(str::to_string);
        checks.check(pass, &format!("selfTest case {input}"));
        results.push((
            input.to_string(),
            format!("actual {actual:?} expected {expected:?}"),
            pass,
        ));
    }

    let injected = validate_redirect(
        Some("/dashboard?token=INJECTED"),
        Some(origin),
        Some(cloud),
        None,
        &ctx,
    );
    let identity = Identity {
        token: "REAL".to_string(),
        email: "e@x".to_string(),
        name: "n".to_string(),
    };
    let handoff = Handoff {
        state: "s".to_string(),
        ts: 1_700_000_000_000,
    };
    let built_url = injected.as_ref().and_then(|value| {
        build_auth_destination(
            value,
            &identity,
            Some(&handoff),
            Some(origin),
            false,
            None,
            &ctx,
        )
        .ok()
    });
    let built = built_url
        .as_deref()
        .and_then(|raw| Url::parse(raw, None).ok());
    let built_pass = built
        .as_ref()
        .map(|url| {
            url.search.is_empty()
                && url.hash.contains("gb_token=REAL")
                && url.hash.contains("gb_state=s")
                && !url.hash.contains("INJECTED")
        })
        .unwrap_or(false);
    checks.check(built_pass, "selfTest token fragment handoff");
    results.push((
        "token never in query; fragment handoff only".to_string(),
        "query empty + fragment gb_token=REAL + gb_state=s".to_string(),
        built_pass,
    ));

    let domain_ctx = CloudContext::new(
        "https://login.generalbots.org",
        "login.generalbots.org",
        "https:",
        ".generalbots.org",
    );
    let suite = validate_redirect(
        Some("https://pragmatismo.generalbots.org/suite/desktop.html"),
        Some("https://login.generalbots.org"),
        None,
        Some(".generalbots.org"),
        &domain_ctx,
    );
    let suite_pass = suite
        .as_ref()
        .map(|url| url.href == "https://pragmatismo.generalbots.org/suite/desktop.html")
        .unwrap_or(false);
    checks.check(suite_pass, "selfTest same cookie-domain redirect");
    results.push((
        "same cookie-domain redirect allowed".to_string(),
        suite
            .map(|url| url.href)
            .unwrap_or_else(|| "null".to_string()),
        suite_pass,
    ));

    let foreign = validate_redirect(
        Some("https://evil.example/dashboard"),
        Some("https://login.generalbots.org"),
        None,
        Some(".generalbots.org"),
        &domain_ctx,
    );
    let foreign_pass = foreign.is_none();
    checks.check(foreign_pass, "selfTest foreign host rejected");
    results.push((
        "foreign host rejected despite cookie domain".to_string(),
        "null".to_string(),
        foreign_pass,
    ));

    let direct_input = Url::parse(
        "https://pragmatismo.generalbots.org/suite/desktop.html?gb_token=STOLEN#gb_token=STOLEN",
        None,
    )
    .ok();
    let direct_built = direct_input
        .as_ref()
        .and_then(|value| {
            build_auth_destination(
                value,
                &identity,
                Some(&handoff),
                Some("https://login.generalbots.org"),
                true,
                Some(".generalbots.org"),
                &domain_ctx,
            )
            .ok()
        });
    let direct_pass = direct_built
        .as_deref()
        .and_then(|raw| Url::parse(raw, None).ok())
        .map(|url| {
            url.search.is_empty()
                && url.hash.is_empty()
                && !url.href.contains("REAL")
                && !url.href.contains("STOLEN")
        })
        .unwrap_or(false);
    checks.check(direct_pass, "selfTest cookie-domain destination carries no token");
    results.push((
        "cookie-domain destination carries no token".to_string(),
        direct_built.unwrap_or_else(|| "None".to_string()),
        direct_pass,
    ));

    let sso = crate::apps_ui::batch_03::folder_root::sso_handoff::self_test();
    for (input, pass) in sso.results {
        checks.check(pass, &format!("sso selfTest: {input}"));
        results.push((input, format!("sso pass={pass}"), pass));
    }

    RedirectSelfTest {
        passed: checks.passed(),
        failed: checks.failures(),
        results,
    }
}

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    let source = read_or_record(root, "botui/ui/login/js/cloud-auth.js", &mut checks);
    for needle in ["function validateRedirect", "function buildAuthDestination", "function resolveRedirect"] {
        checks.check(
            source.contains(needle),
            &format!("cloud-auth source contains {needle}"),
        );
    }

    let origin = "https://login.example";
    let cloud = "https://cloud.example";
    let ctx = CloudContext::new(origin, "login.example", "https:", "");

    checks.check(
        validate_redirect(
            Some("https://evil.example/dashboard?token=STOLEN"),
            Some(origin),
            Some(cloud),
            None,
            &ctx,
        )
        .is_none(),
        "absolute https://evil.example rejected",
    );
    checks.check(
        validate_redirect(Some("//evil.example/dashboard"), Some(origin), Some(cloud), None, &ctx)
            .is_none(),
        "protocol-relative //evil.example rejected",
    );
    checks.check(
        validate_redirect(
            Some("https://login.example@evil.example/x"),
            Some(origin),
            Some(cloud),
            None,
            &ctx,
        )
        .is_none(),
        "credential-confusion url rejected",
    );
    checks.check(
        validate_redirect(Some("javascript:alert(1)"), Some(origin), Some(cloud), None, &ctx)
            .is_none(),
        "javascript: scheme rejected",
    );

    let local = validate_redirect(Some("/drive"), Some(origin), Some(cloud), None, &ctx);
    checks.check(
        local
            .as_ref()
            .map(|url| url.origin == origin && url.pathname == "/drive")
            .unwrap_or(false),
        "relative /drive allowed",
    );
    let cloud_dest = validate_redirect(
        Some("https://cloud.example/dashboard"),
        Some(origin),
        Some(cloud),
        None,
        &ctx,
    );
    checks.check(
        cloud_dest
            .as_ref()
            .map(|url| url.origin == cloud)
            .unwrap_or(false),
        "allowlisted cloud origin allowed",
    );
    checks.check(
        validate_redirect(
            Some("https://login.example/login"),
            Some(origin),
            Some(cloud),
            None,
            &ctx,
        )
        .is_none(),
        "auth target /login rejected",
    );

    let domain_origin = "https://login.generalbots.org";
    let suite = validate_redirect(
        Some("https://pragmatismo.generalbots.org/suite/desktop.html"),
        Some(domain_origin),
        None,
        Some(".generalbots.org"),
        &ctx,
    );
    checks.check(
        suite
            .as_ref()
            .map(|url| url.hostname == "pragmatismo.generalbots.org")
            .unwrap_or(false),
        "same cookie-domain sibling allowed",
    );
    checks.check(
        validate_redirect(
            Some("https://evil.example/dashboard"),
            Some(domain_origin),
            None,
            Some(".generalbots.org"),
            &ctx,
        )
        .is_none(),
        "foreign host rejected even with a cookie domain",
    );
    checks.check(
        validate_redirect(
            Some("https://evilgeneralbots.org/dashboard"),
            Some(domain_origin),
            None,
            Some(".generalbots.org"),
            &ctx,
        )
        .is_none(),
        "lookalike cookie domain rejected",
    );

    let identity = Identity {
        token: "REAL".to_string(),
        email: "e@x".to_string(),
        name: "n".to_string(),
    };
    let handoff = Handoff {
        state: "s".to_string(),
        ts: 1_700_000_000_000,
    };
    let direct_input = Url::parse(
        "https://pragmatismo.generalbots.org/suite/desktop.html?gb_token=SECRET#gb_token=SECRET",
        None,
    )
    .map_err(|error| format!("direct input url: {error}"))?;
    let direct = build_auth_destination(
        &direct_input,
        &identity,
        Some(&handoff),
        Some(domain_origin),
        true,
        Some(".generalbots.org"),
        &ctx,
    )?;
    let direct_url = Url::parse(&direct, None).map_err(|error| format!("direct url: {error}"))?;
    checks.check(
        direct_url.search.is_empty() && direct_url.hash.is_empty(),
        "cookie-domain destination has no token in URL",
    );
    checks.check(
        !direct_url.href.contains("SECRET") && !direct_url.href.contains("REAL"),
        "no token value survives anywhere in the destination",
    );

    let self_test = run_redirect_self_test();
    checks.check(
        self_test.failed == 0,
        &format!(
            "browser self-test cases ({} passed, {} failed)",
            self_test.passed, self_test.failed
        ),
    );
    for (input, detail, pass) in &self_test.results {
        if !*pass {
            checks.check(false, &format!("redirect selfTest {input}: {detail}"));
        }
    }

    let mut redirect_ctx = CloudContext::new(
        "https://login.generalbots.org",
        "login.generalbots.org",
        "https:",
        ".generalbots.org",
    );
    redirect_ctx.location_search = "?redirect=/suite/desktop.html".to_string();
    let explicit = resolve_redirect(
        "https://pragmatismo.generalbots.org",
        Some("https://pragmatismo.generalbots.org"),
        &redirect_ctx,
    );
    checks.eq(
        explicit.as_ref().map(|url| url.href.as_str()).unwrap_or(""),
        "https://pragmatismo.generalbots.org/suite/desktop.html",
        "explicit workspace-relative redirect wins and stays on the workspace",
    );
    redirect_ctx.location_search.clear();
    let fallback = resolve_redirect(
        "https://pragmatismo.generalbots.org",
        Some("https://pragmatismo.generalbots.org"),
        &redirect_ctx,
    );
    checks.eq(
        fallback.as_ref().map(|url| url.href.as_str()).unwrap_or(""),
        "https://pragmatismo.generalbots.org/",
        "default destination is the workspace, not cloud",
    );

    checks.finish("cloud_auth_redirect")
}

#[cfg(test)]
mod tests {
    #[test]
    fn cloud_auth_redirect_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }
}
