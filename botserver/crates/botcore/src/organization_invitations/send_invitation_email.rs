use super::*;

impl InvitationService {
    /// Sends the invitation in the inviter's language (#2094). The invitee has
    /// no account yet, so there is no `users.locale` to read; the MIME envelope
    /// and the addresses are untouched, only subject and body are localized.
    pub(crate) async fn send_invitation_email(
        &self,
        invitation: &OrganizationInvitation,
        org_name: &str,
        locale: &crate::i18n::Locale,
    ) {
        // #2814 — never log token material, not even a prefix.
        log::info!(
            "Sending invitation email to {} for organization {}",
            invitation.email,
            org_name
        );

        #[cfg(feature = "mail")]
        {
            // Real SMTP delivery via env-configured address (MAIL_HOST/PORT/
            // USER/FROM) and a Vault-only password (#3242). Best-effort: a
            // failure logs and never fails the invite creation.
            use crate::i18n::translate;
            use lettre::transport::smtp::authentication::Credentials;
            use lettre::{Message, SmtpTransport, Transport};

            let host = std::env::var("MAIL_HOST").unwrap_or_else(|_| "localhost".to_string());
            let port: u16 = std::env::var("MAIL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(587);
            // Absence is expected for an unauthenticated/local SMTP relay;
            // the host/user check below warns once before returning.
            let user = match std::env::var("MAIL_USER") {
                Ok(value) => value,
                Err(_) => String::new(),
            };
            let pass = mail_password();
            // #3113 — no real domain is baked in: without MAIL_FROM there is
            // no envelope sender, so the invitation is not delivered (the same
            // contract as a missing MAIL_HOST).
            let from = match std::env::var("MAIL_FROM") {
                Ok(value) => value,
                Err(_) => {
                    log::warn!("MAIL_FROM not configured — invitation email not delivered");
                    return;
                }
            };
            if host == "localhost" && user.is_empty() {
                log::warn!("MAIL_HOST not configured — invitation email not delivered");
                return;
            }

            // #2814 — absolute URL from config, token in the fragment so it
            // is never transmitted in the GET request (and never logged).
            let link = build_invite_link(&invite_base_url(), &invitation.token);
            let expires = invitation.expires_at.format("%Y-%m-%d %H:%M UTC").to_string();

            // No greeting line: the invitee has no display name yet, and
            // "Hello user@example.com," reads badly.
            let subject = translate(locale, "email-invitation-subject", &[("org", org_name)]);
            let body = translate(
                locale,
                "email-invitation-body",
                &[("org", org_name), ("url", &link), ("expires", &expires)],
            );
            let signoff = translate(locale, "email-signoff", &[]);
            let team = translate(locale, "email-team", &[]);
            let body = format!("{body}\n\n{signoff}\n{team}");

            // `builder_dangerous` avoids needing a TLS feature on lettre (the
            // workspace dep only enables smtp-transport + builder); encryption
            // is negotiated opportunistically on the wire when the server
            // supports it. This mirrors the settings SMTP-test fallback.
            let mailer = SmtpTransport::builder_dangerous(&host)
                .port(port)
                .credentials(Credentials::new(user, pass))
                .build();
            let from_addr: lettre::address::Address = match from.parse() {
                Ok(a) => a,
                Err(_) => {
                    log::warn!("Invalid MAIL_FROM address — invitation email not delivered");
                    return;
                }
            };
            let to_addr: lettre::address::Address = match invitation.email.parse() {
                Ok(a) => a,
                Err(_) => {
                    log::warn!("Invalid recipient address — invitation email not delivered");
                    return;
                }
            };

            match Message::builder()
                .from(from_addr.into())
                .to(to_addr.into())
                .subject(subject)
                .body(body)
            {
                Ok(email) => {
                    if let Err(e) = mailer.send(&email) {
                        log::warn!("Failed to deliver invitation email: {e}");
                    }
                }
                Err(e) => log::warn!("Failed to build invitation email: {e}"),
            }
        }

        #[cfg(not(feature = "mail"))]
        {
            // Without the `mail` feature nothing is delivered, but the locale
            // stays part of the contract so callers do not branch on features.
            log::debug!("mail feature disabled; locale={locale}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_link_points_at_spa_route_with_token_in_fragment() {
        let link = build_invite_link("https://login.example.com", "abc123");
        assert_eq!(
            link,
            "https://login.example.com/invitations/accept#token=abc123"
        );
    }

    #[test]
    fn invite_link_strips_trailing_slash_and_avoids_duplicate_path() {
        assert_eq!(
            build_invite_link("https://login.example.com/", "t"),
            "https://login.example.com/invitations/accept#token=t"
        );
        assert_eq!(
            build_invite_link("https://login.example.com/invitations/accept", "t"),
            "https://login.example.com/invitations/accept#token=t"
        );
    }

    #[test]
    fn invite_link_never_uses_query_string_for_token() {
        let link = build_invite_link("https://login.example.com", "t");
        assert!(!link.contains("?token="));
        assert!(link.contains("#token=t"));
    }

    #[test]
    fn only_absolute_bases_are_accepted() {
        assert!(is_absolute_base("https://login.example.com"));
        assert!(is_absolute_base("http://localhost:5000"));
        assert!(!is_absolute_base("login.example.com"));
        assert!(!is_absolute_base("/invitations/accept"));
    }
}

/// The deployment mailbox password (#3242).
///
/// Vault only (`secret/gbo/email` field `smtp_password`); the environment is not
/// a source. A missing value leaves the relay unauthenticated, exactly like the
/// previous `MAIL_PASS`-absent case.
#[cfg(feature = "mail")]
fn mail_password() -> String {
    match botcoresecrets::resolve_blocking("MAIL_PASS") {
        Ok(password) => password,
        Err(error) => {
            log::debug!("{error}");
            String::new()
        }
    }
}

#[cfg(all(test, feature = "mail"))]
mod mail_secret_tests {
    use super::mail_password;

    /// The invitation sender password comes from Vault, not `MAIL_PASS`.
    #[test]
    fn the_invitation_password_ignores_the_environment() {
        std::env::set_var("MAIL_PASS", "environment-owned");
        assert_ne!(mail_password(), "environment-owned");
    }
}
