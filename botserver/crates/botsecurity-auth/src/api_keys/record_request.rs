use super::*;

impl ApiKeyUsage {
    pub fn new(key_id: Uuid) -> Self {
        let now = Utc::now();
        Self {
            key_id,
            requests_this_minute: 0,
            requests_this_hour: 0,
            requests_this_day: 0,
            minute_reset_at: now + Duration::minutes(1),
            hour_reset_at: now + Duration::hours(1),
            day_reset_at: now + Duration::days(1),
            total_requests: 0,
            last_request_at: None,
        }
    }

    pub fn record_request(&mut self) {
        let now = Utc::now();

        if now >= self.minute_reset_at {
            self.requests_this_minute = 0;
            self.minute_reset_at = now + Duration::minutes(1);
        }
        if now >= self.hour_reset_at {
            self.requests_this_hour = 0;
            self.hour_reset_at = now + Duration::hours(1);
        }
        if now >= self.day_reset_at {
            self.requests_this_day = 0;
            self.day_reset_at = now + Duration::days(1);
        }

        self.requests_this_minute = self.requests_this_minute.saturating_add(1);
        self.requests_this_hour = self.requests_this_hour.saturating_add(1);
        self.requests_this_day = self.requests_this_day.saturating_add(1);
        self.total_requests = self.total_requests.saturating_add(1);
        self.last_request_at = Some(now);
    }

    fn blocking_until(
        &self,
        limits: &RateLimitConfig,
        now: DateTime<Utc>,
    ) -> Option<DateTime<Utc>> {
        [
            (
                self.requests_this_minute,
                limits.requests_per_minute,
                self.minute_reset_at,
            ),
            (
                self.requests_this_hour,
                limits.requests_per_hour,
                self.hour_reset_at,
            ),
            (
                self.requests_this_day,
                limits.requests_per_day,
                self.day_reset_at,
            ),
        ]
        .into_iter()
        .filter(|&(used, limit, reset)| used >= limit && now < reset)
        .map(|(_, _, reset)| reset)
        .max()
    }

    pub fn is_rate_limited(&self, limits: &RateLimitConfig) -> bool {
        limits.blocks_all_requests() || self.blocking_until(limits, Utc::now()).is_some()
    }

    /// Wait for every exhausted window to reopen. A zero quota has no finite
    /// retry time because it requires a policy change.
    pub fn time_until_reset(&self, limits: &RateLimitConfig) -> Option<Duration> {
        if limits.blocks_all_requests() {
            return None;
        }
        let now = Utc::now();
        self.blocking_until(limits, now).map(|end| end - now)
    }
}

impl RateLimitConfig {
    fn blocks_all_requests(&self) -> bool {
        self.requests_per_minute == 0 || self.requests_per_hour == 0 || self.requests_per_day == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_waits_for_all_exhausted_windows() {
        let limits = RateLimitConfig::default();
        let mut usage = ApiKeyUsage::new(Uuid::new_v4());
        let now = Utc::now();
        usage.requests_this_minute = limits.requests_per_minute;
        usage.requests_this_hour = limits.requests_per_hour;
        usage.requests_this_day = limits.requests_per_day;
        assert_eq!(usage.blocking_until(&limits, now), Some(usage.day_reset_at));
        usage.day_reset_at = now;
        assert_eq!(
            usage.blocking_until(&limits, now),
            Some(usage.hour_reset_at)
        );
        usage.hour_reset_at = now;
        assert_eq!(
            usage.blocking_until(&limits, now),
            Some(usage.minute_reset_at)
        );
        usage.minute_reset_at = now;
        assert!(!usage.is_rate_limited(&limits));
        assert!(usage.time_until_reset(&limits).is_none());
        usage.record_request();
        assert_eq!(usage.requests_this_minute, 1);
        assert_eq!(usage.requests_this_hour, 1);
        assert_eq!(usage.requests_this_day, 1);
    }

    #[test]
    fn expired_windows_cannot_reopen_a_zero_quota() {
        let mut usage = ApiKeyUsage::new(Uuid::new_v4());
        usage.minute_reset_at = Utc::now() - Duration::seconds(1);
        let limits = RateLimitConfig {
            requests_per_minute: 0,
            ..RateLimitConfig::default()
        };
        assert!(usage.is_rate_limited(&limits));
        assert!(usage.time_until_reset(&limits).is_none());
    }

    #[test]
    fn counters_saturate_without_wrapping() {
        let mut usage = ApiKeyUsage::new(Uuid::new_v4());
        usage.requests_this_minute = u32::MAX;
        usage.total_requests = u64::MAX;
        usage.record_request();
        assert_eq!(usage.requests_this_minute, u32::MAX);
        assert_eq!(usage.total_requests, u64::MAX);
    }
}
