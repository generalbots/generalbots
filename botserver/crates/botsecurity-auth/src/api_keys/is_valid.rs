use super::*;

impl ApiKey {
    pub fn is_valid(&self) -> bool {
        self.is_valid_at(Utc::now())
    }

    pub(super) fn is_valid_at(&self, now: DateTime<Utc>) -> bool {
        if self.expires_at.is_some_and(|expiry| now >= expiry) {
            return false;
        }
        match self.status {
            ApiKeyStatus::Active => true,
            ApiKeyStatus::Rotating => self.rotation_deadline.is_some_and(|end| now < end),
            ApiKeyStatus::Expired | ApiKeyStatus::Revoked => false,
        }
    }

    pub fn has_scope(&self, scope: &ApiKeyScope) -> bool {
        if self.scopes.contains(&ApiKeyScope::Admin) {
            return true;
        }

        for s in &self.scopes {
            if s.includes(scope) {
                return true;
            }
        }

        false
    }

    pub fn has_any_scope(&self, scopes: &[ApiKeyScope]) -> bool {
        scopes.iter().any(|s| self.has_scope(s))
    }

    pub fn has_all_scopes(&self, scopes: &[ApiKeyScope]) -> bool {
        scopes.iter().all(|s| self.has_scope(s))
    }

    pub fn is_ip_allowed(&self, ip: &str) -> bool {
        match &self.allowed_ips {
            Some(ips) if !ips.is_empty() => ips.iter().any(|allowed| {
                if allowed.contains('/') {
                    matches_cidr(ip, allowed)
                } else {
                    allowed == ip && ip.parse::<std::net::IpAddr>().is_ok()
                }
            }),
            _ => true,
        }
    }

    pub fn is_origin_allowed(&self, origin: &str) -> bool {
        match &self.allowed_origins {
            Some(origins) if !origins.is_empty() => origins.iter().any(|allowed| {
                if allowed == "*" {
                    true
                } else if allowed.starts_with("*.") {
                    let suffix = allowed.strip_prefix("*").unwrap_or(allowed);
                    origin.ends_with(suffix)
                } else {
                    allowed == origin
                }
            }),
            _ => true,
        }
    }

    pub fn time_until_expiry(&self) -> Option<Duration> {
        self.expires_at.map(|e| e - Utc::now())
    }

    pub fn is_expiring_soon(&self, days: i64) -> bool {
        if let Some(remaining) = self.time_until_expiry() {
            Duration::try_days(days).map_or(days > 0, |window| remaining < window)
        } else {
            false
        }
    }
}
