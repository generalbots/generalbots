//! Tests for the production entry point of the HA edge configuration (#3164).
//!
//! Two things must be true before this path may claim criterion 2 ("a bad
//! config is rejected and the old one keeps serving"):
//!
//! 1. a render the structural parser refuses leaves the live file
//!    **byte-identical** and creates no backup, and
//! 2. a good render replaces the file exactly once (the second apply of the same
//!    bytes is a no-op, and the zone keeps its serial).
//!
//! Both are asserted on a temporary stack, never on a live one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::apply::{
    apply_edge_configs, inventory_path, write_validated, EdgeApplied, EdgeApplyError, EdgeInventory,
    EdgeSurface,
};
use super::{
    render_meet_config_ha, validate_caddyfile_ha, validate_meet_ha, validate_zone, GeneratedWrite,
    MeetHa,
};
use crate::infra_defaults::{InfraDefaults, ServiceRole};
use crate::meet_config::{MeetConfigInputs, MeetKeys};
use crate::stack_topology::StackTopology;

const FIXTURE_CADDYFILE: &str = include_str!("../testdata/edge/Caddyfile.ha");
const FIXTURE_ZONE: &str = include_str!("../testdata/edge/example.org.zone");
const FIXTURE_MEET: &str = include_str!("../testdata/edge/meet-config.yaml");

fn defaults() -> InfraDefaults {
    let mut defaults = InfraDefaults::for_single_host("example.org", "192.0.2.20");
    defaults.acme_email = "ops@example.org".to_string();
    defaults
        .with_service_address(ServiceRole::Ns, "192.0.2.10")
        .with_service_address(ServiceRole::Login, "192.0.2.30")
        .with_service_address(ServiceRole::Alm, "192.0.2.40")
}

/// A throwaway stack with `conf/` and the generated topology, so the generators
/// read the test tenant instead of the process environment.
fn temp_stack(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("edge-ha-apply-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("conf")).expect("create the temporary stack");
    let topology = StackTopology::from_defaults(&defaults(), &HashMap::new());
    topology.write(&dir).expect("write the temporary topology");
    dir
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read a generated file")
}

/// Backups `write_generated` left in the config directory.
fn backups(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).expect("list the config directory");
    let mut found: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".prev-"))
        .collect();
    found.sort();
    found
}

fn rejected(error: EdgeApplyError) -> super::EdgeRejected {
    match error {
        EdgeApplyError::Rejected(rejected) => rejected,
        other => panic!("expected a refusal, got {other}"),
    }
}

