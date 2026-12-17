use super::support::{require_match, require_text, suite};

#[test]
fn video_common_static_server_routes_and_mime_map() {
    let common = suite("tests/webtest-video/00_common.js");
    require_text(&common, "const PORT = 9777;", "fixed evidence server port");
    for (ext, mime) in [
        (".html", "text/html"),
        (".css", "text/css"),
        (".js", "application/javascript"),
        (".json", "application/json"),
        (".svg", "image/svg+xml"),
        (".png", "image/png"),
        (".jpg", "image/jpeg"),
        (".webp", "image/webp"),
        (".webm", "video/webm"),
        (".woff2", "font/woff2"),
        (".woff", "font/woff"),
        (".ttf", "font/ttf"),
        (".ico", "image/x-icon"),
        (".webmanifest", "application/manifest+json"),
    ] {
        require_text(
            &common,
            &format!("\"{ext}\": \"{mime}\""),
            &format!("MIME mapping for {ext}"),
        );
    }
    require_text(
        &common,
        "if (u === \"/api/product\") {",
        "product stub route",
    );
    require_text(
        &common,
        "no_security: true, suite_default_app: \"chat\",",
        "product stub marks public desktop mode",
    );
    require_match(
        &common,
        r#"apps:\s*\["chat",\s*"drive"\],\s*preview_apps:\s*\["designer",\s*"fraud"\],"#,
        "product stub advertises chat/drive and preview apps",
    );
    require_text(
        &common,
        "if (u === \"/api/apps/catalog\")",
        "apps catalog stub route",
    );
    require_text(
        &common,
        "if (u.startsWith(\"/api/\") || u === \"/ws\")",
        "generic API/ws stub",
    );
    require_text(
        &common,
        "if (u.startsWith(\"/suite/\")) u = u.slice(6);",
        "suite prefix stripped",
    );
    require_text(
        &common,
        "if (u === \"/\") u = \"/tests/test-harness.html\";",
        "root maps to test harness",
    );
    require_text(
        &common,
        "if (!fp.startsWith(SUITE_DIR)) { res.writeHead(403); return res.end(); }",
        "traversal guard returns 403",
    );
    require_text(
        &common,
        "const HARNESS = `http://localhost:${PORT}/suite/tests/test-harness.html`;",
        "harness URL",
    );
}

#[test]
fn video_common_overlay_and_result_helpers_contract() {
    let common = suite("tests/webtest-video/00_common.js");
    for needle in [
        "function overlayScript(tcId, title, desc, stepLabels)",
        "#_ov{position:fixed;inset:0;z-index:999999;",
        "function activateStep(i)",
        "function completeStep(i, ok)",
        "function showResult(pass, detail)",
        "const W = 400;",
        "async function loadHarness(page)",
        "await page.goto(HARNESS, { waitUntil: \"load\", timeout: 15000 });",
        "await page.waitForSelector(\"#harness-ready\", { state: \"visible\", timeout: 10000 });",
        "GB7+BBSIA EVIDENCE",
        "document.getElementById('_res')",
    ] {
        require_text(&common, needle, &format!("video common keeps {needle}"));
    }
    require_text(
        &common,
        "const txt = pass ? \"PASS\" : \"FAIL\";",
        "result label mapping",
    );
    require_text(
        &common,
        "const cls = pass ? \"pass\" : \"fail\";",
        "result class mapping",
    );
    require_text(
        &common,
        "const cls = ok ? \"done\" : \"fail\";",
        "step status class mapping",
    );
    require_text(&common, "module.exports = {", "common exports helpers");
    require_text(&common, "VIDEOS_DIR,", "exports VIDEOS_DIR");
    require_text(&common, "GALLERY_PATH,", "exports GALLERY_PATH");
    require_text(&common, "startServer,", "exports startServer");
    require_text(&common, "overlayScript,", "exports overlayScript");
    require_text(&common, "activateStep,", "exports activateStep");
    require_text(&common, "completeStep,", "exports completeStep");
    require_text(&common, "showResult,", "exports showResult");
    require_text(&common, "loadHarness,", "exports loadHarness");
}

#[test]
fn video_common_stays_out_of_browser_automation_packages() {
    let common = suite("tests/webtest-video/00_common.js");
    for forbidden in ["playwright", "puppeteer", "selenium"] {
        assert!(
            !common.to_lowercase().contains(forbidden),
            "video common must not reference {forbidden}"
        );
    }
    // Gap: the JS suite starts a local HTTP server and drives a browser over
    // CDP; this Rust port cannot spawn Node/browser processes, so it asserts
    // the static server and overlay source contracts instead.
    require_text(&common, "const http = require(\"http\");", "node http server");
}
