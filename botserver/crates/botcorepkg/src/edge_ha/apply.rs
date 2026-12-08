//! The production entry point of the HA edge configuration (#3164).
//!
//! The renderers in `caddy.rs`, `zone.rs` and `meet.rs` are pure; until this
//! module existed nothing in the product called them, so an install could only
//! ever produce the single-replica files of #3108/#3109/#3110.
//!
//! [`apply_edge_configs`] is what the installer runs before an edge component
//! starts:
//!
//! 1. read the operator's replica inventory (`<stack>/conf/edge-replicas.json`,
//!    see `apply_inventory`); no file means "single replica", and the shipped
//!    writers stay in charge of every file;
//! 2. render the Caddyfile, the tenant zone and (for a declared media cluster)
//!    the LiveKit configuration for that inventory;
//! 3. hand each render to its structural parser — the same one the fixtures and
//!    `scripts/check_edge_configs.py` use, because `caddy validate` and
//!    `named-checkzone` are not guaranteed to exist on the host;
//! 4. only then let `write_generated` replace the live file, which keeps the
//!    existing guarantees: identical bytes are never rewritten, a differing
//!    file is copied to `<name>.prev-<epoch>` first, the replacement is an
//!    atomic rename.
//!
//! A render the parser refuses never reaches step 4: the caller gets
//! [`EdgeApplyError::Rejected`], which carries the surface, the path, the
//! offending site/zone owners and every message, and the live file is left
//! byte-identical. Nothing here reads the process environment; the inventory is
//! a file in the stack, exactly like `conf/topology.json` (#3245).

use std::path::{Path, PathBuf};

use crate::dns_config::WriteOutcome;
use crate::infra_defaults::InfraDefaults;
use crate::meet_config::{
    ensure_meet_config, resolve_keys, resolve_turn, write_meet_config, MeetConfigInputs,
    MeetConfigOutcome, MeetKeys,
};
use crate::proxy_config::{MailAdminExposure, ProxyUpstreams, CADDYFILE_NAME, CONF_DIR};

#[path = "apply_inventory.rs"]
mod inventory;
pub use inventory::{inventory_path, EdgeInventory, EDGE_INVENTORY_FILE};

use super::meet::{render_meet_config_ha, MeetHa};
use super::write::{write_generated, GeneratedWrite};
use super::zone::render_zone_replicas;
use super::{
    render_caddyfile_ha, violation_subjects, violations_result, CaddyHa, ReplicaSet, Violation,
};

/// One generated edge file the HA path owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeSurface {
    /// `conf/Caddyfile`.
    Caddyfile,
    /// `conf/dns/<domain>.zone`.
    Zone,
    /// `conf/meet/config.yaml`.
    Meet,
}

impl EdgeSurface {
    /// Stable name used in logs and in a refusal.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Caddyfile => "Caddyfile",
            Self::Zone => "zone",
            Self::Meet => "LiveKit config",
        }
    }

    /// The structural parser of this surface.
    fn violations(self, text: &str) -> Vec<Violation> {
        match self {
            Self::Caddyfile => super::caddy::caddyfile_violations(text),
            Self::Zone => super::zone::zone_violations(text),
            Self::Meet => super::meet::meet_violations(text),
        }
    }
}

/// A rendered file the structural parser refused. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeRejected {
    /// Which file was rendered.
    pub surface: EdgeSurface,
    /// The live file that was left untouched.
    pub path: PathBuf,
    /// Site hosts (`system.example.org`) or zone owners (`system`) the parser
    /// blamed, in first-seen order; empty when only file-level rules failed.
    pub subjects: Vec<String>,
    /// Every violation, as the parser reported it.
    pub detail: String,
}

impl std::fmt::Display for EdgeRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let blame = if self.subjects.is_empty() {
            "a file-level rule".to_string()
        } else {
            format!("offending {}", self.subjects.join(", "))
        };
        write!(
            f,
            "{} for {} was refused by the structural parser ({blame}): {}; the live file was not replaced",
            self.surface.as_str(),
            self.path.display(),
            self.detail
        )
    }
}

/// What one render did to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeApplied {
    /// The file that was reconciled.
    pub path: PathBuf,
    /// Created, replaced (with the backup path) or left unchanged.
    pub write: GeneratedWrite,
}

impl EdgeApplied {
    fn new(path: PathBuf, write: GeneratedWrite) -> Self {
        Self { path, write }
    }

    /// The outcome of a writer that reports its own enum (`dns_config`'s
    /// `WriteOutcome`) instead of [`GeneratedWrite`].
    fn from_outcome(path: PathBuf, outcome: WriteOutcome) -> Self {
        let write = match outcome {
            WriteOutcome::Unchanged => GeneratedWrite::Unchanged,
            WriteOutcome::Written => GeneratedWrite::Written { backup: None },
        };
        Self { path, write }
    }
}

impl std::fmt::Display for EdgeApplied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.path.display(), self.write)
    }
}

