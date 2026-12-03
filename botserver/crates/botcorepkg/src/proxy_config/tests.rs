use super::*;
use crate::infra_defaults::TlsMode;

fn defaults(tls: TlsMode) -> InfraDefaults {
    let mut defaults = InfraDefaults::for_single_host("example.test", "127.0.0.1");
    defaults.tls_mode = tls;
    defaults.acme_email = "ops@example.test".to_string();
    defaults
}

fn ports() -> ProxyUpstreams {
    ProxyUpstreams {
        botserver: 8080,
        botui: 3000,
        login: 5000,
        alm: 4747,
    }
}

fn site_block_lines(rendered: &str) -> Vec<&str> {
    rendered
        .lines()
        .filter(|line| {
            line.ends_with(" {")
                && !line.starts_with('(')
                && !line.starts_with('\t')
                && !line.starts_with(' ')
                && line.trim() != "{"
        })
        .collect()
}

#[test]
fn every_rendered_host_appears_once_as_a_site_block() {
    let rendered = render_caddyfile(&defaults(TlsMode::Internal), ports());
    let blocks = site_block_lines(&rendered);
    assert_eq!(blocks.len(), 4, "one block per default site");
    assert_eq!(rendered.matches("reverse_proxy 127.0.0.1:").count(), 4);

    for site in site_routes(&defaults(TlsMode::Internal), ports()) {
        let block = format!("{} {{", site.host);
        assert_eq!(
            rendered.matches(&block).count(),
            1,
            "host {} must appear exactly once",
            site.host
        );
        assert!(rendered.contains(&format!(
            "reverse_proxy 127.0.0.1:{}",
            site.upstream_port
        )));
    }
}

#[test]
fn the_default_sites_cover_the_four_platform_hosts() {
    let routes = site_routes(&defaults(TlsMode::Acme), ports());
    let hosts: Vec<&str> = routes.iter().map(|site| site.host.as_str()).collect();
    assert_eq!(
        hosts,
        vec![
            "system.example.test",
            "chat.example.test",
            "login.example.test",
            "alm.example.test"
        ]
    );
    // DNS-only / undecided roles never become proxy sites.
    let rendered = render_caddyfile(&defaults(TlsMode::Acme), ports());
    for role in [
        "ns.example.test",
        "api.example.test",
        "suite.example.test",
        "cloud.example.test",
        "mail-admin.example.test",
    ] {
        assert!(!rendered.contains(role), "{role} must not be proxied yet");
    }
}

#[test]
fn internal_mode_emits_tls_internal_and_acme_does_not() {
    let internal = render_caddyfile(&defaults(TlsMode::Internal), ports());
    assert_eq!(internal.matches("\ttls internal\n").count(), 4);

    let acme = render_caddyfile(&defaults(TlsMode::Acme), ports());
    assert!(!acme.contains("tls internal"));
}

#[test]
fn the_renderer_only_uses_values_from_the_structs() {
    let mut custom = InfraDefaults::for_single_host("custom.example.test", "127.0.0.1");
    custom.acme_email = "acme@custom.example.test".to_string();
    let custom_ports = ProxyUpstreams {
        botserver: 18080,
        botui: 13000,
        login: 15000,
        alm: 14747,
    };

    let rendered = render_caddyfile(&custom, custom_ports);
    for expected in [
        "system.custom.example.test {",
        "chat.custom.example.test {",
        "login.custom.example.test {",
        "alm.custom.example.test {",
        "reverse_proxy 127.0.0.1:18080",
        "reverse_proxy 127.0.0.1:13000",
        "reverse_proxy 127.0.0.1:15000",
        "reverse_proxy 127.0.0.1:14747",
        "email acme@custom.example.test",
        "admin off",
    ] {
        assert!(rendered.contains(expected), "missing {expected} in:\n{rendered}");
    }
}

#[test]
fn an_empty_acme_email_omits_the_global_directive() {
    let mut defaults = defaults(TlsMode::Internal);
    defaults.acme_email.clear();
    let rendered = render_caddyfile(&defaults, ports());
    assert!(!rendered.contains("\temail "));
}

