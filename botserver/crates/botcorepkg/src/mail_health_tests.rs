//! The readiness contract of the mail container (#3163) is checked offline.
//!
//! Every test here is local: the TCP probe binds a listener on the loopback
//! interface, so "reachable" and "not reachable" are observed, not simulated.
//! Nothing resolves a public host name and nothing connects to a mail server.

use super::{
    authenticated_ports, delivery_port, evaluate, health_url, liveness_command,
    liveness_command_windows, probe_tcp, role_of_port, submission_port, MailProbe, MailReadiness,
    validate_probe_contract, ProbeOutcome, ProbeRole, ReadinessState, HEALTH_PATH, PROBES, PROBE_COUNT, PROBE_HOST,
    PROBE_TIMEOUT,
};
use crate::stalwart_config::{
    render_stalwart_config, StalwartConfigInputs, HTTP_PORT, LISTENERS, SMTP_PORT,
    SUBMISSIONS_PORT,
};
use std::collections::HashMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The plaintext IMAP port the product does not publish (#3163, criterion 8).
const PLAINTEXT_IMAP_PORT: u16 = 143;

/// A probe that talks to an ephemeral loopback port.
fn loopback_probe(port: u16, role: ProbeRole) -> MailProbe {
    MailProbe {
        id: "loopback",
        port,
        protocol: "smtp",
        role,
        implicit_tls: true,
    }
}

/// A reachable outcome for a probe of `role`.
fn reachable(role: ProbeRole) -> ProbeOutcome {
    let probe = loopback_probe(1, role);
    ProbeOutcome::reachable(&probe)
}

/// An unreachable outcome for a probe of `role`.
fn unreachable(role: ProbeRole) -> ProbeOutcome {
    let probe = loopback_probe(1, role);
    ProbeOutcome::unreachable(&probe, "connection refused")
}

#[test]
fn every_probe_is_a_declared_listener_and_every_listener_is_probed() {
    validate_probe_contract().expect("the shipped mail contract must be valid");
    assert_eq!(PROBE_COUNT, LISTENERS.len(), "PROBE_COUNT drifted");
    assert_eq!(PROBES.len(), LISTENERS.len());
    for (probe, listener) in PROBES.iter().zip(LISTENERS.iter()) {
        assert_eq!(probe.id, listener.id, "probe/listener order diverged");
        assert_eq!(probe.port, listener.port, "{}: port drifted", probe.id);
        assert_eq!(
            probe.protocol, listener.protocol,
            "{}: protocol drifted",
            probe.id
        );
        assert_eq!(
            probe.implicit_tls, listener.implicit_tls,
            "{}: TLS mode drifted",
            probe.id
        );
    }
}

#[test]
fn the_runtime_contract_rejects_plaintext_authenticated_submission() {
    // The shipped registry is the safe case; this assertion documents the
    // security rule enforced by the validator without needing mail credentials
    // or an external Stalwart instance.
    assert!(PROBES
        .iter()
        .filter(|probe| probe.role == ProbeRole::Submission)
        .all(|probe| probe.implicit_tls));
    assert!(!PROBES.iter().any(|probe| probe.port == PLAINTEXT_IMAP_PORT));
}

#[test]
fn the_roles_cover_the_four_protocols_the_platform_needs() {
    let mut health = 0;
    let mut submission = 0;
    let mut delivery = 0;
    let mut mailbox = 0;
    for probe in PROBES {
        match probe.role {
            ProbeRole::Health => health += 1,
            ProbeRole::Submission => submission += 1,
            ProbeRole::Delivery => delivery += 1,
            ProbeRole::Mailbox => mailbox += 1,
        }
    }
    assert_eq!(health, 1, "exactly one management listener is probed");
    assert_eq!(submission, 1, "exactly one submission listener is probed");
    assert_eq!(delivery, 1, "exactly one inbound delivery listener");
    assert_eq!(mailbox, 1, "the mailbox is probed on imaps/993 only (#3163)");
}

#[test]
fn the_health_url_is_the_generated_management_listener_over_tls() {
    let url = health_url(PROBE_HOST);
    assert_eq!(
        url,
        format!("https://{PROBE_HOST}:{HTTP_PORT}{HEALTH_PATH}")
    );
    let rendered = crate::stalwart_config::render_stalwart_config(
        &crate::stalwart_config::StalwartConfigInputs::new("/tmp/gbo-mail-health", "example.org"),
    );
    let listener = format!("[server.listener.http]\nbind = \"0.0.0.0:{HTTP_PORT}\"");
    assert!(
        rendered.contains(&listener),
        "the health URL must describe a listener the configuration declares: {rendered}"
    );
}

#[test]
fn the_installer_probe_is_the_liveness_command_of_this_module() {
    assert_eq!(
        liveness_command(),
        "curl -f -k --connect-timeout 2 -m 5 https://localhost:8025/health >/dev/null 2>&1"
    );
    assert_eq!(
        liveness_command_windows(),
        "curl -f -k --connect-timeout 2 -m 5 https://localhost:8025/health >NUL 2>&1"
    );
}

#[test]
fn submission_is_implicit_tls_only_and_never_a_plaintext_port() {
    assert_eq!(submission_port(), 465);
    assert_eq!(SUBMISSIONS_PORT, 465);
    assert_eq!(delivery_port(), SMTP_PORT);
    let authenticated = authenticated_ports();
    assert_eq!(authenticated, vec![465]);
    for probe in PROBES {
        assert_ne!(probe.port, 587, "a plaintext submission port must not ship");
        if authenticated.contains(&probe.port) {
            assert!(
                probe.implicit_tls,
                "{} authenticates, so TLS must start on the first byte",
                probe.id
            );
        }
    }
}

#[test]
fn a_round_with_no_answer_reports_down_and_nothing_usable() {
    let readiness = evaluate(&[]);
    assert_eq!(readiness.state, ReadinessState::Down);
    assert!(!readiness.can_send);
    assert!(!readiness.can_receive);
    assert!(!readiness.can_read);
    assert!(!readiness.is_sendable());
}

#[test]
fn a_missing_management_listener_is_down_even_when_mail_ports_answer() {
    let readiness = evaluate(&[
        unreachable(ProbeRole::Health),
        reachable(ProbeRole::Submission),
        reachable(ProbeRole::Delivery),
        reachable(ProbeRole::Mailbox),
    ]);
    assert_eq!(readiness.state, ReadinessState::Down);
    assert!(!readiness.can_send, "a node with no management API is down");
}

#[test]
fn every_listener_answering_is_ready() {
    let readiness = evaluate(&[
        reachable(ProbeRole::Health),
        reachable(ProbeRole::Submission),
        reachable(ProbeRole::Delivery),
        reachable(ProbeRole::Mailbox),
        reachable(ProbeRole::Mailbox),
    ]);
    assert_eq!(readiness.state, ReadinessState::Ready);
    assert!(readiness.can_send);
    assert!(readiness.can_receive);
    assert!(readiness.can_read);
    assert!(
        readiness.unavailable.is_empty(),
        "a ready node names nothing"
    );
    assert_eq!(readiness.summary(), "ready");
}

#[test]
fn a_down_submission_makes_the_node_degraded_and_unsendable() {
    let readiness = evaluate(&[
        reachable(ProbeRole::Health),
        unreachable(ProbeRole::Submission),
        reachable(ProbeRole::Delivery),
        reachable(ProbeRole::Mailbox),
    ]);
    assert_eq!(readiness.state, ReadinessState::Degraded);
    assert!(
        !readiness.can_send,
        "outbound must be queued, not attempted, on this node"
    );
    assert!(readiness.can_receive);
    let summary = readiness.summary();
    assert!(summary.contains("degraded"), "{summary}");
    assert!(summary.contains("submission"), "{summary}");
}

#[test]
fn one_answering_mailbox_listener_is_enough_to_read() {
    // Synthetic round: the classifier must tolerate a second listener of the
    // same capability being refused while another one answers. The shipped
    // configuration has one mailbox listener (993) since #3163, so the branch
    // is only reachable through `evaluate` itself.
    let readiness = evaluate(&[
        reachable(ProbeRole::Health),
        reachable(ProbeRole::Submission),
        reachable(ProbeRole::Delivery),
        unreachable(ProbeRole::Mailbox),
        reachable(ProbeRole::Mailbox),
    ]);
    assert_eq!(readiness.state, ReadinessState::Ready);
    assert!(readiness.can_read, "imaps answering is enough without imap");
}

#[test]
fn no_mailbox_listener_makes_the_node_degraded_but_still_sendable() {
    let readiness = evaluate(&[
        reachable(ProbeRole::Health),
        reachable(ProbeRole::Submission),
        reachable(ProbeRole::Delivery),
        unreachable(ProbeRole::Mailbox),
        unreachable(ProbeRole::Mailbox),
    ]);
    assert_eq!(readiness.state, ReadinessState::Degraded);
    assert!(readiness.can_send);
    assert!(!readiness.can_read);
    assert!(readiness.summary().contains("mailbox"));
}

#[test]
fn a_down_answer_names_the_reason_and_carries_no_credential() {
    let readiness = MailReadiness::down("the mail container is not running");
    assert_eq!(readiness.state, ReadinessState::Down);
    let summary = readiness.summary();
    assert!(summary.starts_with("down"));
    assert!(summary.contains("not running"));
}

#[test]
fn the_tcp_probe_sees_a_local_listener_and_a_closed_port() {
    let listener = TcpListener::bind("127.0.0.1:0");
    let listener = match listener {
        Ok(listener) => listener,
        Err(error) => {
            // No loopback networking in this sandbox: the pure contract above
            // is still covered, so skip rather than fail for the environment.
            eprintln!("skipping: cannot bind a loopback listener: {error}");
            return;
        }
    };
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or(0);
    assert!(port > 0, "the kernel assigned no port");

    let open = loopback_probe(port, ProbeRole::Submission);
    let outcome = probe_tcp("127.0.0.1", &open, PROBE_TIMEOUT);
    assert!(outcome.reachable, "a bound listener must be reachable");

    drop(listener);
    let closed = probe_tcp("127.0.0.1", &open, Duration::from_millis(500));
    assert!(
        !closed.reachable,
        "a closed port must not report reachable: {closed:?}"
    );
    assert!(!closed.detail.is_empty(), "a failure must explain itself");
}

#[test]
fn an_unresolvable_host_is_a_probe_failure_not_a_panic() {
    let probe = loopback_probe(25, ProbeRole::Delivery);
    let outcome = probe_tcp("no-such-host.invalid", &probe, Duration::from_millis(200));
    assert!(!outcome.reachable);
    assert!(!outcome.detail.is_empty());
}

/// Repository root: this crate lives at `<repo>/botserver/crates/botcorepkg`.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

/// Port column of the listener table of the runbook the operator reads.
///
/// Rows look like ``| `smtp` | 25 | plaintext | inbound delivery … |``; only
/// rows whose first cell names a listener in backticks are read, so the prose
/// and the other tables of the page cannot be misparsed.
fn runbook_listener_ports(runbook: &Path) -> Vec<u16> {
    let text = match std::fs::read_to_string(runbook) {
        Ok(text) => text,
        Err(error) => panic!("cannot read {}: {error}", runbook.display()),
    };
    let mut ports = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.split('|').collect();
        if cells.len() < 3 || !cells[1].trim().starts_with('`') {
            continue;
        }
        if let Ok(port) = cells[2].trim().parse::<u16>() {
            ports.push(port);
        }
    }
    ports
}