/// Every file one apply reconciled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeApplyReport {
    /// `conf/dns/Corefile` — replica-independent, but written with the same
    /// pass so a fresh cluster has a resolver config.
    pub corefile: EdgeApplied,
    /// `conf/Caddyfile`.
    pub caddyfile: EdgeApplied,
    /// `conf/dns/<domain>.zone`.
    pub zone: EdgeApplied,
    /// `conf/meet/config.yaml`, only when the inventory declares a cluster.
    pub meet: Option<EdgeApplied>,
}

impl std::fmt::Display for EdgeApplyReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}; {}; {}", self.corefile, self.caddyfile, self.zone)?;
        match &self.meet {
            Some(meet) => write!(f, "; {meet}"),
            None => Ok(()),
        }
    }
}

/// Why an apply did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EdgeApplyError {
    /// `conf/edge-replicas.json` is unreadable, or names something this build
    /// does not know. Refusing beats rendering an inventory the operator did
    /// not mean.
    Inventory {
        /// The file that is wrong.
        source: String,
        /// What is wrong, naming the role or address.
        detail: String,
    },
    /// The parser refused a render; the live file is untouched.
    Rejected(EdgeRejected),
    /// The bytes passed the parser, but a prerequisite or the write failed.
    Failed {
        /// Which file was being written.
        surface: EdgeSurface,
        /// The failure, with its path.
        detail: String,
    },
    /// `conf/dns/Corefile` could not be written.
    Corefile {
        /// The failure, with its path.
        detail: String,
    },
}

impl std::fmt::Display for EdgeApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Inventory { source, detail } => {
                write!(f, "edge replica inventory {source} is invalid: {detail}")
            }
            Self::Rejected(rejected) => rejected.fmt(f),
            Self::Failed { surface, detail } => {
                write!(f, "cannot write the {}: {detail}", surface.as_str())
            }
            Self::Corefile { detail } => write!(f, "cannot write the DNS Corefile: {detail}"),
        }
    }
}

impl std::error::Error for EdgeApplyError {}

/// Render, validate and persist the HA edge files of `stack`.
///
/// `Ok(None)` when the stack declares no inventory: nothing is rendered and the
/// shipped single-replica writers keep the files they own.
pub fn apply_edge_configs(stack: &Path) -> Result<Option<EdgeApplyReport>, EdgeApplyError> {
    match EdgeInventory::from_stack(stack)? {
        Some(inventory) => apply_edge_configs_with(stack, &inventory).map(Some),
        None => Ok(None),
    }
}

/// The same apply for an inventory the caller already holds.
pub fn apply_edge_configs_with(
    stack: &Path,
    inventory: &EdgeInventory,
) -> Result<EdgeApplyReport, EdgeApplyError> {
    let defaults = InfraDefaults::from_stack(stack);
    let corefile = apply_corefile(&defaults)?;
    let caddyfile = apply_caddyfile_ha(stack, &defaults, inventory)?;
    let zone = apply_zone_ha(&defaults, inventory)?;
    let meet = apply_meet_ha(stack, &defaults, inventory)?;
    Ok(EdgeApplyReport {
        corefile,
        caddyfile,
        zone,
        meet,
    })
}

/// Write `conf/dns/Corefile` — the resolver's own config, unchanged by the
/// replica count but required by the CoreDNS start command.
fn apply_corefile(defaults: &InfraDefaults) -> Result<EdgeApplied, EdgeApplyError> {
    let path = defaults.corefile_path();
    let outcome = crate::dns_config::write_corefile(defaults).map_err(|error| {
        EdgeApplyError::Corefile {
            detail: format!("{}: {error:#}", path.display()),
        }
    })?;
    Ok(EdgeApplied::from_outcome(path, outcome))
}

/// Render and persist `conf/Caddyfile` for the declared replica set.
pub fn apply_caddyfile_ha(
    stack: &Path,
    defaults: &InfraDefaults,
    inventory: &EdgeInventory,
) -> Result<EdgeApplied, EdgeApplyError> {
    let rendered = render_caddyfile_ha(
        defaults,
        ProxyUpstreams::from_stack(stack),
        MailAdminExposure::from_stack(stack),
        inventory.replicas(),
        inventory.caddy(),
    );
    let path = stack.join(CONF_DIR).join(CADDYFILE_NAME);
    let write = write_validated(&path, &rendered, EdgeSurface::Caddyfile)?;
    Ok(EdgeApplied::new(path, write))
}

/// Render and persist the tenant zone, bumping the serial only when a record
/// changed so a secondary transfers on change and nothing more.
pub fn apply_zone_ha(
    defaults: &InfraDefaults,
    inventory: &EdgeInventory,
) -> Result<EdgeApplied, EdgeApplyError> {
    let path = defaults.zone_path();
    let existing = std::fs::read_to_string(&path).ok();
    let mail = crate::mail_provision::read_records(defaults.stack_dir());
    let (rendered, serial) =
        zone_with_next_serial(defaults, inventory.replicas(), mail.as_ref(), existing.as_deref());
    let write = write_validated(&path, &rendered, EdgeSurface::Zone)?;
    log::info!("edge HA: zone serial {serial} ({})", path.display());
    Ok(EdgeApplied::new(path, write))
}

