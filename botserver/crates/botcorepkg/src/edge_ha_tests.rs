//! Tests for the HA renderers (#3164).
//!
//! They are property tests rather than golden bytes, so a future renderer change
//! that keeps the policy still passes: every rendered file must satisfy its own
//! guard, list every replica, and keep `/login` exclusive to the login host.

use std::path::PathBuf;

use super::caddy::{common_snippet, site_blocks};
use super::{
    probe_url, render_caddyfile_ha, render_chat_vhost, render_meet_config_ha, render_zone_replicas,
    serial_now, validate_caddyfile_ha, validate_meet_ha, validate_zone, CaddyHa, MeetHa,
    ReplicaSet, MEET_READY_PATH, MEET_READY_STATUS,
};
use crate::dns_config::render_zone;
use crate::infra_defaults::{InfraDefaults, ServiceRole};
use crate::meet_config::{render_meet_config, MeetConfigInputs, MeetKeys, HTTP_PORT};
use crate::proxy_config::{render_caddyfile, MailAdminExposure, ProxyUpstreams};

pub(crate) fn defaults() -> InfraDefaults {
    let mut defaults = InfraDefaults::for_single_host("example.org", "192.0.2.20");
    defaults.acme_email = "ops@example.org".to_string();
    defaults
        .with_service_address(ServiceRole::Ns, "192.0.2.10")
        .with_service_address(ServiceRole::Login, "192.0.2.30")
        .with_service_address(ServiceRole::Alm, "192.0.2.40")
}

pub(crate) fn two_way() -> ReplicaSet {
    let defaults = defaults();
    let mut replicas = ReplicaSet::from_defaults(&defaults);
    replicas.push(ServiceRole::System, "192.0.2.21");
    replicas.push(ServiceRole::Chat, "192.0.2.21");
    replicas
}

pub(crate) fn caddyfile(replicas: &ReplicaSet) -> String {
    render_caddyfile_ha(
        &defaults(),
        ProxyUpstreams::default(),
        MailAdminExposure::Private,
        replicas,
        &CaddyHa::default(),
    )
}

#[test]
fn single_replica_zone_matches_the_shipped_renderer() {
    let defaults = defaults();
    let replicas = ReplicaSet::from_defaults(&defaults);
    assert_eq!(
        render_zone_replicas(&defaults, 42, &replicas, None),
        render_zone(&defaults, 42)
    );
}

#[test]
fn every_replica_becomes_an_a_record() {
    let zone = render_zone_replicas(&defaults(), 42, &two_way(), None);
    assert!(zone.contains("system\tIN\tA\t192.0.2.20\n"));
    assert!(zone.contains("system\tIN\tA\t192.0.2.21\n"));
    assert!(zone.contains("HA (#3164)"));
    assert_eq!(validate_zone(&zone), Ok(()));
}

#[test]
fn zone_guard_rejects_a_bad_address_and_a_duplicate() {
    let zone = render_zone_replicas(&defaults(), 42, &two_way(), None);
    let bad = zone.replace("system\tIN\tA\t192.0.2.21", "system\tIN\tA\tnot-an-address");
    assert!(
        validate_zone(&bad).is_err(),
        "an invalid A record must fail"
    );

    let repeated = zone.replace(
        "system\tIN\tA\t192.0.2.21\n",
        "system\tIN\tA\t192.0.2.21\nsystem\tIN\tA\t192.0.2.21\n",
    );
    assert!(validate_zone(&repeated).is_err(), "a duplicate must fail");
}

#[test]
fn the_serial_is_a_clock_value() {
    assert!(serial_now() > 1_600_000_000);
}

#[test]
fn caddyfile_lists_every_replica_in_failover_order() {
    let text = caddyfile(&two_way());
    assert!(text.contains("reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {"));
    assert!(text.contains("reverse_proxy 192.0.2.20:3000 192.0.2.21:3000 {"));
    assert_eq!(validate_caddyfile_ha(&text), Ok(()));
}

#[test]
fn a_single_replica_caddyfile_is_still_valid() {
    let defaults = defaults();
    let text = caddyfile(&ReplicaSet::from_defaults(&defaults));
    assert_eq!(validate_caddyfile_ha(&text), Ok(()));
}

