//! Registration tests for the generated LiveKit configuration (#3110).

use super::*;
use crate::meet_config::{HTTP_PORT, MEET_PORTS, RTC_TCP_PORT, RTC_UDP_PORT};

fn meet() -> ComponentConfig {
    let mut components = HashMap::new();
    register_meeting(&mut components);
    match components.remove("meet") {
        Some(meet) => meet,
        None => panic!("register_meeting did not register the component"),
    }
}

#[test]
fn declared_ports_are_the_generated_config_ports() {
    let meet = meet();
    assert_eq!(meet.ports, MEET_PORTS.to_vec());
    assert_eq!(meet.ports, vec![HTTP_PORT, RTC_TCP_PORT, RTC_UDP_PORT]);
}

#[test]
fn the_start_command_reads_the_files_meet_config_writes() {
    let meet = meet();
    assert!(meet.exec_cmd.contains("{{CONF_PATH}}/meet/config.yaml"));
    assert!(meet
        .exec_cmd
        .contains("--key-file {{CONF_PATH}}/system/certificates/meet/server.key"));
    assert!(meet
        .exec_cmd
        .contains("--cert-file {{CONF_PATH}}/system/certificates/meet/server.crt"));

    let windows = meet.exec_cmd_windows.as_deref().unwrap_or_default();
    assert!(windows.contains("meet\\config.yaml"));
    assert!(windows.contains("certificates\\meet\\server.key"));
}

#[test]
fn the_generated_directories_exist_before_the_config_is_written() {
    let meet = meet();
    for commands in [&meet.pre_install_cmds_linux, &meet.pre_install_cmds_macos] {
        assert!(
            commands
                .iter()
                .any(|cmd| cmd.contains("mkdir -p {{CONF_PATH}}/meet")),
            "conf/meet must exist before the generated config is written"
        );
        assert!(
            commands
                .iter()
                .any(|cmd| cmd.contains("mkdir -p {{CONF_PATH}}/system/certificates/meet")),
            "the certificate directory must exist before the pair is generated"
        );
    }
    assert!(meet
        .pre_install_cmds_windows
        .iter()
        .any(|cmd| cmd.contains("{{CONF_PATH}}\\meet mkdir")));
}

#[test]
fn the_health_probe_matches_the_tls_listener_on_the_generated_port() {
    let meet = meet();
    assert!(
        meet.check_cmd
            .contains(&format!("https://localhost:{HTTP_PORT}")),
        "the probe must use the TLS listener the start command enables: {}",
        meet.check_cmd
    );
    assert!(meet
        .check_cmd_windows
        .as_deref()
        .is_some_and(|cmd| cmd.contains(&format!("https://localhost:{HTTP_PORT}"))));
}
