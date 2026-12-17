use super::support::{
    compact, count_matches, exists, find_index, forbid_text, line_count, read, require_text,
};

const CLOUD: &str = "botui/src/ui_server/cloud.rs";
const UI_ROUTER: &str = "botui/src/ui_server/mod.rs";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/89_cloud_shared_assets.js";

fn function_body(src: &str, signature: &str) -> String {
    let start = find_index(src, signature, "missing function signature");
    let open = find_index(&src[start..], "{", "missing function body") + start;
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    for (offset, byte) in bytes[open..].iter().enumerate() {
        if *byte == b'{' {
            depth += 1;
        } else if *byte == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                let end = open + offset;
                return src[open + 1..end].to_string();
            }
        }
    }
    assert!(false, "unbalanced body for <{signature}>");
    String::new()
}

#[test]
fn cloud_router_registers_palette_identity_and_manifest_as_literal_routes() {
    let ui = read(UI_ROUTER);
    assert!(
        ui.len() > 8000,
        "non-vacuity: mod.rs is the shipped router module, not a stub"
    );
    let body = compact(&function_body(
        &ui,
        "pub fn configure_cloud_router() -> Router",
    ));

    require_text(
        &body,
        ".route(\"/suite/css/palette-tokens.css\",get(serve_cloud_shared_asset)",
        "the palette CSS must be a literal cloud route",
    );
    require_text(
        &body,
        ".route(\"/suite/css/identity-tokens.css\",get(serve_cloud_shared_asset)",
        "the DESIGN-SYSTEM identity tokens must be a literal cloud route",
    );
    require_text(
        &body,
        ".route(\"/manifest.webmanifest\",get(serve_cloud_shared_asset)",
        "the PWA manifest must be a literal cloud route",
    );
    assert_eq!(
        count_matches(&body, "get(serve_cloud_shared_asset)"),
        3,
        "exactly three shared-asset routes may be registered on the cloud origin"
    );

    require_text(
        &body,
        ".route(\"/cloud/login\",get(redirect_to_login))",
        "login redirect must be unchanged",
    );
    require_text(
        &body,
        ".route(\"/cloud/signup\",get(redirect_to_signup))",
        "signup redirect must be unchanged",
    );
    require_text(
        &body,
        ".fallback(get(serve_cloud_fallback))",
        "cloud page fallback must be unchanged",
    );
    require_text(
        &body,
        ".route(\"/cloud/*path\",get(serve_cloud))",
        "legacy cloud asset route must be unchanged",
    );
    forbid_text(
        &body,
        ".route(\"/login\"",
        "login must never be served locally on port 4000",
    );
    forbid_text(
        &body,
        ".route(\"/signup\"",
        "signup must never be served locally on port 4000",
    );

    forbid_text(
        &body,
        "nest_service",
        "cloud router must not gain broad ServeDir nests",
    );
    forbid_text(
        &body,
        "ServeDir",
        "cloud router must not gain a wildcard static service",
    );
    assert_eq!(
        count_matches(&body, ".route(\"/suite/css/"),
        2,
        "only the two pinned token CSS paths may be /suite/ routes on port 4000"
    );
}

