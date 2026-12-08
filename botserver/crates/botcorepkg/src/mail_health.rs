//! `mail_health` — the readiness contract of the mail container (issue #3163).
//!
//! The installer starts one Stalwart process; the application has to answer two
//! separate questions about it, and they are not the same question:
//!
//! | Question | Signal | Where |
//! |----------|--------|-------|
//! | Is the component alive? | `GET https://localhost:8025/health` | the installer's `check_cmd` |
//! | Can this deployment send and receive right now? | every listener accepts a TCP connection | this module |
//!
//! [`PROBES`] is derived from [`LISTENERS`] — the same constant the generated
//! `conf/email/config.toml` is rendered from — so a port can never be probed
//! without a listener behind it, or declared without a probe. The roles are
//! what the readiness answer is built from:
//!
//! | Role | Port today | Missing means |
//! |------|-----------|---------------|
//! | [`ProbeRole::Health`] | 8025 | the node is down (nothing answers the management API) |
//! | [`ProbeRole::Submission`] | 465 | outbound mail cannot be submitted |
//! | [`ProbeRole::Delivery`] | 25 | inbound mail is not accepted |
//! | [`ProbeRole::Mailbox`] | 993 | no mailbox protocol is reachable (at least one must answer) |
//!
//! Three rules are part of the contract and are asserted by the tests:
//!
//! * **Submission is implicit TLS only.** The only submission listener is 465
//!   ([`SUBMISSIONS_PORT`]); a plaintext submission port (587) is not published,
//!   because it would accept `AUTH` in the clear before `STARTTLS`.
//! * **The only mailbox port is implicit TLS.** `imaps/993` is the sole mailbox
//!   listener; 143 is not published at all (#3163, criterion 8), because the
//!   pinned 0.15 declarative listener exposes only `tls.implicit` and nothing in
//!   the file can make a plaintext socket refuse `AUTH` before `STARTTLS`.
//! * **Every probe is a TCP connect**, never a login, so probing is cheap and
//!   leaves no session or audit noise behind. The TLS handshake is the client's
//!   job, not the health check's.
//!
//! A probe is deliberately boring: resolve, connect with a deadline, drop. A
//! listener that accepts and immediately closes still counts as reachable —
//! readiness asks "is this protocol served here", not "does this mailbox
//! authenticate".

use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::stalwart_config::{HTTP_PORT, LISTENERS, SMTP_PORT, SUBMISSIONS_PORT};

/// Path the liveness probe asks for.
pub const HEALTH_PATH: &str = "/health";

/// Name the installer's probe uses: it runs on the same host as the component.
pub const PROBE_HOST: &str = "localhost";

/// Deadline of one TCP probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// What a listener exists for, which is what a readiness answer is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeRole {
    /// Management API and liveness probe.
    Health,
    /// Outbound submission (implicit TLS).
    Submission,
    /// Inbound SMTP delivery from other mail servers.
    Delivery,
    /// Mailbox access; the mailbox is served on implicit TLS only (993).
    Mailbox,
}

impl ProbeRole {
    /// Short label used in the readiness detail.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::Submission => "submission",
            Self::Delivery => "delivery",
            Self::Mailbox => "mailbox",
        }
    }

    /// `true` when a missing listener makes the deployment unable to send.
    #[must_use]
    pub fn gates_outbound(self) -> bool {
        matches!(self, Self::Health | Self::Submission)
    }
}

/// One listener the readiness check connects to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailProbe {
    /// Listener id, the same one `[server.listener.<id>]` uses.
    pub id: &'static str,
    /// Port the listener binds.
    pub port: u16,
    /// Stalwart protocol name.
    pub protocol: &'static str,
    /// Why the listener exists.
    pub role: ProbeRole,
    /// `true` when TLS starts on the first byte (so `https`, not `http`).
    pub implicit_tls: bool,
}

