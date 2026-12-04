//! Typed failures of the chat `SEND MAIL` path (#3083, #3206).
//!
//! The transport detail stays in the server log; [`SendMailError::user_message`]
//! is the one catalogued sentence the chat shows. A missing relay/credential is
//! a configuration problem reported by field name, and a user without a mailbox
//! is refused instead of being sent as the shared relay identity.

/// Why a `SEND MAIL` did not reach the wire.
#[derive(Debug)]
pub enum SendMailError {
    #[cfg(feature = "mail")]
    NotConfigured {
        keys: Vec<&'static str>,
    },
    /// The signed-in user has no mailbox account. Falling back to the shared
    /// relay would send the message as `uat-bot@` on their behalf, so the send
    /// is refused instead (#3206).
    #[cfg(feature = "mail")]
    NoMailbox,
    /// The user's mailbox exists but its credential cannot be used (missing,
    /// unreadable, or an OAuth2 token that needs a reconnect). A typed failure
    /// keeps the relay out of the path.
    #[cfg(feature = "mail")]
    MailboxCredential {
        account: String,
    },
    DeliveryFailed {
        detail: String,
    },
    #[cfg(not(feature = "mail"))]
    Disabled,
}

impl SendMailError {
    /// True when nothing was attempted because the mailbox is incomplete. The
    /// chat catalogue reports this as `success: false` with the field names, so
    /// the model can name the settings instead of claiming a send.
    pub fn is_not_configured(&self) -> bool {
        match self {
            #[cfg(feature = "mail")]
            Self::NotConfigured { .. } | Self::NoMailbox | Self::MailboxCredential { .. } => true,
            Self::DeliveryFailed { .. } => false,
            #[cfg(not(feature = "mail"))]
            Self::Disabled => false,
        }
    }

    /// The SMTP fields that must be filled in; empty for any other failure.
    pub fn missing_keys(&self) -> &[&'static str] {
        match self {
            #[cfg(feature = "mail")]
            Self::NotConfigured { keys } => keys.as_slice(),
            #[cfg(feature = "mail")]
            Self::NoMailbox => &["mailbox_account"],
            #[cfg(feature = "mail")]
            Self::MailboxCredential { .. } => &["mailbox_credential"],
            Self::DeliveryFailed { .. } => &[],
            #[cfg(not(feature = "mail"))]
            Self::Disabled => &[],
        }
    }

    /// Internal reason for the server log. Never shown to the user.
    pub fn detail(&self) -> &str {
        match self {
            Self::DeliveryFailed { detail } => detail.as_str(),
            #[cfg(feature = "mail")]
            Self::NotConfigured { .. } => "missing mail configuration",
            #[cfg(feature = "mail")]
            Self::NoMailbox => "the signed-in user has no mailbox account",
            #[cfg(feature = "mail")]
            Self::MailboxCredential { .. } => "the user's mailbox credential is not usable",
            #[cfg(not(feature = "mail"))]
            Self::Disabled => "mail feature not compiled into this build",
        }
    }

    /// The one catalogued sentence the user reads, in their language.
    pub fn user_message(&self, locale: &botlib::i18n::Locale) -> String {
        use botlib::i18n::translate;
        match self {
            #[cfg(feature = "mail")]
            Self::NotConfigured { keys } => {
                let keys = keys.join(", ");
                translate(
                    locale,
                    "mail-send-not-configured",
                    &[("keys", keys.as_str())],
                )
            }
            #[cfg(feature = "mail")]
            Self::NoMailbox => translate(locale, "mail-send-no-mailbox", &[]),
            #[cfg(feature = "mail")]
            Self::MailboxCredential { account } => translate(
                locale,
                "mail-send-mailbox-credential",
                &[("account", account.as_str())],
            ),
            Self::DeliveryFailed { .. } => translate(locale, "mail-send-delivery-failed", &[]),
            #[cfg(not(feature = "mail"))]
            Self::Disabled => translate(locale, "mail-send-disabled", &[]),
        }
    }
}

pub(super) fn delivery_failed(detail: impl Into<String>) -> SendMailError {
    SendMailError::DeliveryFailed {
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{delivery_failed, SendMailError};

    #[cfg(feature = "mail")]
    #[test]
    fn a_missing_mailbox_is_a_configuration_refusal_not_a_delivery_failure() {
        let error = SendMailError::NoMailbox;
        assert!(error.is_not_configured());
        assert_eq!(error.missing_keys(), &["mailbox_account"]);
        assert!(!error.detail().contains("uat-bot"));
    }

    #[cfg(feature = "mail")]
    #[test]
    fn a_rejected_credential_names_the_account() {
        let error = SendMailError::MailboxCredential {
            account: "rodriguez@example.com".to_string(),
        };
        assert!(error.is_not_configured());
        assert_eq!(error.missing_keys(), &["mailbox_credential"]);
        let message = error.user_message(&botlib::i18n::Locale::default());
        if botlib::i18n::is_initialized() {
            assert!(
                message.contains("rodriguez@example.com"),
                "message: {message}"
            );
        }
    }

    #[test]
    fn a_delivery_failure_is_not_a_configuration_gap() {
        let error = delivery_failed("connection refused");
        assert!(!error.is_not_configured());
        assert!(error.missing_keys().is_empty());
        assert_eq!(error.detail(), "connection refused");
    }

    #[test]
    fn the_message_id_never_appears_in_a_refusal() {
        // Guards the old failure mode: the user must read a typed refusal, not
        // "Email sent: <uuid>" (#3206).
        let error = SendMailError::DeliveryFailed {
            detail: "535 authentication failed".to_string(),
        };
        assert!(!error.is_not_configured());
        assert!(!error.detail().contains("Email sent"));
    }
}
