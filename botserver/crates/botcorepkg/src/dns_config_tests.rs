use super::*;

use crate::infra_defaults::{InfraDefaults, ServiceRole};
use std::path::Path;

fn defaults_in(dir: &Path) -> InfraDefaults {
    let mut defaults = InfraDefaults::for_single_host("tenant.example", "192.0.2.10");
    defaults.stack_path = dir.to_path_buf();
    defaults.dns_bind = "127.0.0.1".to_string();
    defaults.dns_port = 5353;
    defaults.private_subnet = "192.0.2.0/24".to_string();
    defaults.forwarders = vec!["192.0.2.53".to_string()];
    defaults.cache_ttl_seconds = 45;
    defaults.log_queries = true;
    defaults
}

#[test]
fn corefile_binds_the_tenant_port_zone_and_acl() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());
    let corefile = render_corefile(&defaults);

    assert!(corefile.contains(".:5353 {"), "server block: {corefile}");
    assert!(corefile.contains("\tbind 127.0.0.1\n"), "bind: {corefile}");
    assert!(corefile.contains("\terrors\n"), "errors plugin: {corefile}");
    assert!(
        corefile.contains("\tacl {\n\t\tallow net 192.0.2.0/24\n\t\tblock\n\t}\n"),
        "acl must allow only the private subnet and refuse the rest: {corefile}"
    );
    assert!(
        corefile.contains("file ") && corefile.contains("tenant.example.zone") && corefile.contains(" tenant.example\n"),
        "file plugin must point at the generated zone for the tenant domain: {corefile}"
    );
    assert!(corefile.contains("\tforward . 192.0.2.53\n"), "forward: {corefile}");
    assert!(corefile.contains("\tcache 45\n"), "cache: {corefile}");
    assert!(corefile.trim_end().ends_with("\tlog\n}"), "log plugin: {corefile}");
}

#[test]
fn corefile_omits_forward_and_log_when_not_configured() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut defaults = defaults_in(dir.path());
    defaults.forwarders.clear();
    defaults.log_queries = false;
    let corefile = render_corefile(&defaults);

    assert!(!corefile.contains("forward"), "no resolver configured: {corefile}");
    assert!(!corefile.contains("\tlog\n"), "log is opt-out: {corefile}");
    assert!(corefile.contains("\tcache 45\n"), "cache needs no external service: {corefile}");
}

#[test]
fn renderer_never_embeds_a_public_address_or_foreign_subnet() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());
    let rendered = format!(
        "{}{}",
        render_corefile(&defaults),
        render_zone(&defaults, 1)
    );

    for literal in ["8.8.8.8", "1.1.1.1", "10.0.0.0/8", "generalbots.org"] {
        assert!(
            !rendered.contains(literal),
            "renderer invented {literal}:\n{rendered}"
        );
    }
    assert!(rendered.contains("192.0.2.10"));
    assert!(rendered.contains("192.0.2.53"));
}

#[test]
fn zone_has_soa_ns_and_one_a_record_per_service() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());
    let zone = render_zone(&defaults, 42);

    assert!(zone.contains("$ORIGIN tenant.example.\n"), "origin: {zone}");
    assert!(zone.contains("$TTL 300\n"), "ttl: {zone}");
    assert!(
        zone.contains("@\tIN\tSOA\tns.tenant.example. hostmaster.tenant.example. ("),
        "soa: {zone}"
    );
    assert!(zone.contains("\t42\t; serial\n"), "serial: {zone}");
    assert!(zone.contains("@\tIN\tNS\tns.tenant.example.\n"), "ns: {zone}");

    for host in &defaults.hosts {
        let record = format!("{}\tIN\tA\t{}\n", host.label, host.address);
        assert_eq!(
            zone.matches(&record).count(),
            1,
            "expected exactly one {record} in:\n{zone}"
        );
    }
    // The proxy routes the suite, API, login, chat and cloud hosts, plus ALM and
    // the mail admin UI; every one of them must resolve.
    for label in ["system", "api", "suite", "chat", "cloud", "login", "alm", "mail-admin"] {
        assert!(
            zone.contains(&format!("{label}\tIN\tA\t")),
            "missing {label} A record:\n{zone}"
        );
    }
    assert!(defaults.host(ServiceRole::Chat).is_some());
}

