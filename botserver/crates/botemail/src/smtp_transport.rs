//! One SMTP transport builder for the composer and the spool drain (#3298).
//!
//! `POST /api/email/send` and the periodic drain must submit over the *same*
//! connection settings, otherwise a queued message would be retried against a
//! relay the first attempt never used. The builder lives here so both call
//! sites share it: the choice of implicit TLS (`465`) versus STARTTLS (587 and
//! everything else), the port and the authentication mechanism.

use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::SmtpTransport;

use crate::delivery::{DeliveryFailure, MailTransport, OutboundEnvelope, SmtpSubmitter};

/// Implicit-TLS submission port (SMTPS).
const IMPLICIT_TLS_PORT: i32 = 465;

/// The submission port when the account row does not carry a usable one.
const SUBMISSION_PORT: u16 = 587;

/// Build the SMTP client of one mail account.
///
/// `SmtpTransport::relay` is implicit TLS and `starttls_relay` upgrades a
/// plaintext socket: pointing the first at a `587` listener makes rustls speak
/// TLS to a plaintext port and fails with "corrupt message of type
/// InvalidContentType". `Err` carries the builder's own message, never a
/// credential.
pub fn build(
    server: &str,
    port: i32,
    credentials: Credentials,
    oauth2: bool,
) -> Result<SmtpTransport, String> {
    let builder = if port == IMPLICIT_TLS_PORT {
        SmtpTransport::relay(server)
    } else {
        SmtpTransport::starttls_relay(server)
    }
    .map_err(|error| format!("SMTP transport for {server}:{port} rejected: {error}"))?;

    let mut transport = builder
        .port(u16::try_from(port).unwrap_or(SUBMISSION_PORT))
        .credentials(credentials);
    if oauth2 {
        // Microsoft 365, Outlook.com and Gmail carry a bearer token; the
        // mechanism must be declared or the server rejects the AUTH.
        transport = transport.authentication(vec![Mechanism::Xoauth2]);
    }
    Ok(transport.build())
}

/// An SMTP client that owns its transport, so the spool drain can hand one out
/// per queued message.
pub struct AccountMailer {
    transport: SmtpTransport,
}

impl AccountMailer {
    /// Wrap a built transport.
    #[must_use]
    pub fn new(transport: SmtpTransport) -> Self {
        Self { transport }
    }
}

impl MailTransport for AccountMailer {
    fn submit(&self, envelope: &OutboundEnvelope, raw: &[u8]) -> Result<(), DeliveryFailure> {
        SmtpSubmitter(&self.transport).submit(envelope, raw)
    }
}
