//! Tests for the generated LiveKit configuration (#3110).

use super::secrets::{read_secrets_file, write_secrets_file};
use super::*;
use crate::infra_defaults::InfraDefaults;

fn inputs(keys: MeetKeys, turn: Option<MeetTurn>) -> MeetConfigInputs {
    let defaults = InfraDefaults::for_single_host("example.org", "192.0.2.10");
    MeetConfigInputs::from_defaults(&defaults, keys, turn)
}

fn sample_keys() -> MeetKeys {
    MeetKeys {
        app_id: "test-api-key".to_string(),
        app_secret: "test-api-secret".to_string(),
    }
}

#[test]
fn keys_block_carries_the_resolved_pair() {
    let rendered = render_meet_config(&inputs(sample_keys(), None));
    assert!(rendered.contains("keys:\n  \"test-api-key\": \"test-api-secret\"\n"));
    assert!(validate_rendered(&rendered).is_ok());
}

#[test]
fn absent_turn_keys_produce_a_valid_file_without_the_stanza() {
    let rendered = render_meet_config(&inputs(sample_keys(), None));
    assert!(!rendered.contains("turn:"));
    assert_eq!(validate_rendered(&rendered), Ok(()));
}

#[test]
fn turn_stanza_is_rendered_when_configured() {
    let turn = MeetTurn {
        domain: "turn.example.org".to_string(),
        udp_port: 3478,
        tls_port: 5349,
        external_tls: true,
    };
    let rendered = render_meet_config(&inputs(sample_keys(), Some(turn)));
    assert!(rendered.contains("turn:\n  enabled: true\n"));
    assert!(rendered.contains("  domain: turn.example.org\n"));
    assert!(rendered.contains("  udp_port: 3478\n"));
    assert!(rendered.contains("  tls_port: 5349\n"));
    assert!(rendered.contains("  external_tls: true\n"));
    // The shared secret never reaches the file.
    assert!(!rendered.contains("secret:"));
}

#[test]
fn every_declared_port_appears_in_the_file() {
    let rendered = render_meet_config(&inputs(sample_keys(), None));
    for port in MEET_PORTS {
        assert!(
            rendered.contains(&format!("{port}\n")),
            "declared port {port} is missing from the generated config"
        );
    }
    assert!(rendered.contains(&format!("port: {HTTP_PORT}\n")));
    assert!(rendered.contains(&format!("  tcp_port: {RTC_TCP_PORT}\n")));
    assert!(rendered.contains(&format!("  udp_port: {RTC_UDP_PORT}\n")));
}

#[test]
fn identical_inputs_produce_identical_bytes() {
    let first = render_meet_config(&inputs(sample_keys(), None));
    let second = render_meet_config(&inputs(sample_keys(), None));
    assert_eq!(first, second);
    assert_eq!(render_meet_config(&inputs(sample_keys(), None)), first);
}

#[test]
fn validator_rejects_a_broken_document() {
    let rendered = render_meet_config(&inputs(sample_keys(), None));

    let wrong_port = rendered.replace("port: 7880\n", "port: 7999\n");
    assert!(validate_rendered(&wrong_port).is_err());

    let no_keys = rendered.replace(
        "keys:\n  \"test-api-key\": \"test-api-secret\"\n",
        "keys:\n",
    );
    assert!(validate_rendered(&no_keys).is_err());

    let range_and_single_port = rendered.replace(
        "  udp_port: 7882\n",
        "  udp_port: 7882\n  port_range_start: 50000\n",
    );
    assert!(validate_rendered(&range_and_single_port).is_err());

    let two_keys = rendered.replace(
        "  \"test-api-key\": \"test-api-secret\"\n",
        "  \"a\": \"b\"\n  \"c\": \"d\"\n",
    );
    assert!(validate_rendered(&two_keys).is_err());

    assert!(validate_rendered("port: 7880\n").is_err());
}

#[test]
fn write_is_idempotent_and_backs_up_a_changed_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("meet/config.yaml");
    let rendered = render_meet_config(&inputs(sample_keys(), None));

    assert!(matches!(
        write_meet_config(&path, &rendered),
        Ok(MeetConfigOutcome::Written)
    ));
    assert!(matches!(
        write_meet_config(&path, &rendered),
        Ok(MeetConfigOutcome::Unchanged)
    ));

    let changed = rendered.replace("  level: info\n", "  level: debug\n");
    match write_meet_config(&path, &changed) {
        Ok(MeetConfigOutcome::WrittenWithBackup(backup)) => {
            assert!(backup.exists(), "the previous file is kept");
            assert_eq!(
                std::fs::read_to_string(&backup).ok().as_deref(),
                Some(rendered.as_str())
            );
        }
        other => panic!("expected a backup, got {other:?}"),
    }

    // A document that fails validation is refused before the file is touched.
    assert!(write_meet_config(&path, "port: 1\n").is_err());
    assert_eq!(
        std::fs::read_to_string(&path).ok().as_deref(),
        Some(changed.as_str())
    );
}

#[test]
fn secrets_file_round_trips_and_is_private() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("meet/secrets.env");
    let keys = sample_keys();
    write_secrets_file(&path, &keys).expect("write the key pair");
    assert_eq!(read_secrets_file(&path), Some(keys));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the key pair must stay private");
    }
}

#[test]
fn certificate_pair_is_generated_once_and_reused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let certificate_dir = dir.path().join("certificates/meet");

    assert!(matches!(
        ensure_certificate_pair(&certificate_dir, "meet.example.org"),
        Ok(CertificateOutcome::Generated)
    ));
    let crt = std::fs::read_to_string(certificate_dir.join("server.crt")).expect("cert");
    let key = std::fs::read_to_string(certificate_dir.join("server.key")).expect("key");
    assert!(crt.starts_with("-----BEGIN CERTIFICATE-----"));
    assert!(key.contains("PRIVATE KEY-----"));

    assert!(matches!(
        ensure_certificate_pair(&certificate_dir, "meet.example.org"),
        Ok(CertificateOutcome::Reused)
    ));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(certificate_dir.join("server.key"))
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the private key must stay private");
    }
}

#[test]
fn turn_domain_accepts_the_common_forms() {
    assert_eq!(
        turn_domain("turn:turn.example.org:3478"),
        Some("turn.example.org".to_string())
    );
    assert_eq!(
        turn_domain("turns://turn.example.org/path"),
        Some("turn.example.org".to_string())
    );
    assert_eq!(
        turn_domain("turn.example.org"),
        Some("turn.example.org".to_string())
    );
    assert_eq!(turn_domain("turn:"), None);
    assert_eq!(turn_domain(""), None);
}
