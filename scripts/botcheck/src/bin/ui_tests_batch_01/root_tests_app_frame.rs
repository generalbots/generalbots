use super::*;

#[test]
fn app_frame_source() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let module = "botui/ui/suite/chat/modules/73_app_frame.js";
    checks.file_contains(&root, module, "window.AppFrame = {", "AppFrame is exported");
    checks.file_contains(&root, module, "prefersInline: preferInline", "prefersInline is exported");
    checks.file_contains(&root, module, "frameSource: frameSource", "frameSource is exported");
    checks.file_contains(&root, module, "loopbackHost: loopbackHost", "loopbackHost is exported");
    checks.file_contains(
        &root,
        module,
        "desktopAssetOrigin: desktopAssetOrigin",
        "desktopAssetOrigin is exported",
    );

    let sandbox_url = "http://127.0.0.1:8081/sandbox/ui/9f0a?t=tok";
    let server_url = "http://127.0.0.1:8080/sandbox/ui/9f0a?t=tok";
    let payload = app_frame::Payload {
        url: sandbox_url,
        html_base64: None,
    };
    let payload_inline = app_frame::Payload {
        url: sandbox_url,
        html_base64: Some("PGgxPmhpPC9oMT4="),
    };

    let pages = [
        ("tauri://localhost/suite/desktop.html", false, true),
        ("asset://localhost/suite/desktop.html", false, true),
        ("http://tauri.localhost/suite/desktop.html", false, true),
        ("http://localhost:3000/chat", true, false),
        ("http://127.0.0.1:5858/suite/desktop.html", true, false),
        ("https://beiner.generalbots.org/drive", false, false),
    ];
    for (page_href, expected_loopback, expected_desktop) in pages {
        checks.check(
            app_frame::loopback_host(page_href) == expected_loopback,
            format!("loopbackHost({page_href}) = {expected_loopback}"),
        );
        checks.check(
            app_frame::desktop_asset_origin(page_href) == expected_desktop,
            format!("desktopAssetOrigin({page_href}) = {expected_desktop}"),
        );
    }

    let desktop_pages = [
        "tauri://localhost/suite/desktop.html",
        "asset://localhost/suite/desktop.html",
        "http://tauri.localhost/suite/desktop.html",
    ];
    for page_href in desktop_pages {
        checks.check(
            app_frame::prefers_inline(Some(&payload_inline), page_href),
            format!("inline document wins on {page_href}"),
        );
        checks.check(
            app_frame::frame_source(Some(&payload_inline), page_href, None).is_none(),
            format!("no network source when the inline document exists on {page_href}"),
        );
        checks.check(
            app_frame::frame_source(Some(&payload), page_href, None).as_deref()
                == Some(server_url),
            format!("loopback 8081 URL is rewritten to the sidecar origin on {page_href}"),
        );
    }

    let loopback_pages = [
        "http://localhost:3000/chat",
        "http://127.0.0.1:5858/suite/desktop.html",
    ];
    for page_href in loopback_pages {
        checks.check(
            !app_frame::prefers_inline(Some(&payload), page_href),
            format!("loopback page keeps the URL on {page_href}"),
        );
        checks.check(
            app_frame::frame_source(Some(&payload), page_href, None).as_deref()
                == Some(sandbox_url),
            format!("loopback URL unchanged on {page_href}"),
        );
    }

    let remote = "https://beiner.generalbots.org/drive";
    checks.check(
        app_frame::prefers_inline(Some(&payload), remote),
        "remote page prefers the inline document",
    );
    checks.check(
        app_frame::frame_source(Some(&payload), remote, None).is_none(),
        "remote page never loads a loopback URL",
    );
    let cdn_payload = app_frame::Payload {
        url: "https://cdn.example/app.html",
        html_base64: None,
    };
    checks.check(
        app_frame::frame_source(Some(&cdn_payload), remote, None).as_deref()
            == Some("https://cdn.example/app.html"),
        "non-loopback URL is loaded as-is",
    );

    let configured = app_frame::frame_source(
        Some(&payload),
        "tauri://localhost/suite/desktop.html",
        Some("http://127.0.0.1:5858/"),
    );
    checks.check(
        configured.as_deref() == Some("http://127.0.0.1:5858/sandbox/ui/9f0a?t=tok"),
        "__GB_SERVER_ORIGIN__ drives the rewrite",
    );

    checks.finish("app_frame_source");
}