/// The role of a listener, decided by its port.
///
/// A port is a constant of the component registry, so the mapping belongs here
/// and not in the configuration: the renderer, the installer's port list and
/// this table are the same numbers.
///
/// 143 is not shipped as a listener (#3163, criterion 8) but keeps its arm: a
/// plaintext IMAP listener would still be classified as a mailbox, never as the
/// health listener, and `no_plaintext_imap_listener_is_published` fails first.
const fn role_of_port(port: u16) -> ProbeRole {
    match port {
        25 => ProbeRole::Delivery,
        465 => ProbeRole::Submission,
        143 | 993 => ProbeRole::Mailbox,
        _ => ProbeRole::Health,
    }
}

/// Number of listeners the contract covers.
///
/// Spelled out because an array length must be a plain constant expression; the
/// tests fail if it ever disagrees with [`LISTENERS`] or [`PROBES`].
pub const PROBE_COUNT: usize = 4;

/// Build [`PROBES`] from [`LISTENERS`] at compile time.
const fn probes_from_listeners() -> [MailProbe; PROBE_COUNT] {
    let mut probes = [MailProbe {
        id: "",
        port: 0,
        protocol: "",
        role: ProbeRole::Health,
        implicit_tls: false,
    }; PROBE_COUNT];
    let mut index = 0;
    while index < PROBE_COUNT {
        let listener = LISTENERS[index];
        probes[index] = MailProbe {
            id: listener.id,
            port: listener.port,
            protocol: listener.protocol,
            role: role_of_port(listener.port),
            implicit_tls: listener.implicit_tls,
        };
        index += 1;
    }
    probes
}

/// Every listener the readiness contract expects to answer.
pub const PROBES: [MailProbe; PROBE_COUNT] = probes_from_listeners();

/// Validate the listener/readiness contract before opening any sockets.
///
/// This is intentionally defensive: the values are normally compile-time
/// constants, but they are also assembled from generated configuration and
/// installer metadata. A drifted or duplicated port must fail closed rather
/// than make readiness report a capability for the wrong listener.
pub fn validate_probe_contract() -> Result<(), String> {
    if PROBES.len() != LISTENERS.len() || PROBES.len() != PROBE_COUNT {
        return Err("mail probe/listener counts differ".to_string());
    }

    for (index, probe) in PROBES.iter().enumerate() {
        let listener = LISTENERS[index];
        if probe.id != listener.id || probe.port != listener.port || probe.protocol != listener.protocol {
            return Err(format!("probe {} does not match listener registry", probe.id));
        }
        if probe.role == ProbeRole::Submission && !probe.implicit_tls {
            return Err(format!("submission listener {} is not implicit TLS", probe.id));
        }
        if probe.port == 143 {
            return Err("plaintext IMAP listener is not allowed".to_string());
        }
        for other in PROBES.iter().take(index) {
            if probe.id == other.id || probe.port == other.port {
                return Err(format!("duplicate mail listener {}:{}", probe.id, probe.port));
            }
        }
    }

    if !PROBES.iter().any(|probe| probe.port == HTTP_PORT && probe.role == ProbeRole::Health) {
        return Err("management health listener is missing".to_string());
    }
    Ok(())
}

/// Liveness URL of a mail host, with the scheme of the health listener.
#[must_use]
pub fn health_url(host: &str) -> String {
    let host = host.trim();
    let host = if host.is_empty() { PROBE_HOST } else { host };
    let scheme = if http_listener_uses_tls() {
        "https"
    } else {
        "http"
    };
    format!("{scheme}://{host}:{HTTP_PORT}{HEALTH_PATH}")
}

/// `true` while `[server.listener.http]` wraps the socket in TLS.
fn http_listener_uses_tls() -> bool {
    let mut index = 0;
    while index < LISTENERS.len() {
        if LISTENERS[index].port == HTTP_PORT {
            return LISTENERS[index].implicit_tls;
        }
        index += 1;
    }
    true
}