#[test]
fn identical_defaults_produce_identical_bytes_and_leave_the_file_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut defaults = defaults(TlsMode::Internal);
    defaults.stack_path = dir.path().to_path_buf();

    let first = ensure_default_caddyfile(&defaults, ports()).expect("first write");
    assert_eq!(first.outcome, WriteOutcome::Created);
    assert!(first.path.ends_with("conf/Caddyfile"));

    let before = std::fs::read(&first.path).expect("read generated file");
    let second = ensure_default_caddyfile(&defaults, ports()).expect("second write");
    let after = std::fs::read(&second.path).expect("read generated file");

    assert_eq!(second.outcome, WriteOutcome::Unchanged);
    assert_eq!(before, after);
    assert!(second.backup.is_none());
    assert_eq!(before, render_caddyfile(&defaults, ports()).into_bytes());
}

#[cfg(unix)]
#[test]
fn the_generated_file_is_world_readable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut defaults = defaults(TlsMode::Internal);
    defaults.stack_path = dir.path().to_path_buf();

    let write = ensure_default_caddyfile(&defaults, ports()).expect("write");
    let mode = std::fs::metadata(&write.path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o644);
}

#[test]
fn an_edited_file_is_backed_up_before_it_is_replaced() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut defaults = defaults(TlsMode::Internal);
    defaults.stack_path = dir.path().to_path_buf();
    let path = dir.path().join("conf/Caddyfile");
    std::fs::create_dir_all(path.parent().expect("conf dir")).expect("conf dir");
    std::fs::write(&path, "operator edit\n").expect("seed file");

    let write = ensure_default_caddyfile(&defaults, ports()).expect("replace");
    let backup = write.backup.expect("backup path");
    assert_eq!(write.outcome, WriteOutcome::Replaced);
    assert_eq!(
        std::fs::read_to_string(backup).expect("backup contents"),
        "operator edit\n"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("generated contents"),
        render_caddyfile(&defaults, ports())
    );
}

#[test]
fn changing_defaults_replaces_the_file_and_keeps_a_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut first = defaults(TlsMode::Internal);
    first.stack_path = dir.path().to_path_buf();
    ensure_default_caddyfile(&first, ports()).expect("first write");

    let mut second = first.clone();
    second.tls_mode = TlsMode::Acme;
    let write = ensure_default_caddyfile(&second, ports()).expect("second write");

    assert_eq!(write.outcome, WriteOutcome::Replaced);
    assert!(write.backup.is_some());
    let text = std::fs::read_to_string(&write.path).expect("generated contents");
    assert!(!text.contains("tls internal"));
}

#[cfg(unix)]
#[test]
fn a_validation_failure_returns_the_output_and_does_not_panic() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let caddy = dir.path().join("caddy");
    std::fs::write(&caddy, "#!/bin/sh\necho 'bad site block' >&2\nexit 1\n")
        .expect("fake caddy");
    std::fs::set_permissions(&caddy, std::fs::Permissions::from_mode(0o755))
        .expect("chmod fake caddy");
    let config = dir.path().join("Caddyfile");
    std::fs::write(&config, "not a caddyfile\n").expect("config");

    let error = validate_caddyfile(&caddy, &config).expect_err("validation must fail");
    let message = format!("{error:#}");
    assert!(message.contains("bad site block"), "got: {message}");
    assert!(message.contains("caddy validate rejected"));
}

#[cfg(unix)]
#[test]
fn a_valid_file_is_accepted_by_the_validator() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let caddy = dir.path().join("caddy");
    std::fs::write(&caddy, "#!/bin/sh\nexit 0\n").expect("fake caddy");
    std::fs::set_permissions(&caddy, std::fs::Permissions::from_mode(0o755))
        .expect("chmod fake caddy");
    let config = dir.path().join("Caddyfile");
    std::fs::write(&config, "{\n\tadmin off\n}\n").expect("config");

    validate_caddyfile(&caddy, &config).expect("validation must pass");
}

#[test]
fn the_hardener_target_uses_the_generated_path() {
    let target = ProxyTarget::from_defaults();
    assert!(
        target.config_path.ends_with("/conf/Caddyfile"),
        "got {}",
        target.config_path
    );
    assert!(!target.container.is_empty());
}