#[test]
fn a_refused_caddyfile_leaves_the_live_file_byte_identical() {
    let stack = temp_stack("refused-caddyfile");
    let conf = stack.join("conf");
    let path = conf.join("Caddyfile");
    std::fs::write(&path, FIXTURE_CADDYFILE).expect("seed the live Caddyfile");
    // One site loses its retry policy: the exact mutation the guard rejects.
    let broken = FIXTURE_CADDYFILE.replace("\t\tlb_try_duration 5s\n", "");

    let refused = rejected(
        write_validated(&path, &broken, EdgeSurface::Caddyfile)
            .expect_err("a multi-replica site without retry must be refused"),
    );

    assert_eq!(refused.surface, EdgeSurface::Caddyfile);
    assert_eq!(refused.path, path);
    assert!(
        refused.subjects.iter().any(|site| site == "system.example.org"),
        "the refusal must name the offending site: {:?}",
        refused.subjects
    );
    assert_eq!(
        read(&path),
        FIXTURE_CADDYFILE,
        "the live file must keep exactly the bytes it had"
    );
    assert!(
        backups(&conf).is_empty(),
        "a refused render must not leave a backup: {:?}",
        backups(&conf)
    );
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn a_refused_zone_names_the_record_and_keeps_the_live_file() {
    let stack = temp_stack("refused-zone");
    let conf = stack.join("conf");
    let path = conf.join("example.org.zone");
    std::fs::write(&path, FIXTURE_ZONE).expect("seed the live zone");
    let broken = FIXTURE_ZONE.replace(
        "system\tIN\tA\t192.0.2.20\n",
        "system\tIN\tA\tnot-an-address\n",
    );

    let refused = rejected(
        write_validated(&path, &broken, EdgeSurface::Zone)
            .expect_err("an A record that is not an address must be refused"),
    );

    assert_eq!(refused.surface, EdgeSurface::Zone);
    assert!(
        refused.subjects.iter().any(|owner| owner == "system"),
        "the refusal must name the record owner: {:?}",
        refused.subjects
    );
    assert_eq!(read(&path), FIXTURE_ZONE, "the live zone must be untouched");
    assert!(backups(&conf).is_empty(), "no backup for a refusal");
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn a_refused_meet_config_is_rejected_before_the_write() {
    let stack = temp_stack("refused-meet");
    let conf = stack.join("conf");
    let path = conf.join("config.yaml");
    std::fs::write(&path, FIXTURE_MEET).expect("seed the live LiveKit config");
    let broken = FIXTURE_MEET.replace("  address: \"cache:6379\"\n", "");

    let refused = rejected(
        write_validated(&path, &broken, EdgeSurface::Meet)
            .expect_err("a redis stanza without an address must be refused"),
    );

    assert_eq!(refused.surface, EdgeSurface::Meet);
    assert!(
        refused.subjects.iter().any(|stanza| stanza == "redis"),
        "the refusal must name the stanza: {:?}",
        refused.subjects
    );
    assert_eq!(read(&path), FIXTURE_MEET, "the live config must be untouched");
    assert!(backups(&conf).is_empty(), "no backup for a refusal");
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn a_good_render_replaces_the_live_file_exactly_once() {
    let stack = temp_stack("replace-once");
    let conf = stack.join("conf");
    let path = conf.join("Caddyfile");
    std::fs::write(&path, "a previous render\n").expect("seed a stale Caddyfile");

    let first = write_validated(&path, FIXTURE_CADDYFILE, EdgeSurface::Caddyfile)
        .expect("a valid render must be written");
    assert!(
        matches!(&first, GeneratedWrite::Written { backup: Some(_) }),
        "the first render must replace and back up: {first:?}"
    );
    assert_eq!(read(&path), FIXTURE_CADDYFILE);
    assert_eq!(backups(&conf).len(), 1);

    let second = write_validated(&path, FIXTURE_CADDYFILE, EdgeSurface::Caddyfile)
        .expect("identical bytes must not fail");
    assert_eq!(
        second,
        GeneratedWrite::Unchanged,
        "identical bytes must not be rewritten"
    );
    assert_eq!(backups(&conf).len(), 1, "and must not add a second backup");
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn a_declared_inventory_renders_ha_and_keeps_its_serial() {
    let stack = temp_stack("declared-inventory");
    std::fs::write(
        inventory_path(&stack),
        "{\"roles\": {\"system\": [\"192.0.2.20\", \"192.0.2.21\"]}}\n",
    )
    .expect("declare a two-replica system role");

    let report = apply_edge_configs(&stack)
        .expect("a declared inventory must apply")
        .expect("a declared inventory must produce a report");

    let caddyfile = read(&report.caddyfile.path);
    assert!(
        caddyfile.contains("reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {"),
        "every declared replica must be listed:\n{caddyfile}"
    );
    assert_eq!(validate_caddyfile_ha(&caddyfile), Ok(()));
    let zone = read(&report.zone.path);
    assert!(
        zone.contains("system\tIN\tA\t192.0.2.21\n"),
        "every declared replica must become an A record:\n{zone}"
    );
    assert_eq!(validate_zone(&zone), Ok(()));
    assert!(report.meet.is_none(), "no media cluster was declared");

    // A second apply of the same inventory: identical bytes, serial kept.
    let serial = zone
        .lines()
        .find(|line| line.trim_end().ends_with("; serial"))
        .expect("the zone carries a serial")
        .to_string();
    let again = apply_edge_configs(&stack)
        .expect("the second apply must succeed")
        .expect("the second apply must produce a report");
    assert_eq!(
        again.caddyfile,
        EdgeApplied {
            path: report.caddyfile.path.clone(),
            write: GeneratedWrite::Unchanged,
        },
        "an unchanged inventory must not rewrite the Caddyfile"
    );
    assert_eq!(
        again.zone,
        EdgeApplied {
            path: report.zone.path.clone(),
            write: GeneratedWrite::Unchanged,
        },
        "an unchanged inventory must not rewrite the zone (and must not bump its serial)"
    );
    assert_eq!(
        read(&report.zone.path)
            .lines()
            .find(|line| line.trim_end().ends_with("; serial")),
        Some(serial.as_str()),
        "the serial must survive an unchanged apply"
    );
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn a_changed_record_bumps_the_zone_serial() {
    let stack = temp_stack("serial-bump");
    std::fs::write(inventory_path(&stack), "{\"roles\": {\"system\": [\"192.0.2.20\", \"192.0.2.21\"]}}\n")
        .expect("declare the inventory");
    let first = apply_edge_configs(&stack)
        .expect("first apply")
        .expect("first report");
    let before = read(&first.zone.path);

    std::fs::write(
        inventory_path(&stack),
        "{\"roles\": {\"system\": [\"192.0.2.20\", \"192.0.2.21\", \"192.0.2.22\"]}}\n",
    )
    .expect("add a replica");
    let second = apply_edge_configs(&stack)
        .expect("second apply")
        .expect("second report");
    let after = read(&second.zone.path);

    assert!(after.contains("192.0.2.22"), "the new replica is published");
    assert_ne!(before, after, "a changed record must rewrite the zone");
    assert!(
        matches!(second.zone.write, GeneratedWrite::Written { backup: Some(_) }),
        "the previous zone must be backed up: {:?}",
        second.zone.write
    );
    assert_eq!(validate_zone(&after), Ok(()));
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn an_unknown_role_is_refused_before_anything_is_written() {
    let stack = temp_stack("unknown-role");
    let path = stack.join("conf").join("Caddyfile");
    std::fs::write(&path, FIXTURE_CADDYFILE).expect("seed the live Caddyfile");
    std::fs::write(inventory_path(&stack), "{\"roles\": {\"edge\": [\"192.0.2.21\"]}}\n")
        .expect("declare an unknown role");

    let error = apply_edge_configs(&stack).expect_err("an unknown role must not be guessed");

    let message = format!("{error}");
    assert!(message.contains("'edge'"), "the error must name the role: {message}");
    assert_eq!(
        read(&path),
        FIXTURE_CADDYFILE,
        "an invalid inventory must not replace the live file"
    );
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn an_undeclared_stack_applies_nothing() {
    let stack = temp_stack("no-inventory");

    let report = apply_edge_configs(&stack).expect("no inventory is not an error");

    assert!(
        report.is_none(),
        "without an inventory the single-replica writers keep the files"
    );
    assert!(
        !stack.join("conf").join("Caddyfile").exists(),
        "nothing may be rendered without an inventory"
    );
    let _ = std::fs::remove_dir_all(&stack);
}

#[test]
fn the_inventory_maps_roles_and_the_media_cluster() {
    let defaults = defaults();
    let inventory = EdgeInventory::from_json(
        "{\"roles\": {\"chat\": [\"192.0.2.21\", \"192.0.2.22\"]}, \
          \"caddy\": {\"max_body_mb\": 50}, \
          \"meet\": {\"redis_address\": \"cache:6379\"}}",
        &defaults,
        "test inventory",
    )
    .expect("a well-formed inventory must parse");

    assert_eq!(inventory.replicas().replica_count(ServiceRole::Chat), 2);
    assert_eq!(
        inventory
            .replicas()
            .addresses(ServiceRole::Chat)
            .first()
            .map(String::as_str),
        Some("192.0.2.21")
    );
    assert_eq!(inventory.replicas().addresses(ServiceRole::System).len(), 1);
    assert_eq!(inventory.caddy().max_body_mb, 50);
    assert_eq!(inventory.caddy().try_duration_secs, 5, "shipped defaults stay");
    assert_eq!(inventory.meet().redis_address.as_deref(), Some("cache:6379"));
}

#[test]
fn a_declared_media_cluster_renders_and_validates_the_config() {
    // The renderer/guard pair the apply path uses, without a Vault lookup: the
    // end-to-end write is exercised by the Caddyfile and zone tests above.
    let inputs = MeetConfigInputs::from_defaults(
        &defaults(),
        MeetKeys {
            app_id: "devkey".to_string(),
            app_secret: "devsecret".to_string(),
        },
        None,
    );
    let declared = EdgeInventory::from_json(
        "{\"meet\": {\"redis_address\": \"cache:6379\"}}",
        &defaults(),
        "test inventory",
    )
    .expect("a media-only inventory must parse");
    assert_eq!(declared.meet(), &MeetHa::coordinated("cache:6379"));

    let text = render_meet_config_ha(&inputs, declared.meet());
    assert!(text.contains("redis:\n"));
    assert_eq!(validate_meet_ha(&text), Ok(()));
}
