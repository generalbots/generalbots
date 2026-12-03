//! The container contract of one component (#3112).
//!
//! [`ContainerSettings`] is the single declaration of how a component is
//! isolated (privileged or not), how much CPU, memory and disk it may consume,
//! which network and resolvers it uses, and which ports leave the container.
//! The container creation path (`install_container`, `setup_port_forwarding`)
//! and the host NAT path (`configure_iptables_nat`) consume exactly these
//! values; no installer module improvises a limit, a `security.*` flag, a bind
//! address or a published port of its own.
//!
//! Every default reproduces the pre-#3112 install byte for byte: a privileged
//! container with no resource ceiling, the profile's network, the fallback
//! resolvers and every declared port published on `0.0.0.0` and forwarded to
//! `127.0.0.1`. A component that needs something else declares it instead of
//! relying on the default.

use std::net::IpAddr;

/// Service user every container runs as unless it declares another.
pub const DEFAULT_CONTAINER_USER: &str = "gbuser";
/// Stack root inside the container.
pub const DEFAULT_CONTAINER_ROOT: &str = "/opt/gbo";
/// Fallback resolvers written to `/etc/resolv.conf` when a component declares
/// none. This is the pre-#3112 behaviour; the tenant DNS work (#3109) supplies
/// the tenant resolver through an explicit declaration.
pub const FALLBACK_NAMESERVERS: [&str; 2] = ["8.8.8.8", "8.8.4.4"];
/// Host interface a published port listens on unless declared otherwise.
pub const DEFAULT_PUBLISHED_BIND: &str = "0.0.0.0";
/// Address a published port is forwarded to unless declared otherwise.
pub const DEFAULT_PUBLISH_TARGET: &str = "127.0.0.1";

/// One port mapping applied on the host side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NatRule {
    pub port: u16,
    pub protocol: String,
}

impl NatRule {
    pub fn new(port: u16, protocol: &str) -> Self {
        Self {
            port,
            protocol: protocol.to_string(),
        }
    }

    /// A TCP mapping, the only protocol the platform publishes today.
    pub fn tcp(port: u16) -> Self {
        Self::new(port, "tcp")
    }
}

/// CPU, memory and root-disk ceiling of a container.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContainerResources {
    /// `limits.cpu`, e.g. `"2"`. `None` keeps the host default (no ceiling).
    pub cpu: Option<String>,
    /// `limits.memory`, e.g. `"4GiB"`. `None` keeps the host default.
    pub memory: Option<String>,
    /// Root disk quota, e.g. `"20GiB"`. `None` keeps the pool default; the
    /// quota is a device property, so it is applied after the container exists.
    pub root_disk: Option<String>,
}

impl ContainerResources {
    /// True when the component declares no ceiling at all (the default).
    pub fn is_unlimited(&self) -> bool {
        self.cpu.is_none() && self.memory.is_none() && self.root_disk.is_none()
    }

    /// `key=value` pairs for `incus launch -c`. The root disk is a device
    /// property and is deliberately absent; use [`Self::root_disk`].
    pub fn incus_config(&self) -> Vec<String> {
        let mut config = Vec::new();
        if let Some(cpu) = &self.cpu {
            config.push(format!("limits.cpu={cpu}"));
        }
        if let Some(memory) = &self.memory {
            config.push(format!("limits.memory={memory}"));
        }
        config
    }
}

/// How a container is isolated from the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolationProfile {
    /// `security.privileged` — the platform stack runs privileged (the default,
    /// matching the pre-#3112 install).
    pub privileged: bool,
    /// `security.nesting` — allow systemd and nested containers.
    pub nesting: bool,
}

impl Default for IsolationProfile {
    fn default() -> Self {
        Self {
            privileged: true,
            nesting: false,
        }
    }
}

impl IsolationProfile {
    /// A component that must not run privileged declares this profile.
    pub fn unprivileged() -> Self {
        Self {
            privileged: false,
            nesting: false,
        }
    }

    /// `key=value` pairs for `incus launch -c`.
    pub fn incus_config(&self) -> Vec<String> {
        let mut config = vec![format!("security.privileged={}", self.privileged)];
        if self.nesting {
            config.push("security.nesting=true".to_string());
        }
        config
    }
}

/// Network contract of a container: the bridge and the resolvers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerNetwork {
    /// Incus network the `eth0` nic joins. `None` keeps the profile's default
    /// network, which is what a fresh install uses today.
    pub bridge: Option<String>,
    /// Nameservers written to the container's `/etc/resolv.conf`. Defaults to
    /// [`FALLBACK_NAMESERVERS`]; a tenant DNS component overrides it with
    /// [`Self::with_nameservers`].
    pub nameservers: Vec<String>,
}

