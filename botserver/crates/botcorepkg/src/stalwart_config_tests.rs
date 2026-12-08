//! Tests for the generated Stalwart configuration (issue #3105).

use super::*;
use std::collections::HashMap;
use std::path::PathBuf;

fn temp_stack(tag: &str) -> PathBuf {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("gbo-stalwart-{tag}-{}-{unique}", std::process::id()))
}

fn inputs(tag: &str) -> StalwartConfigInputs {
    StalwartConfigInputs::new(temp_stack(tag), "Example.ORG.")
}

#[test]
fn render_declares_server_storage_store_and_every_listener() {
    let rendered = render_stalwart_config(&inputs("base"));

    for section in [
        "[server]",
        "[storage]",
        "[store.\"rocksdb\"]",
        "[directory.\"internal\"]",
    ] {
        assert!(rendered.contains(section), "missing section {section}");
    }
    assert!(rendered.contains("[server.listener.smtp]\n"));
    // #3163 — the mailbox is served on implicit TLS only; a plaintext IMAP
    // listener must not be rendered (see `no_plaintext_listener_is_published`).
    assert!(
        !rendered.contains("[server.listener.imap]\n"),
        "the generated configuration must not open a plaintext IMAP listener"
    );
    assert!(rendered.contains("[server.listener.submissions]\n"));
    assert!(rendered.contains("[server.listener.imaps]\n"));
    assert!(rendered.contains("[server.listener.http]\n"));

    let parsed: toml::Value = toml::from_str(&rendered).expect("rendered config is valid TOML");
    assert_eq!(
        parsed
            .get("server")
            .and_then(|server| server.get("hostname"))
            .and_then(toml::Value::as_str),
        Some("mail.example.org")
    );
    validate_rendered(&rendered).expect("rendered config passes its own guard");
}

#[test]
fn every_component_port_has_a_declared_listener() {
    let mut components = HashMap::new();
    crate::installer_regs::register_email(&mut components);
    let email = components.get("email").expect("email component is registered");

    let rendered = render_stalwart_config(&inputs("ports"));
    for port in &email.ports {
        let expected = format!(":{port}\"");
        assert!(
            rendered.contains(&expected),
            "component port {port} has no listener: {}",
            rendered
        );
    }

    let mut rendered_ports: Vec<u16> = LISTENERS.iter().map(|listener| listener.port).collect();
    rendered_ports.sort_unstable();
    let mut component_ports = email.ports.clone();
    component_ports.sort_unstable();
    assert_eq!(rendered_ports, component_ports);
}

#[test]
fn health_probe_protocol_matches_the_http_listener() {
    let rendered = render_stalwart_config(&inputs("health"));
    let parsed: toml::Value = toml::from_str(&rendered).expect("rendered config is valid TOML");
    let implicit = parsed
        .get("server")
        .and_then(|server| server.get("listener"))
        .and_then(|listeners| listeners.get("http"))
        .and_then(|listener| listener.get("tls"))
        .and_then(|tls| tls.get("implicit"))
        .and_then(toml::Value::as_bool);
    assert_eq!(implicit, Some(true), "http listener must use implicit TLS");

    let mut components = HashMap::new();
    crate::installer_regs::register_email(&mut components);
    let email = components.get("email").expect("email component is registered");
    assert!(
        email.check_cmd.contains(&format!("https://localhost:{HTTP_PORT}/health")),
        "check_cmd must probe the https listener: {}",
        email.check_cmd
    );
}

#[test]
fn install_links_the_archived_binary_name() {
    let mut components = HashMap::new();
    crate::installer_regs::register_email(&mut components);
    let email = components.get("email").expect("email component is registered");

    // The release archive extracts `stalwart`; the start command and the
    // generated config expect `stalwart-mail`, so the post-install step must
    // create that name.
    assert!(email.exec_cmd.contains("stalwart-mail"));
    assert!(
        email
            .post_install_cmds_linux
            .iter()
            .any(|command| command.contains("stalwart-mail")),
        "post-install must link stalwart -> stalwart-mail: {:?}",
        email.post_install_cmds_linux
    );
}

