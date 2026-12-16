
use botlib::http_client::BotServerClient;
use std::sync::Arc;

/// Canonical loopback backend for local development.
const DEFAULT_BACKEND_URL: &str = "http://127.0.0.1:8080";

/// Resolve the configured BotServer origin for the UI proxy.
///
/// `BOTSERVER_URL` is deployment configuration: keep a non-loopback target
/// untouched. When the target is loopback, canonicalize aliases (`localhost`,
/// `0.0.0.0`, `::1`, `::`) to `127.0.0.1` so the proxy never resolves
/// `localhost` to an IPv6 socket while BotServer listens on IPv4 only.
fn normalize_backend_url(raw: Option<String>) -> Option<String> {
    let trimmed = raw?.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return None;
    }
    let mut parsed = url::Url::parse(&trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    if matches!(host, "localhost" | "0.0.0.0" | "::1" | "::" | "[::1]" | "[::]") {
        parsed.set_host(Some("127.0.0.1")).ok()?;
    }
    Some(parsed.to_string().trim_end_matches('/').to_string())
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub client: Arc<BotServerClient>,
}

impl AppState {
    #[must_use]
    pub fn new() -> Self {
        let url = normalize_backend_url(std::env::var("BOTSERVER_URL").ok())
            .unwrap_or_else(|| DEFAULT_BACKEND_URL.to_string());
        Self {
            client: Arc::new(BotServerClient::new(Some(url))),
        }
    }

    pub async fn health_check(&self) -> bool {
        self.client.health_check().await
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_aliases_are_canonicalized_to_ipv4_loopback() {
        for raw in [
            "http://localhost:5901",
            "http://localhost:5901/",
            "http://0.0.0.0:5901",
            "http://[::1]:5901",
            "http://[::]:5901",
        ] {
            assert_eq!(
                normalize_backend_url(Some(raw.to_string())).as_deref(),
                Some("http://127.0.0.1:5901"),
                "{raw}"
            );
        }
    }

    #[test]
    fn deployed_backend_url_is_preserved() {
        assert_eq!(
            normalize_backend_url(Some(" https://api.example.org:8443/ ".to_string())).as_deref(),
            Some("https://api.example.org:8443")
        );
    }

    #[test]
    fn empty_or_invalid_backend_url_falls_back_to_default() {
        assert_eq!(normalize_backend_url(None), None);
        assert_eq!(normalize_backend_url(Some("   ".to_string())), None);
        assert_eq!(
            normalize_backend_url(Some("ftp://localhost:5901".to_string())),
            None
        );
        assert_eq!(DEFAULT_BACKEND_URL, "http://127.0.0.1:8080");
    }
}