impl Default for ContainerNetwork {
    fn default() -> Self {
        Self {
            bridge: None,
            nameservers: FALLBACK_NAMESERVERS
                .iter()
                .map(|server| server.to_string())
                .collect(),
        }
    }
}

impl ContainerNetwork {
    pub fn with_bridge(mut self, bridge: &str) -> Self {
        self.bridge = Some(bridge.to_string());
        self
    }

    pub fn with_nameservers(mut self, servers: Vec<String>) -> Self {
        self.nameservers = servers;
        self
    }

    /// The `/etc/resolv.conf` body: one `nameserver <address>` line per valid
    /// address, in declaration order. Entries that are not IP addresses are
    /// dropped, so the value can be written through a shell safely. An empty
    /// result means "leave the image's resolver untouched".
    pub fn resolv_conf(&self) -> String {
        let mut body = String::new();
        for server in &self.nameservers {
            if server.parse::<IpAddr>().is_ok() {
                body.push_str("nameserver ");
                body.push_str(server);
                body.push('\n');
            }
        }
        body
    }
}

/// The complete run contract of one component container.
#[derive(Debug, Clone)]
pub struct ContainerSettings {
    pub container_name: String,
    pub ip: String,
    pub user: String,
    pub group: Option<String>,
    pub working_dir: Option<String>,
    pub service_template: String,
    pub nat_rules: Vec<NatRule>,
    pub binary_path: String,
    pub config_path: String,
    pub data_path: Option<String>,
    pub exec_cmd_args: Vec<String>,
    /// Ports the service listens on inside the container. Reachable from the
    /// host/Incus network, never published on their own.
    pub internal_ports: Vec<u16>,
    /// Ports published on the host. A port is published only when listed here.
    pub published_ports: Vec<u16>,
    /// Host interface a published port listens on.
    pub published_bind: String,
    /// Address a published port is forwarded to.
    pub publish_target: String,
    pub external_port: Option<u16>,
    pub cert_name: String,
    pub mtls_port: Option<u16>,
    pub resources: ContainerResources,
    pub isolation: IsolationProfile,
    pub network: ContainerNetwork,
}

impl ContainerSettings {
    pub fn new(
        container_name: &str,
        ip: &str,
        user: &str,
        binary_path: &str,
        config_path: &str,
    ) -> Self {
        Self {
            container_name: container_name.to_string(),
            ip: ip.to_string(),
            user: user.to_string(),
            group: None,
            working_dir: None,
            service_template: String::new(),
            nat_rules: Vec::new(),
            binary_path: binary_path.to_string(),
            config_path: config_path.to_string(),
            data_path: None,
            exec_cmd_args: Vec::new(),
            internal_ports: Vec::new(),
            published_ports: Vec::new(),
            published_bind: DEFAULT_PUBLISHED_BIND.to_string(),
            publish_target: DEFAULT_PUBLISH_TARGET.to_string(),
            external_port: None,
            cert_name: container_name.to_string(),
            mtls_port: None,
            resources: ContainerResources::default(),
            isolation: IsolationProfile::default(),
            network: ContainerNetwork::default(),
        }
    }

    /// `key=value` pairs for `incus launch -c`: the isolation profile first
    /// (today's `security.privileged=true`), then the resource ceilings.
    pub fn incus_launch_config(&self) -> Vec<String> {
        let mut config = self.isolation.incus_config();
        config.extend(self.resources.incus_config());
        config
    }

    /// NAT rules implied by [`Self::published_ports`], one TCP rule per port in
    /// declaration order. Duplicates are collapsed.
    pub fn derived_nat_rules(&self) -> Vec<NatRule> {
        let mut rules: Vec<NatRule> = Vec::with_capacity(self.published_ports.len());
        for port in &self.published_ports {
            if !rules.iter().any(|rule| rule.port == *port) {
                rules.push(NatRule::tcp(*port));
            }
        }
        rules
    }

    /// Rules the iptables path applies: an explicit `nat_rules` declaration
    /// wins, otherwise they follow the published ports.
    pub fn effective_nat_rules(&self) -> Vec<NatRule> {
        if self.nat_rules.is_empty() {
            self.derived_nat_rules()
        } else {
            self.nat_rules.clone()
        }
    }

    pub fn with_cert_name(mut self, name: &str) -> Self {
        self.cert_name = name.to_string();
        self
    }

    pub fn with_mtls_port(mut self, port: u16) -> Self {
        self.mtls_port = Some(port);
        self
    }

    pub fn with_group(mut self, group: &str) -> Self {
        self.group = Some(group.to_string());
        self
    }

    pub fn with_working_dir(mut self, dir: &str) -> Self {
        self.working_dir = Some(dir.to_string());
        self
    }

