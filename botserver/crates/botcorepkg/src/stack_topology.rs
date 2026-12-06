//! `stack_topology` — the service topology the installer generates (#3245).
//!
//! Every service the stack runs used to be described twice: once by the
//! component manifest the installer installs from, and again by ~109
//! environment variables (`GB_*_PORT`, `*_URL`, `*_PATH`, `GB_PLATFORM_DOMAIN`,
//! …) that the config generators read at runtime. The installer already knows
//! every service and port it installs, so it renders the topology **once**
//! into `<stack>/conf/topology.json` and the generators read that file.
//!
//! Two sources feed the document:
//!
//! * the component manifest (`ComponentConfig`: name, ports, dependencies,
//!   container), which decides what is installed; and
//! * `PLATFORM_LISTENERS`, the listeners the platform's own binaries open
//!   (API, suite, cloud, login). They are not installable components, so they
//!   are declared instead of being re-guessed from environment variables.
//!
//! Only endpoints, ports and paths live in the file. Credentials stay in
//! Vault; this module never writes a secret and never reads one.
//!
//! The order is deterministic (components sorted by name), so re-generating
//! the document on a host whose manifest did not change produces identical
//! bytes and the existing file is left untouched.
//!
//! The document itself, its serialisation and its accessors live here; the
//! listeners, transports and per-section shapes live in
//! [`manifest`](self::manifest).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::component::ComponentConfig;
use crate::infra_defaults::{InfraDefaults, ServiceHost, ServiceRole, TlsMode};

#[path = "stack_topology_manifest.rs"]
mod manifest;
pub use manifest::*;

pub const TOPOLOGY_FILE_NAME: &str = "topology.json";
/// Schema version of [`StackTopology`]. Bumped when a field changes meaning.
pub const TOPOLOGY_VERSION: u32 = 1;


/// One service of the stack: where it listens and what it needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceEndpoint {
    /// Component name (`tables`, `cache`, …) or platform listener name.
    pub name: String,
    /// Transport (`http`, `https`, `tcp`, `ws`, `postgres`, `redis`, `smtp`, …).
    pub scheme: String,
    /// Address the service is reached at from the stack host.
    pub host: String,
    /// Every port the service binds; the first one is the primary.
    pub ports: Vec<u16>,
    /// Path prefix of an HTTP service (empty for non-HTTP services).
    #[serde(default)]
    pub path: String,
    /// Services this one needs before it can serve.
    #[serde(default)]
    pub depends_on: Vec<String>,
}

impl ServiceEndpoint {
    /// Primary port, when the service declares one.
    #[must_use]
    pub fn port(&self) -> Option<u16> {
        self.ports.first().copied()
    }

    /// URL of the primary port, when the service declares one.
    #[must_use]
    pub fn url(&self) -> Option<String> {
        let port = self.port()?;
        let path = self.path.trim_end_matches('/');
        Some(format!("{}://{}:{port}{path}", self.scheme, self.host))
    }
}

/// Resolver settings of the generated Corefile, carried so the file can be

/// The generated document: `<stack>/conf/topology.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackTopology {
    /// Schema version, [`TOPOLOGY_VERSION`] for a document this code wrote.
    pub version: u32,
    /// Tenant the component containers are named after.
    pub tenant: String,
    /// Domain every generated host name is built from.
    pub platform_domain: String,
    /// `acme` or `internal`.
    pub tls_mode: String,
    #[serde(default)]
    pub acme_email: String,
    /// Root of the component tree inside a container.
    pub container_root: String,
    pub dns: DnsTopology,
    pub mail: MailTopology,
    #[serde(default)]
    pub hosts: Vec<TopologyHost>,
    /// Every service, sorted by name.
    pub services: Vec<ServiceEndpoint>,
}

impl StackTopology {
    /// `<stack>/conf/topology.json`.
    #[must_use]
    pub fn path(stack: &Path) -> PathBuf {
        stack.join("conf").join(TOPOLOGY_FILE_NAME)
    }