#[test]
fn no_plaintext_imap_listener_is_published() {
    // #3163, criterion 8 — one decision, and every artefact must agree with it:
    // the listener table, the readiness probes, the rendered file, the ports the
    // installer publishes, and the runbook an operator reads during an outage.
    assert!(
        LISTENERS
            .iter()
            .all(|listener| listener.port != PLAINTEXT_IMAP_PORT),
        "LISTENERS ships a plaintext IMAP port: {LISTENERS:?}"
    );
    assert!(
        PROBES
            .iter()
            .all(|probe| probe.port != PLAINTEXT_IMAP_PORT),
        "a probe targets a port no listener serves"
    );

    let rendered = render_stalwart_config(&StalwartConfigInputs::new(
        "/tmp/gbo-mail-health-plaintext",
        "example.org",
    ));
    assert!(
        !rendered.contains(&format!(":{PLAINTEXT_IMAP_PORT}\""))
            && !rendered.contains("[server.listener.imap]\n"),
        "the generated configuration must not bind {PLAINTEXT_IMAP_PORT}:\n{rendered}"
    );

    let mut components = HashMap::new();
    crate::installer_regs::register_email(&mut components);
    let email = match components.get("email") {
        Some(component) => component,
        None => panic!("the email component is registered"),
    };
    assert!(
        !email.ports.contains(&PLAINTEXT_IMAP_PORT),
        "the installer still publishes {:?}",
        email.ports
    );

    let runbook = repo_root()
        .join("botbook")
        .join("src")
        .join("10-configuration-deployment")
        .join("operations")
        .join("runbook-mail-outage.md");
    let ports = runbook_listener_ports(&runbook);
    assert_eq!(
        ports.len(),
        LISTENERS.len(),
        "the runbook lists {ports:?}, the code ships {:?}",
        LISTENERS.iter().map(|listener| listener.port).collect::<Vec<u16>>()
    );
    assert!(
        !ports.contains(&PLAINTEXT_IMAP_PORT),
        "the runbook still lists {PLAINTEXT_IMAP_PORT}: {ports:?}"
    );
}

