//! Tests for the generated service topology (#3245).
//!
//! The contract the issue asks for: the document is produced from the installer
//! manifest, it is deterministic, a service reads it instead of the environment,
//! and it carries no credential.

use std::collections::HashMap;

use super::*;
use crate::infra_defaults::InfraDefaults;
use crate::installer::PackageManager;

fn manifest() -> HashMap<String, ComponentConfig> {
    PackageManager::all_components()
}

fn defaults() -> InfraDefaults {
    InfraDefaults::for_single_host("example.test", "127.0.0.1")
}

/// Every component the installer can install must appear with the ports and
/// dependencies its registration declares — the topology is the manifest, not a
/// second list that can drift from it.
#[test]
fn topology_matches_the_component_manifest() {
    let components = manifest();
    let topology = StackTopology::from_defaults(&defaults(), &components);

    assert_eq!(topology.version, TOPOLOGY_VERSION);
    for (name, component) in &components {
        let service = topology
            .service(name)
            .unwrap_or_else(|| panic!("topology is missing component {name}"));
        assert_eq!(
            service.ports, component.ports,
            "ports of {name} do not come from the manifest"
        );
        assert_eq!(
            service.depends_on, component.dependencies,
            "dependencies of {name} do not come from the manifest"
        );
    }
    assert_eq!(
        topology.services.len(),
        components.len() + PLATFORM_LISTENERS.len(),
        "only the manifest and the declared platform listeners are modelled"
    );

    // Spot-check the values the proxy and the diagnostics read.
    assert_eq!(topology.port("tables"), Some(5432));
    assert_eq!(topology.port("api"), Some(8080));
    assert_eq!(
        topology.url("api").as_deref(),
        Some("http://127.0.0.1:8080")
    );
    assert_eq!(
        topology.url("tables").as_deref(),
        Some("postgres://127.0.0.1:5432")
    );
}

/// The document is sorted, so a host whose manifest did not change regenerates
/// the same bytes.
#[test]
fn services_are_sorted_by_name() {
    let topology = StackTopology::from_defaults(&defaults(), &manifest());
    let names: Vec<&str> = topology.services.iter().map(|s| s.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
}

/// Dependencies resolve transitively and dependencies come first: the installer
/// starts `dns` before `proxy`, and `tables` before everything that needs it.
#[test]
fn startup_order_puts_dependencies_first() {
    let topology = StackTopology::from_defaults(&defaults(), &manifest());
    let order = topology.startup_order("proxy");
    let dns = order.iter().position(|name| name == "dns");
    let proxy = order.iter().position(|name| name == "proxy");
    assert!(dns.is_some() && proxy.is_some());
    assert!(dns < proxy, "dns must start before the proxy: {order:?}");

    let directory = topology.startup_order("directory");
    let tables = directory.iter().position(|name| name == "tables");
    assert!(
        tables.is_some(),
        "directory needs the database: {directory:?}"
    );
}

/// Round-trip: what was written is what is read back, and the defaults rebuilt
/// from the file describe the same tenant.
#[test]
fn write_and_load_round_trip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stack = dir.path();
    let topology = StackTopology::from_defaults(&defaults(), &manifest()).with_tenant("acme");

    let (path, written) = topology.write(stack).expect("write topology");
    assert!(written);
    assert_eq!(path, StackTopology::path(stack));

    let loaded = StackTopology::load(stack).expect("load topology");
    assert_eq!(loaded, topology);

    let restored = loaded.to_defaults(stack);
    assert_eq!(restored.platform_domain, "example.test");
    assert_eq!(restored.dns_bind, "127.0.0.1");
    assert_eq!(restored.hosts.len(), ServiceRole::ALL.len());

    // A second write of an unchanged document is a no-op, not a rewrite.
    let (_, rewritten) = loaded.write(stack).expect("rewrite topology");
    assert!(!rewritten, "an unchanged topology must not be rewritten");
}

