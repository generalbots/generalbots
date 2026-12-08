//! Routing a spooled message back through the mailbox that produced it (#3298).
//!
//! [`drain_due`](super::drain_due) takes one transport for the whole pass, but
//! the spool is shared by every account in the stack: the message composed from
//! `ana@acme.com` cannot be submitted over `bruno@example.org`'s SMTP
//! credentials, and a relay that refuses one mailbox must not decide for the
//! other. [`TransportRouter`] chooses the transport per envelope, and
//! [`RoutedTransport`] is the single [`MailTransport`](super::MailTransport) a
//! pass needs — the per-account choice stays behind the trait the tests already
//! fake.
//!
//! The router is asked only for messages that are actually due, and a routing
//! refusal is classified like a submission refusal: `Transient` keeps the
//! message in the queue for the next window, `Permanent` (the account is gone,
//! its row is inactive) dead-letters it instead of retrying forever.

use super::{DeliveryFailure, MailTransport, OutboundEnvelope};

/// Chooses the transport that may submit one message.
///
/// `Err` means "no transport could be built", and the failure travels back to
/// [`deliver`](super::deliver) exactly as if the relay had answered it: a
/// transient cause (database unreachable, token expired) is retried, a
/// permanent one (the account no longer exists) is dead-lettered.
pub trait TransportRouter {
    /// The transport for `envelope`, borrowed from the router for this call.
    fn route(
        &self,
        envelope: &OutboundEnvelope,
    ) -> Result<Box<dyn MailTransport + '_>, DeliveryFailure>;
}

/// A [`MailTransport`] that asks a [`TransportRouter`] for each submission.
pub struct RoutedTransport<'a> {
    router: &'a dyn TransportRouter,
}

impl<'a> RoutedTransport<'a> {
    /// Wrap `router` so a spool pass can submit through it.
    #[must_use]
    pub fn new(router: &'a dyn TransportRouter) -> Self {
        Self { router }
    }
}

impl MailTransport for RoutedTransport<'_> {
    fn submit(&self, envelope: &OutboundEnvelope, raw: &[u8]) -> Result<(), DeliveryFailure> {
        self.router.route(envelope)?.submit(envelope, raw)
    }
}