/// The zone bytes and the serial they carry.
///
/// An unchanged inventory keeps the serial it already published; a changed
/// record bumps it, so `write_generated` sees identical bytes and leaves the
/// file alone when nothing changed.
fn zone_with_next_serial(
    defaults: &InfraDefaults,
    replicas: &ReplicaSet,
    mail: Option<&crate::mail_provision::MailDnsRecords>,
    existing: Option<&str>,
) -> (String, u64) {
    let previous = existing.and_then(zone_serial);
    let probe = previous.unwrap_or_else(super::serial_now);
    let rendered = render_zone_replicas(defaults, probe, replicas, mail);
    if let Some(existing) = existing {
        if serial_line(existing) == serial_line(&rendered) {
            return (rendered, probe);
        }
    }
    let serial = previous.map_or_else(super::serial_now, |value| value.saturating_add(1));
    (render_zone_replicas(defaults, serial, replicas, mail), serial)
}

/// The serial a generated zone carries (`<serial> ; serial`).
fn zone_serial(text: &str) -> Option<u64> {
    text.lines()
        .find(|line| line.trim_end().ends_with("; serial"))
        .and_then(|line| line.split_whitespace().next())
        .and_then(|token| token.parse::<u64>().ok())
}

/// The zone with the serial value replaced by a marker, for comparison.
fn serial_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if line.trim_end().ends_with("; serial") {
            out.push_str("<serial>\t; serial\n");
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Render and persist the coordinated LiveKit config of a declared cluster.
fn apply_meet_ha(
    stack: &Path,
    defaults: &InfraDefaults,
    inventory: &EdgeInventory,
) -> Result<Option<EdgeApplied>, EdgeApplyError> {
    let ha = inventory.meet();
    if ha.redis_address.as_deref().unwrap_or("").trim().is_empty() {
        return Ok(None);
    }
    let failed = |detail: String| EdgeApplyError::Failed {
        surface: EdgeSurface::Meet,
        detail,
    };
    // The single-node file is rendered first on purpose: it provisions the key
    // pair and the certificate pair the component's start command names, and
    // the HA render below only adds coordination to the same document.
    ensure_meet_config(stack).map_err(|error| failed(format!("{error:#}")))?;
    let probe = MeetConfigInputs::from_defaults(
        defaults,
        MeetKeys {
            app_id: String::new(),
            app_secret: String::new(),
        },
        None,
    );
    let (keys, _source) = resolve_keys(&probe.secrets_path())
        .map_err(|error| failed(format!("{}: {error:#}", probe.secrets_path().display())))?;
    let inputs = MeetConfigInputs::from_defaults(defaults, keys, resolve_turn());
    let rendered = render_meet_config_ha(&inputs, ha);
    let target = inputs.config_path();
    // The HA guard runs before the writer that owns the 0600 mode, so a bad
    // cluster stanza cannot replace a working configuration either.
    validate_render(&target, &rendered, EdgeSurface::Meet)?;
    let outcome = write_meet_config(&target, &rendered)
        .map_err(|error| failed(format!("{}: {error}", target.display())))?;
    let write = match outcome {
        MeetConfigOutcome::Unchanged => GeneratedWrite::Unchanged,
        MeetConfigOutcome::Written => GeneratedWrite::Written { backup: None },
        MeetConfigOutcome::WrittenWithBackup(backup) => GeneratedWrite::Written {
            backup: Some(backup),
        },
    };
    Ok(Some(EdgeApplied::new(target, write)))
}

/// **The ordering this module exists for:** parse first, write second.
///
/// A refused render never reaches `write_generated`, so the live file keeps
/// exactly the bytes it had (and no backup file is created either).
pub fn write_validated(
    path: &Path,
    content: &str,
    surface: EdgeSurface,
) -> Result<GeneratedWrite, EdgeApplyError> {
    validate_render(path, content, surface)?;
    write_generated(path, content).map_err(|error| EdgeApplyError::Failed {
        surface,
        detail: format!("{}: {error:#}", path.display()),
    })
}

/// Parse a render and report the refusal, without touching the filesystem.
///
/// Split from [`write_validated`] for a surface whose writer owns more than the
/// bytes (the LiveKit config is mode 0600 because of its `keys` block).
pub fn validate_render(
    path: &Path,
    content: &str,
    surface: EdgeSurface,
) -> Result<(), EdgeApplyError> {
    let violations = surface.violations(content);
    if violations.is_empty() {
        return Ok(());
    }
    Err(EdgeApplyError::Rejected(EdgeRejected {
        surface,
        path: path.to_path_buf(),
        subjects: violation_subjects(&violations),
        detail: violations_result(violations).err().unwrap_or_default(),
    }))
}