#[test]
fn rewriting_unchanged_inputs_keeps_the_bytes_and_the_serial() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());

    let first = write_defaults(&defaults).expect("first write");
    assert_eq!(first.corefile, WriteOutcome::Written);
    assert_eq!(first.zone, WriteOutcome::Written);
    let corefile_bytes = std::fs::read(defaults.corefile_path()).expect("read corefile");
    let zone_bytes = std::fs::read(defaults.zone_path()).expect("read zone");

    let second = write_defaults(&defaults).expect("second write");
    assert_eq!(second.corefile, WriteOutcome::Unchanged);
    assert_eq!(second.zone, WriteOutcome::Unchanged);
    assert_eq!(second.serial, first.serial);
    assert_eq!(std::fs::read(defaults.corefile_path()).expect("read corefile"), corefile_bytes);
    assert_eq!(std::fs::read(defaults.zone_path()).expect("read zone"), zone_bytes);

    // No backups were created by the no-op rewrite.
    let backups = std::fs::read_dir(defaults.dns_dir())
        .expect("list dns dir")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains(".prev-"))
        .count();
    assert_eq!(backups, 0, "idempotent rewrite must not create backups");
}

#[test]
fn a_changed_address_bumps_the_serial_exactly_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());

    let first = write_defaults(&defaults).expect("first write");
    let changed = defaults
        .clone()
        .with_service_address(ServiceRole::Chat, "192.0.2.99");
    let second = write_defaults(&changed).expect("changed write");

    assert_eq!(second.zone, WriteOutcome::Written);
    assert_eq!(second.serial, first.serial + 1, "one change, one bump");
    let zone = std::fs::read_to_string(defaults.zone_path()).expect("read zone");
    assert!(zone.contains("chat\tIN\tA\t192.0.2.99\n"), "new address: {zone}");
    assert!(zone.contains(&format!("\t{}\t; serial\n", second.serial)));

    let third = write_defaults(&changed).expect("same changed write");
    assert_eq!(third.zone, WriteOutcome::Unchanged);
    assert_eq!(third.serial, second.serial);
}

#[test]
fn editing_a_generated_file_is_backed_up_before_it_is_replaced() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());
    let corefile_path = defaults.corefile_path();

    std::fs::create_dir_all(defaults.dns_dir()).expect("create dns dir");
    std::fs::write(&corefile_path, "# hand-edited Corefile\n").expect("seed edit");

    let outcome = write_corefile(&defaults).expect("write");
    assert_eq!(outcome, WriteOutcome::Written);

    let mut backups = Vec::new();
    for entry in std::fs::read_dir(defaults.dns_dir()).expect("list dns dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("Corefile.prev-") {
            backups.push(entry.path());
        }
    }
    assert_eq!(backups.len(), 1, "one backup per overwrite");
    let backup = std::fs::read_to_string(&backups[0]).expect("read backup");
    assert_eq!(backup, "# hand-edited Corefile\n", "backup keeps the edited bytes");
    let written = std::fs::read_to_string(&corefile_path).expect("read corefile");
    assert!(written.contains("Generated by General Bots"), "file was regenerated");
}

#[test]
fn a_hand_edited_zone_is_backed_up_and_the_serial_continues() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());
    let zone_path = defaults.zone_path();

    std::fs::create_dir_all(defaults.dns_dir()).expect("create dns dir");
    let edited = render_zone(&defaults, 7_000_000_000).replace("192.0.2.10", "192.0.2.77");
    std::fs::write(&zone_path, &edited).expect("seed edit");

    let outcome = write_defaults(&defaults).expect("write");
    assert_eq!(outcome.zone, WriteOutcome::Written);
    assert_eq!(outcome.serial, 7_000_000_001, "serial continues, never resets");
}

#[test]
fn serial_helpers_round_trip_and_never_regress() {
    let dir = tempfile::tempdir().expect("temp dir");
    let defaults = defaults_in(dir.path());
    let zone = render_zone(&defaults, 12345);
    assert_eq!(extract_serial(&zone), Some(12345));
    assert_eq!(normalise_zone(&zone), zone_template(&defaults));

    assert_eq!(next_serial(Some(9_999_999_999_999)), 10_000_000_000_000);
    assert!(next_serial(None) > 0);
}

#[test]
fn a_failed_write_reports_the_path_instead_of_panicking() {
    let mut defaults = defaults_in(Path::new("/proc/generalbots-no-such-tree"));
    defaults.stack_path = "/proc/generalbots-no-such-tree".into();
    let error = write_defaults(&defaults).expect_err("writing under /proc must fail");
    let message = error.to_string();
    assert!(
        message.contains("/proc/generalbots-no-such-tree"),
        "error names the path: {message}"
    );
}
