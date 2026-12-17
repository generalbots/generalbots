use super::support::{
    code_only_lines, count_matches, forbid_text, line_count, read, require_text,
};

const UI_ROUTER: &str = "botui/src/ui_server/mod.rs";
const PROXY: &str = "botui/src/ui_server/proxy.rs";
const LOCAL: &str = "botui/src/ui_server/local_static.rs";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/83_local_partials_serving.js";

fn array_members(src: &str, name: &str) -> Vec<String> {
    let marker = format!("const {name}: &[&str] = &[");
    let start = src.find(&marker);
    assert!(start.is_some(), "missing allowlist constant <{name}>");
    let start = match start {
        Some(at) => at,
        None => return Vec::new(),
    };
    let open_rel = src[start + marker.len() - 1..].find('[');
    assert!(open_rel.is_some(), "unterminated allowlist <{name}>");
    let open = match open_rel {
        Some(rel) => start + marker.len() - 1 + rel,
        None => return Vec::new(),
    };
    let close_rel = src[open..].find("];");
    assert!(close_rel.is_some(), "unterminated allowlist <{name}>");
    let close = match close_rel {
        Some(rel) => open + rel,
        None => return Vec::new(),
    };
    let body = &src[open + 1..close];
    let mut members = Vec::new();
    let mut at = 0usize;
    loop {
        let q1_rel = body[at..].find('"');
        let q1 = match q1_rel {
            Some(rel) => at + rel,
            None => break,
        };
        let q2_rel = body[q1 + 1..].find('"');
        let q2 = match q2_rel {
            Some(rel) => q1 + 1 + rel,
            None => {
                assert!(false, "unterminated string in allowlist <{name}>");
                break;
            }
        };
        members.push(body[q1 + 1..q2].to_string());
        at = q2 + 1;
    }
    members
}