/// The installer's liveness command (Unix).
///
/// `-k` because the mail server presents its self-signed certificate until
/// `register_secrets` has written the tenant pair, exactly as before.
#[must_use]
pub fn liveness_command() -> String {
    let url = health_url(PROBE_HOST);
    format!("curl -f -k --connect-timeout 2 -m 5 {url} >/dev/null 2>&1")
}

/// The installer's liveness command (Windows).
#[must_use]
pub fn liveness_command_windows() -> String {
    let url = health_url(PROBE_HOST);
    format!("curl -f -k --connect-timeout 2 -m 5 {url} >NUL 2>&1")
}

/// The submission port the contract allows.
#[must_use]
pub fn submission_port() -> u16 {
    SUBMISSIONS_PORT
}

/// The inbound delivery port the contract allows.
#[must_use]
pub fn delivery_port() -> u16 {
    SMTP_PORT
}

/// Ports on the registry that must never carry credentials in the clear.
///
/// Submission authenticates by definition; the generated configuration only
/// exposes it behind implicit TLS.
#[must_use]
pub fn authenticated_ports() -> Vec<u16> {
    PROBES
        .iter()
        .filter(|probe| probe.role == ProbeRole::Submission)
        .map(|probe| probe.port)
        .collect()
}

/// Answer of one probe. `reachable` is a TCP connect result, nothing more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeOutcome {
    /// Listener id the probe asked about.
    pub probe: &'static str,
    /// Port that was connected to.
    pub port: u16,
    /// Role of the listener.
    pub role: ProbeRole,
    /// `true` when the connection was accepted before the deadline.
    pub reachable: bool,
    /// Why the probe failed, when it did. Never carries a credential.
    pub detail: String,
}

impl ProbeOutcome {
    /// A reachable listener.
    #[must_use]
    pub fn reachable(probe: &MailProbe) -> Self {
        Self {
            probe: probe.id,
            port: probe.port,
            role: probe.role,
            reachable: true,
            detail: String::new(),
        }
    }

    /// A listener that did not accept a connection.
    #[must_use]
    pub fn unreachable(probe: &MailProbe, detail: impl Into<String>) -> Self {
        Self {
            probe: probe.id,
            port: probe.port,
            role: probe.role,
            reachable: false,
            detail: detail.into(),
        }
    }
}

/// Overall state of a mail node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadinessState {
    /// Every listener answered.
    Ready,
    /// The node answers, but at least one protocol is missing.
    Degraded,
    /// Nothing answers the management API: treat the node as down.
    Down,
}

/// What the application may do right now, derived from the probes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailReadiness {
    /// Ready / degraded / down.
    pub state: ReadinessState,
    /// Outbound submission is reachable (queue instead of sending when false).
    pub can_send: bool,
    /// Inbound delivery is reachable.
    pub can_receive: bool,
    /// At least one mailbox listener answers.
    pub can_read: bool,
    /// Human-readable reasons: one per missing capability, naming each refused
    /// listener of a capability that is missing. No secrets.
    pub unavailable: Vec<String>,
}

impl MailReadiness {
    /// The answer a failed probe round produces.
    #[must_use]
    pub fn down(reason: impl Into<String>) -> Self {
        Self {
            state: ReadinessState::Down,
            can_send: false,
            can_receive: false,
            can_read: false,
            unavailable: vec![reason.into()],
        }
    }

    /// `true` when outbound mail can be submitted on this node.
    #[must_use]
    pub fn is_sendable(&self) -> bool {
        self.can_send
    }

    /// One line for a log or an admin page.
    #[must_use]
    pub fn summary(&self) -> String {
        let state = match self.state {
            ReadinessState::Ready => "ready",
            ReadinessState::Degraded => "degraded",
            ReadinessState::Down => "down",
        };
        if self.unavailable.is_empty() {
            return state.to_string();
        }
        format!("{state}: {}", self.unavailable.join("; "))
    }
}