    pub fn with_service_template(mut self, template: &str) -> Self {
        self.service_template = template.to_string();
        self
    }

    pub fn with_nat_rules(mut self, rules: Vec<NatRule>) -> Self {
        self.nat_rules = rules;
        self
    }

    pub fn with_data_path(mut self, path: &str) -> Self {
        self.data_path = Some(path.to_string());
        self
    }

    pub fn with_exec_args(mut self, args: Vec<String>) -> Self {
        self.exec_cmd_args = args;
        self
    }

    pub fn with_internal_ports(mut self, ports: Vec<u16>) -> Self {
        self.internal_ports = ports;
        self
    }

    /// Declare the ports published on the host. A component that splits its
    /// listeners declares both this and [`Self::with_internal_ports`].
    pub fn with_published_ports(mut self, ports: Vec<u16>) -> Self {
        self.published_ports = ports;
        self
    }

    pub fn with_published_bind(mut self, bind: &str) -> Self {
        self.published_bind = bind.to_string();
        self
    }

    pub fn with_publish_target(mut self, target: &str) -> Self {
        self.publish_target = target.to_string();
        self
    }

    pub fn with_resources(mut self, resources: ContainerResources) -> Self {
        self.resources = resources;
        self
    }

    pub fn with_isolation(mut self, isolation: IsolationProfile) -> Self {
        self.isolation = isolation;
        self
    }

    pub fn with_network(mut self, network: ContainerNetwork) -> Self {
        self.network = network;
        self
    }

    pub fn with_external_port(mut self, port: u16) -> Self {
        self.external_port = Some(port);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> ContainerSettings {
        ContainerSettings::new("acme-cache", "", DEFAULT_CONTAINER_USER, "/opt/gbo/bin/valkey-server", "/opt/gbo/conf/cache")
    }

    #[test]
    fn defaults_reproduce_the_privileged_unlimited_install() {
        let settings = declared();
        assert_eq!(settings.incus_launch_config(), vec!["security.privileged=true"]);
        assert!(settings.resources.is_unlimited());
        assert_eq!(settings.published_bind, DEFAULT_PUBLISHED_BIND);
        assert_eq!(settings.publish_target, DEFAULT_PUBLISH_TARGET);
        assert!(settings.published_ports.is_empty());
        assert!(settings.effective_nat_rules().is_empty());
    }

    #[test]
    fn resources_become_launch_config_but_disk_does_not() {
        let settings = declared().with_resources(ContainerResources {
            cpu: Some("2".to_string()),
            memory: Some("4GiB".to_string()),
            root_disk: Some("20GiB".to_string()),
        });
        assert_eq!(
            settings.incus_launch_config(),
            vec![
                "security.privileged=true",
                "limits.cpu=2",
                "limits.memory=4GiB",
            ]
        );
        assert_eq!(settings.resources.root_disk.as_deref(), Some("20GiB"));
    }

    #[test]
    fn published_ports_map_one_to_one_into_nat_rules() {
        let settings = declared()
            .with_internal_ports(vec![443, 993])
            .with_published_ports(vec![443, 993, 443]);
        let rules = settings.effective_nat_rules();
        assert_eq!(
            rules,
            vec![NatRule::tcp(443), NatRule::tcp(993)],
            "one rule per published port, in order, duplicates collapsed"
        );
        assert_eq!(
            settings.internal_ports,
            vec![443, 993],
            "internal listeners stay declared and are not the NAT set"
        );
    }

    #[test]
    fn an_explicit_nat_declaration_wins_over_the_published_ports() {
        let settings = declared()
            .with_published_ports(vec![443])
            .with_nat_rules(vec![NatRule::new(8443, "tcp")]);
        assert_eq!(settings.effective_nat_rules(), vec![NatRule::new(8443, "tcp")]);
    }

    #[test]
    fn resolv_conf_lists_only_real_addresses() {
        let network = ContainerNetwork::default();
        assert_eq!(network.resolv_conf(), "nameserver 8.8.8.8\nnameserver 8.8.4.4\n");
        let network = network.with_nameservers(vec![
            "10.1.2.3".to_string(),
            "not-an-address".to_string(),
        ]);
        assert_eq!(network.resolv_conf(), "nameserver 10.1.2.3\n");
        assert_eq!(
            network.with_nameservers(Vec::new()).resolv_conf(),
            "",
            "an empty list leaves the image resolver untouched"
        );
    }

    #[test]
    fn unprivileged_profile_drops_the_privileged_flag() {
        let settings = declared().with_isolation(IsolationProfile::unprivileged());
        assert_eq!(settings.incus_launch_config(), vec!["security.privileged=false"]);
    }
}
