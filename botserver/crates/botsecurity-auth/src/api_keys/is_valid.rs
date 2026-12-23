use super::*;

/// Wildcards apply to DNS labels only. Keep bare hosts for existing service
/// clients and require an exact port match when either side includes one.
fn matches_subdomain(origin: &str, suffix: &str) -> bool {
    let authority = match origin.split_once("://") {
        Some((scheme, host))
            if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") =>
        {
            host
        }
        Some(_) => return false,
        None => origin,
    };
    let (host, port) = authority
        .split_once(':')
        .map_or((authority, None), |(h, p)| (h, Some(p)));
    let (domain, required_port) = suffix
        .split_once(':')
        .map_or((suffix, None), |(h, p)| (h, Some(p)));
    if port != required_port
        || port.is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().is_err())
        || host.len() > 253
    {
        return false;
    }
    if !host.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) {
        return false;
    }
    host.to_ascii_lowercase()
        .ends_with(&format!(".{}", domain.to_ascii_lowercase()))
}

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
                } else if let Some(domain) = allowed.strip_prefix("*.") {
                    matches_subdomain(origin, domain)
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

#[cfg(test)]
mod tests {
    use super::matches_subdomain;

    #[test]
    fn origin_wildcards_apply_only_to_complete_dns_subdomains() {
        for origin in [
            "api.example.com",
            "https://A.b.example.com",
            "http://a.example.com",
        ] {
            assert!(matches_subdomain(origin, "example.com"));
        }
        for origin in [
            "example.com",
            ".example.com",
            "notexample.com",
            "a..example.com",
            "https://other.test/path.example.com",
            "https://other.test?next=.example.com",
            "https://other.test#x.example.com",
            "https://user@a.example.com",
            "file://a.example.com",
            "https://a.example.com:8443",
        ] {
            assert!(!matches_subdomain(origin, "example.com"));
        }
        assert!(matches_subdomain(
            "https://a.example.com:8443",
            "example.com:8443"
        ));
        assert!(!matches_subdomain(
            "https://a.example.com",
            "example.com:8443"
        ));
        assert!(!matches_subdomain(
            "a.example.com:99999",
            "example.com:99999"
        ));
    }
}