/// Classify a probe round. Pure, so the answer can be tested without a server.
///
/// * no health answer -> [`ReadinessState::Down`], nothing is usable;
/// * health answer, a capability missing -> [`ReadinessState::Degraded`];
/// * every probe reachable -> [`ReadinessState::Ready`].
///
/// A capability that was not probed at all counts as missing: an empty round
/// reports `Down`, never `Ready`.
#[must_use]
pub fn evaluate(outcomes: &[ProbeOutcome]) -> MailReadiness {
    let mut health = false;
    let mut submission = false;
    let mut delivery = false;
    let mut mailbox = false;
    let mut unavailable = Vec::new();

    for outcome in outcomes {
        if !outcome.reachable {
            continue;
        }
        match outcome.role {
            ProbeRole::Health => health = true,
            ProbeRole::Submission => submission = true,
            ProbeRole::Delivery => delivery = true,
            ProbeRole::Mailbox => mailbox = true,
        }
    }

    if !health {
        return MailReadiness::down(format!("the management API on {HTTP_PORT} did not answer"));
    }
    for outcome in outcomes {
        // One refused listener is a reason only when its capability is missing:
        // a second listener of a capability that another one already answered
        // must not degrade a node. The shipped round has one listener per
        // capability (`mailbox` is 993 only since #3163), so this branch is
        // exercised by the classifier tests with a synthetic round.
        let capability_missing = match outcome.role {
            ProbeRole::Health => false,
            ProbeRole::Submission => !submission,
            ProbeRole::Delivery => !delivery,
            ProbeRole::Mailbox => !mailbox,
        };
        if !outcome.reachable && capability_missing {
            unavailable.push(format!(
                "{} listener '{}' on {}: {}",
                outcome.role.as_str(),
                outcome.probe,
                outcome.port,
                if outcome.detail.is_empty() {
                    "no connection"
                } else {
                    outcome.detail.as_str()
                }
            ));
        }
    }
    if !submission {
        unavailable.push(format!("submission on {SUBMISSIONS_PORT} is not served"));
    }
    if !delivery {
        unavailable.push(format!("inbound delivery on {SMTP_PORT} is not served"));
    }
    if !mailbox {
        unavailable.push("no mailbox listener (993) is served".to_string());
    }

    MailReadiness {
        state: if unavailable.is_empty() {
            ReadinessState::Ready
        } else {
            ReadinessState::Degraded
        },
        can_send: submission,
        can_receive: delivery,
        can_read: mailbox,
        unavailable,
    }
}

/// Connect to one listener and report whether it accepted.
#[must_use]
pub fn probe_tcp(host: &str, probe: &MailProbe, timeout: Duration) -> ProbeOutcome {
    let host = host.trim();
    let candidates: Vec<_> = match (host, probe.port).to_socket_addrs() {
        Ok(addresses) => addresses.collect(),
        Err(error) => {
            return ProbeOutcome::unreachable(probe, format!("cannot resolve {host}: {error}"));
        }
    };
    if candidates.is_empty() {
        return ProbeOutcome::unreachable(probe, format!("{host} resolved to no address"));
    }
    let mut last = String::new();
    for address in candidates {
        match TcpStream::connect_timeout(&address, timeout) {
            Ok(stream) => {
                drop(stream);
                return ProbeOutcome::reachable(probe);
            }
            Err(error) => last = error.to_string(),
        }
    }
    ProbeOutcome::unreachable(probe, last)
}

/// Probe every listener of `host` and classify the round.
#[must_use]
pub fn probe(host: &str, timeout: Duration) -> MailReadiness {
    if let Err(reason) = validate_probe_contract() {
        log::error!("Mail readiness contract is invalid: {reason}");
        return MailReadiness::down(reason);
    }
    let outcomes: Vec<ProbeOutcome> = PROBES
        .iter()
        .map(|probe| probe_tcp(host, probe, timeout))
        .collect();
    let readiness = evaluate(&outcomes);
    if readiness.state != ReadinessState::Ready {
        log::warn!(
            "Mail readiness of {host} is {} ({})",
            readiness.summary(),
            outcomes.len()
        );
    }
    readiness
}

#[cfg(test)]
#[path = "mail_health_tests.rs"]
mod tests;