fn function_body(src: &str, signature: &str) -> String {
    let start = src.find(signature);
    assert!(start.is_some(), "missing function <{signature}>");
    let start = match start {
        Some(at) => at,
        None => return String::new(),
    };
    let open_rel = src[start..].find('{');
    assert!(open_rel.is_some(), "missing body for <{signature}>");
    let open = match open_rel {
        Some(rel) => start + rel,
        None => return String::new(),
    };
    let mut depth = 0i32;
    for (offset, ch) in src[open..].char_indices() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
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
fn local_partials_proxy_consults_local_helper_before_backend() {
    let local = read(LOCAL);
    let proxy = read(PROXY);
    let ui = read(UI_ROUTER);

    assert!(!local.is_empty(), "local static helper must ship");
    require_text(&ui, "pub mod local_static;", "helper is a ui_server module");

    let call = "crate::ui_server::local_static::try_serve_local_suite_asset(&uri, &method).await";
    assert_eq!(
        count_matches(&proxy, call),
        1,
        "proxy_api consults local helper exactly once"
    );
    let at_call = proxy.find(call);
    let at_backend = proxy.find("state.client.base_url()");
    let order_ok = match (at_call, at_backend) {
        (Some(call_at), Some(backend_at)) => call_at < backend_at,
        _ => false,
    };
    assert!(order_ok, "local serving must precede proxied backend target");
    let return_local = proxy.find("return local;");
    let return_ok = match (at_call, at_backend, return_local) {
        (Some(call_at), Some(backend_at), Some(ret)) => ret > call_at && ret < backend_at,
        _ => false,
    };
    assert!(
        return_ok,
        "a local hit must return immediately, before any proxy request"
    );

    require_text(&proxy, "pub async fn proxy_api(", "proxy_api still exists");
    let api_router = function_body(&ui, "fn create_api_router() -> Router<AppState>");
    let ws_router = function_body(&ui, "fn create_ws_router() -> Router<AppState>");
    require_text(
        &api_router,
        ".route(\"/*path\", any(proxy_api))",
        "/api/* falls back to the proxy",
    );
    require_text(
        &ws_router,
        ".route(\"/*path\", any(ws_proxy))",
        "/ws falls back to the WS proxy",
    );
    for needle in [
        ".route(\"/health\", get(health))",
        ".route(\"/cloud/login\", get(redirect_to_login))",
        ".route(\"/cloud/signup\", get(redirect_to_signup))",
        "for dir in SUITE_DIRS",
    ] {
        require_text(&ui, needle, "ui routes unchanged");
    }
    assert_eq!(
        count_matches(&ui, ".route(\"/suite/:dir/partials/*path\", any(proxy_api))"),
        1,
        "the embed-ui partial route registration is preserved"
    );
    require_text(
        &ui,
        ".route(&format!(\"/suite/{dir}/partials/*path\"), any(proxy_api))",
        "disk-served partial route registration is preserved",
    );
}

#[test]
fn local_partials_scope_and_static_suffix_gate() {
    let local = read(LOCAL);
    let segments = array_members(&local, "LOCAL_SEGMENTS");
    assert_eq!(segments.len(), 4, "exactly four proxied suite suffixes eligible");
    for wanted in ["partials", "fragments", "modals", "forms"] {
        assert!(
            segments.iter().any(|item| item == wanted),
            "{wanted} must be served locally"
        );
    }
    for forbidden in ["api", "ws"] {
        assert!(
            !segments.iter().any(|item| item == forbidden),
            "{forbidden} must never be served locally"
        );
    }

    let suffixes = array_members(&local, "STATIC_SUFFIXES");
    for wanted in [".html", ".js", ".css"] {
        assert!(
            suffixes.iter().any(|item| item == wanted),
            "{wanted} must be eligible"
        );
    }

    let gate = function_body(
        &local,
        "pub fn is_local_suite_asset(method: &Method, path: &str) -> bool",
    );
    for needle in [
        "Method::GET",
        "Method::HEAD",
        "strip_prefix(\"/suite/\")",
        "(_, Some(segment)) if LOCAL_SEGMENTS.contains(&segment)",
        "is_safe_relative_path(rest)",
        "STATIC_SUFFIXES.iter().any",
    ] {
        require_text(&gate, needle, "local asset gate");
    }
}

#[test]
fn local_partials_serving_uses_botui_ui_without_backend() {
    let local = read(LOCAL);
    for needle in [
        "ServeDir::new(root)",
        "service.call(request).await",
        "serve_from_disk(&get_ui_root(), uri, method)",
        "Assets::get(asset_path)",
        "no-cache",
    ] {
        require_text(&local, needle, "local server implementation");
    }
    let code = code_only_lines(&local);
    for forbidden in ["BOTUI_PATH", "base_url", "reqwest", "proxy_api"] {
        forbid_text(&code, forbidden, "local helper must not depend on backend");
    }
}

#[test]
fn local_partials_classifier_unit_tests_and_guard_registration() {
    let local = read(LOCAL);
    let body = function_body(&local, "fn api_ws_cloud_and_writes_are_never_locally_served()");
    for needle in [
        "\"/api/chat\"",
        "\"/api/files/write\"",
        "\"/ws/task-progress\"",
        "\"/cloud/partials/sidebar.html\"",
        "&Method::POST",
    ] {
        require_text(&body, needle, "classifier unit test pins proxied path");
    }
    let disk = function_body(&local, "async fn disk_serving_reads_the_local_tree_and_misses_fall_through()");
    for needle in ["std::fs::write", "is_some()", "is_none()"] {
        require_text(&disk, needle, "disk serving unit test");
    }

    let guard = read(GUARD);
    assert!(guard.len() > 4000, "guard must be a non-trivial assertion set");
    assert!(
        line_count(&guard) < 450,
        "guard must stay under 450 lines"
    );
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/83_local_partials_serving\")",
        "guard 83 registered in runner",
    );
}
