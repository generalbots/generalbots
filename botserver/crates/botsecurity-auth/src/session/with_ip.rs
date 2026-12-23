use super::*;

impl Session {
    pub fn new(user_id: Uuid, config: &SessionConfig) -> Self {
        let now = Utc::now();
        // Invalid timeouts expire immediately, without overflowing chrono.
        let expires_at = Duration::try_minutes(config.idle_timeout_minutes)
            .and_then(|duration| now.checked_add_signed(duration))
            .unwrap_or(now);
        let absolute_expires_at = Duration::try_hours(config.absolute_timeout_hours)
            .and_then(|duration| now.checked_add_signed(duration))
            .unwrap_or(now);

        Self {
            id: generate_session_id(config.session_id_length),
            user_id,
            status: SessionStatus::Active,
            created_at: now,
            last_accessed_at: now,
            expires_at,
            absolute_expires_at,
            ip_address: None,
            device_info: None,
            remember_me: false,
            metadata: HashMap::new(),
        }
    }

    pub fn with_ip(mut self, ip: String) -> Self {
        self.ip_address = Some(ip);
        self
    }

    pub fn with_device(mut self, device: DeviceInfo) -> Self {
        self.device_info = Some(device);
        self
    }

    pub fn with_remember_me(mut self, remember: bool) -> Self {
        self.remember_me = remember;
        if remember && self.is_valid() {
            self.absolute_expires_at = self.created_at + Duration::days(30);
        }
        self
    }

    pub fn with_metadata(mut self, key: String, value: String) -> Self {
        self.metadata.insert(key, value);
        self
    }

    pub fn is_valid(&self) -> bool {
        self.status == SessionStatus::Active && !self.is_expired()
    }

    /// Validate an update against the current stored record. A terminal
    /// transition may supersede a concurrent touch, never the reverse.
    pub(crate) fn check_update(&self, next: &Self) -> Result<()> {
        if self.id != next.id
            || self.user_id != next.user_id
            || self.created_at != next.created_at
            || next.absolute_expires_at > self.absolute_expires_at
        {
            return Err(anyhow!("Session identity or lifetime changed"));
        }
        if next.status == SessionStatus::Active
            && (!self.is_valid()
                || !next.is_valid()
                || next.last_accessed_at < self.last_accessed_at)
        {
            return Err(anyhow!("Session is no longer current"));
        }
        Ok(())
    }

    pub(crate) fn can_replace_with(&self, next: &Self) -> bool {
        self.is_valid()
            && next.is_valid()
            && !next.id.is_empty()
            && self.id != next.id
            && self.user_id == next.user_id
            && next.absolute_expires_at <= self.absolute_expires_at
    }

    pub fn is_expired(&self) -> bool {
        self.is_expired_at(Utc::now())
    }

    pub(super) fn is_expired_at(&self, now: DateTime<Utc>) -> bool {
        now >= self.expires_at || now >= self.absolute_expires_at
    }

    pub fn touch(&mut self, idle_timeout_minutes: i64) {
        let now = Utc::now();
        if self.status != SessionStatus::Active || self.is_expired_at(now) {
            return;
        }
        self.last_accessed_at = now;
        self.expires_at = Duration::try_minutes(idle_timeout_minutes)
            .and_then(|duration| now.checked_add_signed(duration))
            .unwrap_or(now)
            .min(self.absolute_expires_at);
    }

    pub fn revoke(&mut self) {
        self.status = SessionStatus::Revoked;
    }

    pub fn invalidate(&mut self) {
        self.status = SessionStatus::Invalidated;
    }

    pub fn time_until_expiry(&self) -> Duration {
        self.expires_at.min(self.absolute_expires_at) - Utc::now()
    }
}