#[test]
fn mime_types_are_pinned_in_an_allowlist_and_consumed_by_handler() {
    let src = read(CLOUD);
    assert!(
        src.len() > 10000,
        "non-vacuity: cloud.rs is the shipped cloud handler module"
    );

    require_text(
        &src,
        "const CLOUD_SHARED_ASSETS: &[(&str, &str)] = &[",
        "the shared-asset allowlist must exist",
    );
    require_text(
        &src,
        "(\"suite/css/palette-tokens.css\", \"text/css\"),",
        "palette CSS must be pinned to text/css",
    );
    require_text(
        &src,
        "(\"suite/css/identity-tokens.css\", \"text/css\"),",
        "identity tokens must be pinned to text/css",
    );
    require_text(
        &src,
        "(\"manifest.webmanifest\", \"application/manifest+json\"),",
        "the manifest must be pinned to application/manifest+json",
    );

    let mimes = function_body(
        &src,
        "fn cloud_shared_asset_mime(path: &str) -> Option<&'static str>",
    );
    require_text(
        &mimes,
        "CLOUD_SHARED_ASSETS",
        "the resolver must read the pinned allowlist",
    );
    require_text(
        &mimes,
        ".find(|(asset, _)| *asset == path)",
        "lookup must be an exact allowlist match",
    );
    require_text(
        &mimes,
        ".map(|(_, mime)| *mime)",
        "the pinned MIME must be returned",
    );
    forbid_text(
        &mimes,
        "mime_guess",
        "MIME must be pinned, never inferred from the extension",
    );

    let sig_at = find_index(
        &src,
        "pub async fn serve_cloud_shared_asset(",
        "the shared-asset handler must exist",
    );
    let decl_end = find_index(&src[sig_at..], "{", "missing handler body") + sig_at;
    let decl = &src[sig_at..decl_end];
    let handler = function_body(&src, "pub async fn serve_cloud_shared_asset(");
    require_text(
        decl,
        "axum::extract::OriginalUri(uri): axum::extract::OriginalUri",
        "literal routes have no Path param; the filename comes from OriginalUri",
    );
    require_text(
        &handler,
        "cloud_shared_asset_mime(filename)",
        "the handler must use the pinned mapping",
    );
    require_text(
        &handler,
        "axum::http::header::CONTENT_TYPE, mime",
        "the pinned MIME must be sent as Content-Type",
    );
    require_text(
        &handler,
        "StatusCode::NOT_FOUND",
        "an unknown path must 404, not be file-served",
    );
    require_text(
        &handler,
        "get_ui_root()",
        "dev builds must read botui's own ui/ tree",
    );
    require_text(
        &handler,
        "resolve_static_path(&root, &root.join(filename))",
        "the local read must be containment-checked",
    );
    require_text(
        &handler,
        "Assets::get(filename)",
        "embedded builds must serve the embedded ui tree",
    );

    let code = compact(&handler);
    for forbidden in [
        "mime_guess",
        "base_url",
        "BOTUI_PATH",
        "reqwest",
        "cloud_root",
    ] {
        forbid_text(
            &code,
            forbidden,
            &format!("handler must not contain {forbidden}"),
        );
    }

    let unit = function_body(&src, "fn cloud_shared_assets_pin_their_content_types()");
    require_text(
        &unit,
        "Some(\"text/css\")",
        "unit test must pin the CSS MIME",
    );
    require_text(
        &unit,
        "Some(\"application/manifest+json\")",
        "unit test must pin the manifest MIME",
    );
}

#[test]
fn all_pinned_assets_exist_in_local_ui_tree() {
    let css = "botui/ui/suite/css/palette-tokens.css";
    let identity = "botui/ui/suite/css/identity-tokens.css";
    let manifest = "botui/ui/manifest.webmanifest";
    assert!(
        exists(css),
        "palette-tokens.css must ship in botui/ui/suite/css"
    );
    assert!(
        exists(identity),
        "identity-tokens.css must ship in botui/ui/suite/css"
    );
    assert!(
        exists(manifest),
        "manifest.webmanifest must ship at the ui root"
    );
    assert!(
        read(css).chars().count() > 200,
        "non-vacuity: the CSS is a real theme file"
    );
    require_text(
        &read(identity),
        "--id-paper:",
        "non-vacuity: the identity CSS defines the design-system tokens",
    );
    let mf = read(manifest);
    assert!(
        mf.contains("\"name\"") && mf.contains("\"icons\""),
        "non-vacuity: the manifest is a real PWA document"
    );
}

#[test]
fn shared_assets_guard_is_registered_and_focused() {
    let src = read(GUARD);
    assert!(
        src.len() > 4500,
        "guard must be a non-trivial assertion set"
    );
    assert!(
        line_count(&src) < 450,
        "guard must stay under 450 lines"
    );
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/89_cloud_shared_assets\");",
        "the guard must be registered in webtest-office-fidelity.js to run in CI",
    );
}