#[test]
fn render_is_deterministic_and_has_no_tenant_literal() {
    let root = temp_stack("determinism");
    let first = render_stalwart_config(&StalwartConfigInputs::new(&root, "example.org"));
    let second = render_stalwart_config(&StalwartConfigInputs::new(&root, "example.org"));
    assert_eq!(first, second);
    assert!(first.contains("example.org"));
    assert!(!first.contains("botserver.local"));
}

#[test]
fn paths_are_derived_from_the_stack_root() {
    let stack = temp_stack("paths");
    let rendered = render_stalwart_config(&StalwartConfigInputs::new(&stack, "example.org"));
    let store = stack.join("data").join("email").join("store");
    assert!(rendered.contains(&format!(
        "path = \"{}\"",
        store.to_string_lossy().replace('\\', "/")
    )));
}

#[test]
fn tls_block_appears_only_with_certificate_material() {
    let plain = render_stalwart_config(&inputs("tls-none"));
    assert!(!plain.contains("[server.tls]"));

    let mut with_tls = inputs("tls-some");
    with_tls.tls = Some(with_tls.tls_paths());
    let rendered = render_stalwart_config(&with_tls);
    assert!(rendered.contains("[server.tls]"));
    assert!(rendered.contains("certificate = \"file://"));
    assert!(rendered.contains("private-key = \"file://"));
    validate_rendered(&rendered).expect("config with TLS is valid");
}

#[test]
fn write_is_idempotent_and_keeps_the_previous_bytes() {
    let root = temp_stack("write");
    let target = config_path(&root);
    let rendered = render_stalwart_config(&StalwartConfigInputs::new(&root, "example.org"));

    let first = write_stalwart_config(&target, &rendered).expect("first write");
    assert_eq!(first, StalwartConfigOutcome::Written);

    let bytes = std::fs::read_to_string(&target).expect("config exists");
    let second = write_stalwart_config(&target, &rendered).expect("second write");
    assert_eq!(second, StalwartConfigOutcome::Unchanged);
    assert_eq!(std::fs::read_to_string(&target).expect("config exists"), bytes);

    let changed = rendered.replace("max-connections = 8192", "max-connections = 4096");
    let third = write_stalwart_config(&target, &changed).expect("third write");
    match third {
        StalwartConfigOutcome::WrittenWithBackup(path) => {
            assert!(path.exists(), "backup must exist");
            assert_eq!(std::fs::read_to_string(&path).expect("backup"), bytes);
        }
        other => panic!("expected a backup, got {other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&target).expect("config exists"), changed);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn validation_rejects_a_listener_on_the_wrong_port() {
    let rendered = render_stalwart_config(&inputs("invalid"))
        .replace("0.0.0.0:25", "0.0.0.0:2525");
    let error = validate_rendered(&rendered).expect_err("wrong port must be rejected");
    assert!(error.contains("25"), "unexpected error: {error}");
}

#[test]
fn admin_secret_is_generated_once_and_rendered() {
    let root = temp_stack("admin");
    let mut first = StalwartConfigInputs::new(&root, "example.org");
    first.admin_secret = ensure_admin_secret(&first).expect("secret is generated");
    let secret = first.admin_secret.clone().expect("secret value");
    assert_eq!(secret.len(), 32);

    let mut second = StalwartConfigInputs::new(&root, "example.org");
    second.admin_secret = ensure_admin_secret(&second).expect("secret is reused");
    assert_eq!(second.admin_secret, Some(secret.clone()));

    let rendered = render_stalwart_config(&second);
    assert!(rendered.contains("[authentication.fallback-admin]"));
    assert!(rendered.contains(&format!("secret = \"{secret}\"")));
    // The config may name the admin in a comment; what must never appear is a
    // plaintext password assignment (the secret lives in the Vault/stack file).
    assert!(!rendered.contains("password ="));
    validate_rendered(&rendered).expect("config with an admin is valid");

    let _ = std::fs::remove_dir_all(&root);
}