/// `ensure` generates the document when the stack has none, then reads it back.
#[test]
fn ensure_generates_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stack = dir.path();
    let components = manifest();

    let (generated, written) = StackTopology::ensure(stack, "acme", &components).expect("ensure");
    assert!(written, "a stack without a topology must generate one");
    assert!(!generated.services.is_empty());
    assert!(StackTopology::path(stack).is_file());

    let (loaded, written_again) =
        StackTopology::ensure(stack, "acme", &components).expect("ensure twice");
    assert!(!written_again, "an existing topology must be reused");
    assert_eq!(loaded, generated);
}

/// The document holds endpoints, ports and paths only: no credential, no token
/// and no key may be rendered into a file that is world-readable.
#[test]
fn document_carries_no_credential() {
    let topology = StackTopology::from_defaults(&defaults(), &manifest());
    let rendered = serde_json::to_string(&topology).expect("serialise topology");
    let lowered = rendered.to_ascii_lowercase();
    for forbidden in ["password", "secret", "api_key", "token", "accesskey"] {
        assert!(
            !lowered.contains(forbidden),
            "the generated topology must not carry a credential field ({forbidden})"
        );
    }
}

/// The generator must not read the environment: the manifest is the only input.
/// A source scan keeps a future edit from reintroducing a `GB_*_PORT` read.
#[test]
fn generator_never_reads_the_environment() {
    for module in ["stack_topology.rs", "stack_topology_manifest.rs"] {
        let source = std::fs::read_to_string(format!(
            "{}/src/{module}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap_or_else(|_| panic!("read the topology generator source {module}"));
        for needle in ["env::var", "std::env", "env!("] {
            assert!(
                !source.contains(needle),
                "{module} must not touch the environment (found {needle})"
            );
        }
    }
}

/// The tenant naming and the mail policy are the two operator-facing facts the
/// install command passes in; both survive the round-trip.
#[test]
fn tenant_and_mail_policy_survive_the_document() {
    let topology = StackTopology::from_defaults(&defaults(), &manifest())
        .with_tenant("acme")
        .with_mail_admin_public(true);
    assert_eq!(topology.container("proxy"), "acme-proxy");
    assert!(topology.mail.admin_public);
    assert_eq!(topology.mail.hostname, "mail.example.test");
    assert_eq!(topology.mail.bind, "0.0.0.0");
}

/// The generators must read the document, not the environment: a host that sets
/// nothing still gets the ports and policy the installer wrote.
#[test]
fn generators_read_the_document_instead_of_the_environment() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stack = dir.path();
    let mut topology = StackTopology::from_defaults(&defaults(), &manifest())
        .with_tenant("acme")
        .with_mail_admin_public(true);
    let api = topology
        .services
        .iter_mut()
        .find(|service| service.name == "api")
        .expect("the api listener is part of the document");
    api.ports = vec![18080];
    topology.write(stack).expect("write topology");

    let upstreams = crate::proxy_config::ProxyUpstreams::from_stack(stack);
    assert_eq!(
        upstreams.botserver, 18080,
        "the proxy upstream is the port the document declares"
    );
    assert_eq!(
        upstreams.mail_admin,
        crate::proxy_config::DEFAULT_MAIL_ADMIN_PORT,
        "the mail admin listener is the component's HTTP port, not its SMTP port"
    );
    assert_eq!(
        crate::proxy_config::MailAdminExposure::from_stack(stack),
        crate::proxy_config::MailAdminExposure::Public
    );

    let restored = crate::infra_defaults::InfraDefaults::from_stack(stack);
    assert_eq!(restored.platform_domain, "example.test");
    assert_eq!(restored.dns_bind, "127.0.0.1");

    let target = crate::proxy_config::ProxyTarget::from_stack(stack);
    assert_eq!(target.container, "acme-proxy");
    assert!(target.config_path.ends_with("/conf/Caddyfile"));
}
