use super::{exec_start_line, is_safe_entry, resolve_web_entry, validate_manifest_entries};

fn f(path: &str) -> serde_json::Value {
    serde_json::json!({ "path": path, "content": [1, 2, 3] })
}

fn pkg_json(manifest: &str) -> serde_json::Value {
    let bytes: Vec<serde_json::Value> = manifest
        .as_bytes()
        .iter()
        .map(|b| serde_json::json!(b))
        .collect();
    serde_json::json!({ "path": "package.json", "content": bytes })
}

fn cargo_toml(manifest: &str) -> serde_json::Value {
    let bytes: Vec<serde_json::Value> = manifest
        .as_bytes()
        .iter()
        .map(|b| serde_json::json!(b))
        .collect();
    serde_json::json!({ "path": "Cargo.toml", "content": bytes })
}

#[test]
fn cargo_app_is_detected_and_never_gets_static_fallback() {
    let manifest = cargo_toml(
        "[package]\nname = \"rust-starter\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    let runnable = resolve_web_entry(&[manifest.clone(), f("src/main.rs")]);
    assert!(runnable.is_rust);
    assert_eq!(runnable.entry, "target/release/rust-starter");
    assert_eq!(runnable.manifest.as_deref(), Some("Cargo.toml"));
    assert!(!runnable.needs_static_fallback);
    assert!(runnable.unsupported_reason.is_none());

    let unsupported = resolve_web_entry(&[manifest, f("index.html")]);
    assert!(unsupported.unsupported_reason.is_some());
    assert!(!unsupported.needs_static_fallback);
}

#[test]
fn pure_static_gets_generated_fallback() {
    let r = resolve_web_entry(&[f("index.html"), f("style.css")]);
    assert!(
        r.needs_static_fallback,
        "static site must get generated server.js"
    );
    assert_eq!(r.entry, "server.js");
    assert!(!r.is_python);
}

#[test]
fn user_server_js_is_real_entry_never_clobbered() {
    // #1276 regression: an Express app's server.js must NOT degrade to the
    // "No web app yet" static fallback page.
    let r = resolve_web_entry(&[f("server.js"), f("index.html")]);
    assert_eq!(r.entry, "server.js");
    assert!(
        !r.needs_static_fallback,
        "real server.js clobbered by static fallback"
    );
    assert!(!r.is_python);
}

#[test]
fn declared_entry_wins_over_starter_index_js() {
    // The agent builds the app in src/main.js while a starter index.js
    // template still exists — index.js must not shadow the real app.
    let pkg = pkg_json(r#"{"main":"src/main.js","scripts":{"start":"node src/main.js"}}"#);
    let r = resolve_web_entry(&[f("index.js"), f("src/main.js"), pkg]);
    assert_eq!(r.entry, "src/main.js");
    assert!(!r.needs_static_fallback);
}

#[test]
fn start_script_node_form_is_declared_entry() {
    let pkg = pkg_json(r#"{"scripts":{"start":"node app.js"}}"#);
    let r = resolve_web_entry(&[pkg, f("app.js")]);
    assert_eq!(r.entry, "app.js");
    assert!(!r.needs_static_fallback);
}

#[test]
fn server_js_wins_over_starter_index_js() {
    // Prod regression (#custom E2E): the scaffold seeds `index.js`, the
    // agent writes `server.js`; Run started the untouched starter and the
    // browser showed "Vibe Node" instead of the built app.
    let r = resolve_web_entry(&[f("index.js"), f("server.js"), f("README.md")]);
    assert_eq!(r.entry, "server.js");
    assert!(!r.needs_static_fallback);
}

#[test]
fn python_entry_runs_with_python3() {
    let r = resolve_web_entry(&[f("app.py"), f("requirements.txt"), f("templates/x.html")]);
    assert!(r.is_python);
    assert_eq!(r.entry, "app.py");
    assert!(!r.needs_static_fallback, "python app must not be clobbered");
}

#[test]
fn node_entry_shadows_python_entry() {
    // A real node app wins even when a stray .py exists.
    let r = resolve_web_entry(&[f("index.js"), f("util.py")]);
    assert!(!r.is_python);
    assert_eq!(r.entry, "index.js");
    assert!(!r.needs_static_fallback);
}

#[test]
fn nested_python_entry_keeps_full_relative_path() {
    let r = resolve_web_entry(&[f("backend/main.py")]);
    assert!(r.is_python);
    assert_eq!(r.entry, "backend/main.py");
}

#[test]
fn hostile_manifest_entry_is_refused() {
    // #2655: a crafted `main` must not inject another systemd directive.
    let pkg = pkg_json(r#"{"main":"dist/index.js\n[Service]\nUser=root"}"#);
    assert!(validate_manifest_entries(&[pkg.clone()]).is_err());
    let r = resolve_web_entry(&[pkg]);
    assert!(
        !r.entry.contains('\n'),
        "newline reached ExecStart: {:?}",
        r.entry
    );
    assert!(!r.entry.contains("[Service]"));
    assert!(r.needs_static_fallback);
}

#[test]
fn hostile_start_script_entry_is_refused() {
    let pkg = pkg_json(r#"{"scripts":{"start":"node dist/x.js; echo pwned"}}"#);
    assert!(validate_manifest_entries(&[pkg.clone()]).is_err());
    let r = resolve_web_entry(&[pkg]);
    assert!(
        !r.entry.contains(';'),
        "shell metacharacter reached ExecStart"
    );
}

#[test]
fn unsafe_entry_shapes_are_rejected() {
    for entry in [
        "/etc/passwd",
        "../evil.js",
        "dist/../../evil.js",
        "dist//index.js",
        "x\ny",
        "x\0y",
        "x%y",
        "x;y",
        "x$y",
        "x y",
        "",
    ] {
        assert!(!is_safe_entry(entry), "entry must be rejected: {entry:?}");
    }
    assert!(is_safe_entry("dist/index.js"));
    assert!(is_safe_entry("src/main.js"));
}

#[test]
fn exec_start_line_never_emits_extra_directives() {
    assert!(exec_start_line("/usr/bin/node", "x\n[Service]\nUser=root").is_err());
    let line = match exec_start_line("/usr/bin/node", "dist/index.js") {
        Ok(line) => line,
        Err(error) => panic!("exec_start_line failed: {error}"),
    };
    assert_eq!(line, "ExecStart=/usr/bin/node /opt/vibe/app/dist/index.js");
    assert!(!line.contains('\n'));
}
