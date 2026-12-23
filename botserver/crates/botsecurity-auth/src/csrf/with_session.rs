use super::*;

impl CsrfToken {
    pub(super) fn expiry(created: DateTime<Utc>, minutes: i64) -> DateTime<Utc> {
        Duration::try_minutes(minutes)
            .and_then(|ttl| created.checked_add_signed(ttl))
            .unwrap_or(created)
    }

    pub fn new(expiry_minutes: i64) -> Self {
        let token = generate_token();
        let now = Utc::now();

        Self {
            token,
            session_id: None,
            created_at: now,
            expires_at: Self::expiry(now, expiry_minutes),
        }
    }

    pub fn with_session(mut self, session_id: String) -> Self {
        self.session_id = Some(session_id);
        self
    }

    /// Stored synchronizer tokens must match their original session context
    /// in both directions. Signed double-submit tokens use a separate path.
    pub(crate) fn validate_for(&self, value: &str, session: Option<&str>) -> CsrfValidationResult {
        use botsecurity_core::constant_time::eq_str;

        if value.is_empty() || !eq_str(&self.token, value) {
            return CsrfValidationResult::Invalid;
        }
        if self.is_expired() {
            return CsrfValidationResult::Expired;
        }
        match (self.session_id.as_deref(), session) {
            (None, None) => CsrfValidationResult::Valid,
            (Some(stored), Some(given)) if !stored.is_empty() && eq_str(stored, given) => {
                CsrfValidationResult::Valid
            }
            _ => CsrfValidationResult::SessionMismatch,
        }
    }

    pub fn is_expired(&self) -> bool {
        Utc::now() >= self.expires_at
    }

    pub fn is_valid(&self) -> bool {
        !self.is_expired() && !self.token.is_empty()
    }
}