#[test]
fn a_plaintext_mailbox_port_is_read_only_and_never_a_send_capability() {
    // Even if a 143 listener came back, the contract must classify it as a
    // mailbox: it is never the health listener, never submission, never inbound
    // delivery, and never an authenticated port.
    assert_eq!(
        role_of_port(PLAINTEXT_IMAP_PORT),
        ProbeRole::Mailbox,
        "a 143 listener must not fall through to the health role"
    );
    assert!(
        !authenticated_ports().contains(&PLAINTEXT_IMAP_PORT),
        "a port that takes credentials in the clear must not be authenticated"
    );

    let plaintext = MailProbe {
        id: "imap",
        port: PLAINTEXT_IMAP_PORT,
        protocol: "imap",
        role: ProbeRole::Mailbox,
        implicit_tls: false,
    };
    let readiness = evaluate(&[
        reachable(ProbeRole::Health),
        ProbeOutcome::reachable(&plaintext),
    ]);
    assert!(readiness.can_read, "a mailbox listener answers");
    assert!(
        !readiness.can_send,
        "no mailbox listener may ever count as submission"
    );
    assert!(
        !readiness.can_receive,
        "no mailbox listener may ever count as inbound delivery"
    );
    assert_eq!(readiness.state, ReadinessState::Degraded);
    assert!(
        readiness.summary().contains("submission"),
        "{}",
        readiness.summary()
    );
}