    /// Read the generated document. A missing file is `None`; a file this
    /// build cannot read is logged and also `None`, so the caller falls back
    /// instead of aborting a start on a stale document from an older install.
    #[must_use]
    pub fn load(stack: &Path) -> Option<Self> {
        let path = Self::path(stack);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                log::warn!("topology: cannot read {}: {error}", path.display());
                return None;
            }
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(topology) => Some(topology),
            Err(error) => {
                log::warn!(
                    "topology: {} is not a topology document ({error}); regenerating from the manifest",
                    path.display()
                );
                None
            }
        }
    }

    /// Write the document when its bytes differ, returning the path and
    /// whether anything was written.
    ///
    /// Deterministic serialisation means a host whose manifest did not change
    /// keeps the file it already has (no rewrite, no mtime churn).
    pub fn write(&self, stack: &Path) -> Result<(PathBuf, bool)> {
        let path = Self::path(stack);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let mut rendered =
            serde_json::to_string_pretty(self).context("serialise the stack topology")?;
        rendered.push('\n');
        match std::fs::read_to_string(&path) {
            Ok(existing) if existing == rendered => return Ok((path, false)),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(anyhow::anyhow!("cannot read {}: {error}", path.display()));
            }
        }
        std::fs::write(&path, rendered)
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok((path, true))
    }

    /// Load the document, generating it from the component manifest when the
    /// stack has none yet (a fresh install, or a host upgraded from the
    /// environment-driven layout).
    pub fn ensure(
        stack: &Path,
        tenant: &str,
        components: &HashMap<String, ComponentConfig>,
    ) -> Result<(Self, bool)> {
        if let Some(existing) = Self::load(stack) {
            return Ok((existing, false));
        }
        let defaults = InfraDefaults::from_stack(stack);
        let topology = Self::from_defaults(&defaults, components).with_tenant(tenant);
        topology.write(stack)?;
        log::info!(
            "topology: generated {} services for {} into conf/{TOPOLOGY_FILE_NAME}",
            topology.services.len(),
            topology.platform_domain
        );
        Ok((topology, true))
    }

    /// Build the document from the installer's component manifest and the
    /// tenant defaults. Pure: no filesystem, no environment.
    #[must_use]
    pub fn from_defaults(
        defaults: &InfraDefaults,
        components: &HashMap<String, ComponentConfig>,
    ) -> Self {
        let address = host_address(defaults);
        let mut services: Vec<ServiceEndpoint> = PLATFORM_LISTENERS
            .iter()
            .map(|listener| ServiceEndpoint {
                name: listener.name.to_string(),
                scheme: listener.scheme.to_string(),
                host: address.clone(),
                ports: listener.ports.to_vec(),
                path: listener.path.to_string(),
                depends_on: Vec::new(),
            })
            .collect();

        let mut names: Vec<&String> = components.keys().collect();
        names.sort();
        for name in names {
            let component = match components.get(name) {
                Some(component) => component,
                None => continue,
            };
            services.push(ServiceEndpoint {
                name: component.name.clone(),
                scheme: scheme_for(&component.name).to_string(),
                host: address.clone(),
                ports: component.ports.clone(),
                path: path_for(&component.name).to_string(),
                depends_on: component.dependencies.clone(),
            });
        }
        // Platform listeners and components share one namespace, so the whole
        // document is ordered — that is what makes a re-generation byte-stable.
        services.sort_by(|left, right| left.name.cmp(&right.name));

        Self {
            version: TOPOLOGY_VERSION,
            tenant: String::new(),
            platform_domain: defaults.platform_domain.clone(),
            tls_mode: tls_name(defaults.tls_mode).to_string(),
            acme_email: defaults.acme_email.clone(),
            container_root: crate::proxy_config::DEFAULT_CONTAINER_ROOT.to_string(),
            dns: DnsTopology {
                bind: defaults.dns_bind.clone(),
                port: defaults.dns_port,
                private_subnet: defaults.private_subnet.clone(),
                cache_ttl_seconds: defaults.cache_ttl_seconds,
                log_queries: defaults.log_queries,
                forwarders: defaults.forwarders.clone(),
            },
            mail: MailTopology::from_defaults(defaults),
            hosts: defaults
                .hosts
                .iter()
                .map(TopologyHost::from_service_host)
                .collect(),
            services,
        }
    }

    /// Name the containers are built with (`{tenant}-{component}`).
    #[must_use]
    pub fn with_tenant(mut self, tenant: &str) -> Self {
        self.tenant = tenant.to_string();
        self
    }

    /// Apply the operator opt-ins the installer knows (mail admin exposure).
    #[must_use]
    pub fn with_mail_admin_public(mut self, public: bool) -> Self {
        self.mail.admin_public = public;
        self
    }

    /// The service entry for a name, if the document carries it.
    #[must_use]
    pub fn service(&self, name: &str) -> Option<&ServiceEndpoint> {
        self.services.iter().find(|service| service.name == name)
    }

    /// Primary port of a service.
    #[must_use]
    pub fn port(&self, name: &str) -> Option<u16> {
        self.service(name).and_then(ServiceEndpoint::port)
    }

    /// A specific port of a service: `preferred` when the service declares it,
    /// otherwise the primary one. Lets the proxy reach the mail admin listener
    /// (`8025`) of a component whose primary port is SMTP.
    #[must_use]
    pub fn port_of(&self, name: &str, preferred: u16) -> Option<u16> {
        let service = self.service(name)?;
        if service.ports.contains(&preferred) {
            Some(preferred)
        } else {
            service.port()
        }
    }

    /// Primary URL of a service.
    #[must_use]
    pub fn url(&self, name: &str) -> Option<String> {
        self.service(name).and_then(ServiceEndpoint::url)
    }

    /// Container a component runs in, from the topology's tenant.
    #[must_use]
    pub fn container(&self, component: &str) -> String {
        format!("{}-{}", self.tenant, component)
    }

    /// Dependency names of a service, transitively, dependencies first.
    #[must_use]
    pub fn startup_order(&self, name: &str) -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        self.visit(name, &mut order);
        order
    }

    fn visit(&self, name: &str, order: &mut Vec<String>) {
        if order.iter().any(|seen| seen == name) {
            return;
        }
        if let Some(service) = self.service(name) {
            for dependency in &service.depends_on {
                self.visit(dependency, order);
            }
        }
        order.push(name.to_string());
    }

    /// Rebuild the tenant defaults from the document, so a generator can render
    /// the zone and the proxy without reading the environment.
    #[must_use]
    pub fn to_defaults(&self, stack: &Path) -> InfraDefaults {
        let hosts = if self.hosts.is_empty() {
            ServiceRole::ALL
                .iter()
                .map(|role| ServiceHost {
                    role: *role,
                    label: role.label().to_string(),
                    address: self.dns.bind.clone(),
                })
                .collect()
        } else {
            self.hosts
                .iter()
                .map(TopologyHost::to_service_host)
                .collect()
        };
        let base = InfraDefaults::for_single_host(&self.platform_domain, &self.dns.bind);
        InfraDefaults {
            stack_path: stack.to_path_buf(),
            platform_domain: self.platform_domain.clone(),
            tls_mode: match self.tls_mode.as_str() {
                "internal" => TlsMode::Internal,
                _ => TlsMode::Acme,
            },
            acme_email: self.acme_email.clone(),
            dns_bind: self.dns.bind.clone(),
            dns_port: self.dns.port,
            private_subnet: self.dns.private_subnet.clone(),
            forwarders: self.dns.forwarders.clone(),
            cache_ttl_seconds: self.dns.cache_ttl_seconds,
            zone_ttl_seconds: base.zone_ttl_seconds,
            log_queries: self.dns.log_queries,
            hosts,
        }
    }
}

#[cfg(test)]
#[path = "stack_topology_tests.rs"]
mod tests;