#[test]
fn edge_inventory_rejects_zero_caddy_policy_values() {
    let defaults = defaults();
    for field in [
        "max_body_mb",
        "try_duration_secs",
        "try_interval_ms",
        "health_interval_secs",
        "health_timeout_secs",
        "fail_duration_secs",
        "max_fails",
        "dial_timeout_secs",
        "response_header_timeout_secs",
        "keepalive_secs",
        "grace_period_secs",
    ] {
        let text = format!(r#"{{"caddy":{{"{field}":0}}}}"#);
        let error = super::EdgeInventory::from_json(&text, &defaults, "test-inventory")
            .expect_err("zero edge policy values must fail closed");
        assert!(
            error.to_string().contains(&format!("caddy.{field}")),
            "unexpected error for {field}: {error}"
        );
    }
}

#[test]
fn each_site_probes_the_path_its_service_publishes() {
    let text = caddyfile(&two_way());
    assert!(text.contains("health_uri /health"));
    assert!(text.contains("health_uri /api/healthz"));
    assert!(text.contains("unhealthy_status 500 502 503 504"));
    assert!(text.contains("lb_try_duration 5s"));
    assert!(text.contains("flush_interval -1"));
    assert!(text.contains("max_size 25MB"));
}

#[test]
fn login_is_the_only_site_that_serves_signup() {
    let text = caddyfile(&two_way());
    for site in ["system.example.org", "chat.example.org", "alm.example.org"] {
        let block = site_block(&text, site);
        assert!(!block.is_empty(), "{site} is missing");
        assert!(
            block.contains("redir @edge_ha_auth_paths https://login.example.org{uri} 308"),
            "{site} must redirect /login to the login host"
        );
    }
    let login = site_block(&text, "login.example.org");
    assert!(!login.is_empty(), "the login site is missing");
    assert!(
        !login.contains("redir @edge_ha_auth_paths"),
        "the login host must serve /login itself"
    );
    assert_eq!(validate_caddyfile_ha(&text), Ok(()));
}

/// One site block of a rendered file: the host header up to its closing brace.
pub(crate) fn site_block(text: &str, host: &str) -> String {
    let header = format!("{host} {{");
    let start = match text.find(&header) {
        Some(at) => at,
        None => return String::new(),
    };
    match text[start..].find("\n}\n") {
        Some(end) => text[start..start + end + 3].to_string(),
        None => text[start..].to_string(),
    }
}

#[test]
fn the_guard_rejects_a_site_that_stops_redirecting() {
    let text = caddyfile(&two_way());
    let broken = text.replacen(
        "\tredir @edge_ha_auth_paths https://login.example.org{uri} 308\n",
        "",
        1,
    );
    assert!(
        validate_caddyfile_ha(&broken).is_err(),
        "a non-login site without the redirect must fail"
    );
}

#[test]
fn the_guard_rejects_a_multi_replica_site_without_retry() {
    let text = caddyfile(&two_way());
    let broken = text.replace("\t\tlb_try_duration 5s\n", "");
    assert!(
        validate_caddyfile_ha(&broken).is_err(),
        "a multi-replica site without retry must fail"
    );
}

#[test]
fn a_shared_certificate_store_is_a_rendered_decision() {
    let policy = CaddyHa {
        shared_storage_root: Some("/shared/caddy".to_string()),
        ..CaddyHa::default()
    };
    let text = render_caddyfile_ha(
        &defaults(),
        ProxyUpstreams::default(),
        MailAdminExposure::Private,
        &two_way(),
        &policy,
    );
    assert!(text.contains("\tstorage file {\n\t\troot /shared/caddy\n\t}\n"));
    assert_eq!(text.matches("\tstorage file {").count(), 1);
    assert_eq!(validate_caddyfile_ha(&text), Ok(()));
}

#[test]
fn common_snippet_matches_the_shipped_renderer() {
    let shipped = render_caddyfile(
        &defaults(),
        ProxyUpstreams::default(),
        MailAdminExposure::Private,
    );
    let ha = caddyfile(&two_way());
    assert_eq!(
        extract_common(&shipped),
        extract_common(&ha),
        "the shared header block must stay identical"
    );
    assert_eq!(extract_common(&ha), common_snippet());
}

/// The `(common) { … }` snippet of a rendered file.
fn extract_common(text: &str) -> String {
    let start = match text.find("(common) {") {
        Some(at) => at,
        None => return String::new(),
    };
    match text[start..].find("\n}\n") {
        Some(end) => text[start..start + end + 3].to_string(),
        None => text[start..].to_string(),
    }
}

fn meet_inputs() -> MeetConfigInputs {
    MeetConfigInputs {
        stack_path: PathBuf::from("/opt/gbo"),
        platform_domain: "example.org".to_string(),
        bind_address: "0.0.0.0".to_string(),
        log_level: "info".to_string(),
        keys: MeetKeys {
            app_id: "devkey".to_string(),
            app_secret: "devsecret".to_string(),
        },
        turn: None,
    }
}

#[test]
fn a_single_node_config_is_untouched() {
    let inputs = meet_inputs();
    assert_eq!(
        render_meet_config_ha(&inputs, &MeetHa::default()),
        render_meet_config(&inputs)
    );
    assert_eq!(validate_meet_ha(&render_meet_config(&inputs)), Ok(()));
}

#[test]
fn a_cluster_config_declares_redis_before_logging() {
    let text = render_meet_config_ha(&meet_inputs(), &MeetHa::coordinated("cache:6379"));
    assert_eq!(validate_meet_ha(&text), Ok(()));
    let redis = match text.find("redis:\n") {
        Some(at) => at,
        None => 0,
    };
    let logging = match text.find("logging:\n") {
        Some(at) => at,
        None => 0,
    };
    assert!(redis < logging, "redis must precede logging");
    assert!(text.contains("  address: \"cache:6379\"\n"));
    assert!(text.contains("  db: 0\n"));
}

#[test]
fn the_meet_guard_rejects_a_cluster_without_an_address() {
    let text = render_meet_config_ha(&meet_inputs(), &MeetHa::coordinated("cache:6379"));
    let broken = text.replace("  address: \"cache:6379\"\n", "");
    assert!(validate_meet_ha(&broken).is_err());
}

#[test]
fn readiness_is_the_path_the_component_already_probes() {
    assert_eq!(MEET_READY_PATH, "/");
    assert_eq!(MEET_READY_STATUS, 200);
    assert_eq!(
        probe_url("meet.example.org", 7880, true),
        "https://meet.example.org:7880/"
    );
    assert_eq!(probe_url("fd00::5", 7880, false), "http://[fd00::5]:7880/");
}

/// The fixtures `scripts/check_edge_configs.py` validates are the ones these
/// tests read, so a hand-edited fixture cannot pass the Python gate while the
/// Rust guard disagrees.
const FIXTURE_CADDYFILE: &str = include_str!("../testdata/edge/Caddyfile.ha");
/// The chat vhost template: one host, botserver and the suite UI, with the two
/// probe paths on the botserver side (#3162). `check_edge_configs.py` gates the
/// same bytes, so a dropped `/ready` fails both sides at once.
pub(crate) const FIXTURE_CHAT_VHOST: &str = include_str!("../testdata/edge/chat-vhost.caddy");
const FIXTURE_ZONE: &str = include_str!("../testdata/edge/example.org.zone");
const FIXTURE_MEET: &str = include_str!("../testdata/edge/meet-config.yaml");

#[test]
fn the_committed_fixtures_pass_the_guards() {
    assert_eq!(validate_caddyfile_ha(FIXTURE_CADDYFILE), Ok(()));
    assert_eq!(validate_zone(FIXTURE_ZONE), Ok(()));
    assert_eq!(validate_meet_ha(FIXTURE_MEET), Ok(()));
}

#[test]
fn a_second_write_of_identical_bytes_is_a_no_op() {
    let directory = std::env::temp_dir().join(format!("edge-ha-write-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&directory);
    let path = directory.join("Caddyfile.ha");

    let first = super::write::write_generated(&path, "first\n");
    assert!(
        matches!(&first, Ok(super::GeneratedWrite::Written { backup: None })),
        "a new file must be created without a backup: {first:?}"
    );
    let second = super::write::write_generated(&path, "first\n");
    let unchanged = matches!(&second, Ok(super::GeneratedWrite::Unchanged));
    assert!(
        unchanged,
        "identical bytes must not be rewritten: {second:?}"
    );
    let third = super::write::write_generated(&path, "second\n");
    assert!(
        matches!(
            &third,
            Ok(super::GeneratedWrite::Written { backup: Some(_) })
        ),
        "a differing file must be backed up: {third:?}"
    );
    let content = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => format!("unreadable: {error}"),
    };
    assert_eq!(content, "second\n");
    let _ = std::fs::remove_dir_all(&directory);
}

/// The fixtures are the rendered bytes for the documented tenant, so a hand
/// edit and a renderer change are both visible in the review diff.
#[test]
fn the_fixtures_are_the_rendered_bytes() {
    assert_eq!(caddyfile(&two_way()), FIXTURE_CADDYFILE);
    assert_eq!(
        render_zone_replicas(&defaults(), 1_767_225_600, &two_way(), None),
        FIXTURE_ZONE
    );
    assert_eq!(
        render_meet_config_ha(&meet_inputs(), &MeetHa::coordinated("cache:6379")),
        FIXTURE_MEET
    );
    assert_eq!(
        render_chat_vhost(
            &defaults(),
            ProxyUpstreams::default(),
            &two_way(),
            &CaddyHa::default(),
        )
        .as_deref(),
        Some(FIXTURE_CHAT_VHOST)
    );
}

#[test]
fn each_fixture_listens_to_the_rendered_shape() {
    // The Caddyfile fixture is the two-replica render: every site it publishes
    // must appear in the renderer's own site list.
    let rendered = caddyfile(&two_way());
    for site in site_blocks(FIXTURE_CADDYFILE) {
        assert!(
            rendered.contains(&format!("{} {{", site.0)),
            "{} is not a site the renderer publishes",
            site.0
        );
    }
    // The zone fixture carries both addresses of the fixture replica set.
    for address in ["192.0.2.20", "192.0.2.21", "192.0.2.30", "192.0.2.40"] {
        assert!(
            FIXTURE_ZONE.contains(address),
            "the zone fixture lost {address}"
        );
    }
    // The LiveKit fixture is a coordinated node.
    assert!(FIXTURE_MEET.contains("redis:"));
    assert!(FIXTURE_MEET.contains(&format!("port: {HTTP_PORT}")));
}
