use super::*;
use crate::installer_vault::secret_store::{lease_ttl_config_lines, SIDECAR_TOKEN_PERIOD};

fn vault() -> ComponentConfig {
    let mut components = HashMap::new();
    register_vault(&mut components);
    match components.remove("vault") {
        Some(vault) => vault,
        None => panic!("register_vault did not register the vault"),
    }
}

#[test]
fn every_vault_config_raises_the_max_lease_ttl_to_the_token_period() {
    let vault = vault();
    let windows = vault.pre_install_cmds_windows.join("\n");
    let unix = vault.pre_install_cmds_linux.join("\n");
    let [default_line, max_line] = lease_ttl_config_lines();
    assert_eq!(max_line, format!("max_lease_ttl = \"{SIDECAR_TOKEN_PERIOD}\""));
    assert_eq!(default_line, "default_lease_ttl = \"768h\"");
    for line in [&default_line, &max_line] {
        assert!(unix.contains(line.as_str()), "linux config lacks {line}");
        let echoed = format!("echo {line} >> {{{{CONF_PATH}}}}\\vault\\config.hcl");
        assert!(windows.contains(&echoed), "windows config lacks {echoed}");
    }
}

#[test]
fn the_lease_lines_come_after_the_config_is_started() {
    let vault = vault();
    let commands = &vault.pre_install_cmds_windows;
    let first = commands.iter().position(|c| c.starts_with("echo storage \"raft\" { >"));
    let lease = commands.iter().position(|c| c.contains("max_lease_ttl"));
    assert!(matches!((first, lease), (Some(f), Some(l)) if l > f), "{first:?} {lease:?}");
}

/// #3110 — the meet (LiveKit) listener needs a certificate pair, created next to
/// the other services and never replacing a working one.
#[test]
fn the_internal_ca_issues_the_meet_certificate() {
    let vault = vault();
    let unix = vault.post_install_cmds_linux.join("\n");
    for step in [
        "mkdir -p {{CONF_PATH}}/system/certificates/meet",
        "openssl genrsa -out {{CONF_PATH}}/system/certificates/meet/server.key",
        "openssl x509 -req",
        "-out {{CONF_PATH}}/system/certificates/meet/server.crt",
    ] {
        assert!(unix.contains(step), "the meet certificate step is missing: {step}");
    }
    assert!(
        unix.contains("DNS:meet.{{PLATFORM_DOMAIN}}"),
        "the meet host must be part of the certificate SAN"
    );
    assert!(
        unix.contains("DNS:localhost"),
        "the certificate must also be valid for localhost"
    );
    for command in vault.post_install_cmds_linux.iter() {
        if command.contains("certificates/meet") {
            assert!(
                command.contains("test -s") || command.starts_with("mkdir"),
                "every meet certificate step must be idempotent: {command}"
            );
        }
    }
}
