//! Pure decision logic for the Zitadel password check.
//!
//! Splitting it out of `login.rs` keeps the handler within the file-size limit
//! and makes the fallback rules testable without a running directory service.

/// Outcome of one Zitadel `POST /v2/sessions` password check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionCheck {
    Verified,
    /// 404: the login name does not exist — a lookup miss, safe to retry.
    UserNotFound,
    /// 400/401/403: the directory checked the password and rejected it.
    RejectedCredentials,
    /// Timeout, refused connection or 5xx: no credential decision was made.
    DirectoryUnreachable,
}

impl SessionCheck {
    pub(crate) fn from_status(status: u16) -> Self {
        match status {
            200..=299 => Self::Verified,
            404 => Self::UserNotFound,
            500..=599 => Self::DirectoryUnreachable,
            _ => Self::RejectedCredentials,
        }
    }
}

/// Only a 404 may retry with the bare username. `rodriguez` and
/// `rodriguez@domain` can be different accounts, and retrying after a
/// definitive rejection turned a fast "wrong password" into a >15 s timeout
/// that the handler then reported as a directory outage.
pub(crate) fn allows_username_fallback(outcome: SessionCheck) -> bool {
    outcome == SessionCheck::UserNotFound
}

/// Final result of the directory password check, independent of HTTP details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginVerification {
    Verified,
    InvalidCredentials,
    DirectoryUnavailable,
}

/// Collapse the full-email attempt (and the optional username fallback) into
/// the response the handler must produce. The fallback is only consulted when
/// the email attempt was a 404; a credentials rejection is terminal and can
/// never be reported as an outage.
pub(crate) fn resolve_login_verification(
    email_attempt: SessionCheck,
    username_attempt: Option<SessionCheck>,
) -> LoginVerification {
    let decisive = if allows_username_fallback(email_attempt) {
        username_attempt.unwrap_or(SessionCheck::UserNotFound)
    } else {
        email_attempt
    };
    match decisive {
        SessionCheck::Verified => LoginVerification::Verified,
        SessionCheck::UserNotFound | SessionCheck::RejectedCredentials => {
            LoginVerification::InvalidCredentials
        }
        SessionCheck::DirectoryUnreachable => LoginVerification::DirectoryUnavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_400_stops_without_username_fallback() {
        let email = SessionCheck::from_status(400);
        assert!(!allows_username_fallback(email));
        // Even if the bare username would match another account, it must not
        // be consulted after a definitive rejection.
        assert_eq!(
            resolve_login_verification(email, Some(SessionCheck::Verified)),
            LoginVerification::InvalidCredentials,
        );
    }

    #[test]
    fn definitive_4xx_statuses_are_rejections() {
        for status in [400, 401, 403] {
            assert_eq!(
                SessionCheck::from_status(status),
                SessionCheck::RejectedCredentials,
            );
            assert!(!allows_username_fallback(SessionCheck::from_status(status)));
        }
    }

    #[test]
    fn email_404_falls_back_to_username() {
        let email = SessionCheck::from_status(404);
        assert!(allows_username_fallback(email));
        assert_eq!(
            resolve_login_verification(email, Some(SessionCheck::Verified)),
            LoginVerification::Verified,
        );
    }

    #[test]
    fn both_attempts_404_is_invalid_credentials() {
        assert_eq!(
            resolve_login_verification(
                SessionCheck::UserNotFound,
                Some(SessionCheck::UserNotFound)
            ),
            LoginVerification::InvalidCredentials,
        );
    }

    #[test]
    fn transport_error_is_directory_unavailable() {
        assert_eq!(
            resolve_login_verification(SessionCheck::DirectoryUnreachable, None),
            LoginVerification::DirectoryUnavailable,
        );
    }

    #[test]
    fn rejection_is_never_masked_as_an_outage() {
        // Email rejection followed by a transport failure must still be
        // reported as invalid credentials: the directory already decided.
        assert_eq!(
            resolve_login_verification(
                SessionCheck::RejectedCredentials,
                Some(SessionCheck::DirectoryUnreachable)
            ),
            LoginVerification::InvalidCredentials,
        );
        // Email 404 then a username rejection is also a credential decision.
        assert_eq!(
            resolve_login_verification(
                SessionCheck::UserNotFound,
                Some(SessionCheck::RejectedCredentials)
            ),
            LoginVerification::InvalidCredentials,
        );
    }
}
