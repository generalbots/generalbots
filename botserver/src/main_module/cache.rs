//! cache - extracted from bootstrap.rs

use botcoresecrets::mtls::runtime::secure_cache_url;
use botcoresecrets::mtls::status::init as mtls_init;
use log::{info, warn};
use std::sync::Arc;

pub async fn init_redis() -> Option<Arc<redis::Client>> {
    use crate::core::secrets::{SecretPaths, SecretsManager};

    // Try environment variables first
    let env_url = match std::env::var("CACHE_URL")
        .or_else(|_| std::env::var("REDIS_URL"))
        .or_else(|_| std::env::var("VALKEY_URL"))
    {
        Ok(v) => Some(v),
        Err(e) => {
            log::debug!("cache URL env lookup failed: {e}");
            None
        }
    };

    if uses_built_in_cache() {
        if env_url.is_none() {
            // This edition has no cache service. When the built-in cache
            // cannot start, the server runs without a cache: falling through
            // would connect to whatever answers on the old service's port
            // (a leftover from an earlier version, or someone else's Redis).
            return start_built_in_cache().await;
        }
        info!("Cache: an external cache URL is set in the environment; the built-in cache is not used");
    }

    // Check for Redis database number for namespace isolation
    let redis_db = std::env::var("REDIS_DB")
        .ok()
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0);

    // Build candidate URLs: try env first, then Vault with password if available
    let mut urls: Vec<String> = Vec::new();
    if let Some(url) = env_url.clone() {
        let url = if redis_db > 0 {
            let base = url.trim_end_matches('/');
            format!("{base}/{redis_db}")
        } else {
            url
        };
        urls.push(url);
    }
    if let Ok(secrets) = SecretsManager::get() {
        if let Ok(data) = secrets.get_secret(SecretPaths::CACHE).await {
            let host = data.get("host").cloned().unwrap_or_else(|| "".into());
            let port = data
                .get("port")
                .and_then(|p| p.parse().ok())
                .unwrap_or(6379);
            if let Some(url_val) = data
                .get("url")
                .filter(|u| !u.is_empty() && u.contains("://"))
            {
                urls.push(url_val.clone());
                info!("Cache: using Vault URL with credentials");
            } else {
                if env_url.is_none() {
                    urls.push(format!("redis://{}:{}", host, port));
                }
                if let Some(pass) = data.get("password").filter(|p| !p.is_empty()) {
                    urls.push(format!("redis://:{}@{}:{}", pass, host, port));
                    info!("Cache: built URL with Vault password");
                }
            }
        } else if env_url.is_none() {
            urls.push(String::new());
        }
    } else if env_url.is_none() {
        urls.push("redis://localhost:6379".to_string());
    }

    // On Windows, `localhost` resolves to IPv6 `::1` on some configurations,
    // but Redis only listens on IPv4 `127.0.0.1`. Normalize before connecting.
    let mut urls: Vec<String> = urls.iter().map(String::as_str).map(ipv4_loopback).collect();

    // #2590 — with the mTLS opt-in active every candidate must be a `rediss`
    // URL; no plaintext fallback is kept. If the redis TLS feature is not
    // compiled in, the client fails closed instead of downgrading.
    match mtls_init() {
        Ok(config) => {
            for url in &mut urls {
                *url = secure_cache_url(url.as_str(), config);
            }
        }
        Err(error) => {
            warn!("[mtls] configuration unavailable for cache transport: {error}");
            return None;
        }
    }

    for u in &urls {
        let masked = u.split('@').next_back().unwrap_or(u);
        info!("Cache URL candidate: {}", masked);
    }
    info!(
        "Attempting to connect to cache, trying {} URL(s)",
        urls.len()
    );

    // #2562 — When nothing listens on the cache port (connection refused), no
    // amount of retrying will help: the process was never started. Probe the
    // port once before entering the retry loop so we fail in < 1 s instead of
    // burning 12 x (3 s connect + 5 s sleep) = ~100 s.
    let cache_port: u16 = urls
        .first()
        .and_then(|u| url::Url::parse(u).ok())
        .and_then(|u| u.port())
        .unwrap_or(6379);
    if !cache_port_open(cache_port) {
        warn!(
            "Cache port {} is not accepting connections (connection refused). \
             Cache functions will be disabled.",
            cache_port
        );
        return None;
    }

    let max_attempts = 6;
    let mut attempt = 0;
    let mut url_index = 0;

    loop {
        attempt += 1;
        let cache_url = urls[url_index % urls.len()].clone();

        let result =
            tokio::task::spawn_blocking(move || match redis::Client::open(cache_url.as_str()) {
                Ok(client) => {
                    let timeout = std::time::Duration::from_secs(3);
                    match client.get_connection_with_timeout(timeout) {
                        Ok(mut conn) => match redis::cmd("PING").query::<String>(&mut conn) {
                            Ok(response) if response == "PONG" => {
                                log::info!(
                                    "Cache initialized - Valkey connected via {}",
                                    cache_url.split('@').next_back().unwrap_or(&cache_url)
                                );
                                Ok(Some(Arc::new(client)))
                            }
                            Ok(response) => {
                                log::info!(
                                    "Cache initialized - Valkey connected via {} (PING: {})",
                                    cache_url.split('@').next_back().unwrap_or(&cache_url),
                                    response
                                );
                                Ok(Some(Arc::new(client)))
                            }
                            Err(e) => Err(format!("Cache PING failed: {}", e)),
                        },
                        Err(e) => Err(format!("Failed to establish cache connection: {}", e)),
                    }
                }
                Err(e) => Err(format!("Failed to create cache client: {}", e)),
            })
            .await;

        match result {
            Ok(Ok(Some(client))) => return Some(client),
            Ok(Ok(None)) => return None,
            Ok(Err(e)) => {
                if url_index + 1 < urls.len() {
                    url_index += 1;
                    info!("Trying next cache URL...");
                    continue;
                }
                if attempt < max_attempts {
                    info!(
                        "Cache connection attempt {}/{} failed: {}. Retrying in 3s...",
                        attempt, max_attempts, e
                    );
                    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
                    continue;
                } else {
                    warn!("Cache connection failed after {} attempts: {}. Cache functions will be disabled.", max_attempts, e);
                    return None;
                }
            }
            Err(e) => {
                if attempt < max_attempts {
                    info!("Cache connection attempt {}/{} failed with task error: {}. Retrying in 3s...", attempt, max_attempts, e);
                    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
                    continue;
                } else {
                    warn!("Cache connection failed after {} attempts with task error: {}. Cache functions will be disabled.", max_attempts, e);
                    return None;
                }
            }
        }
    }
}

/// Whether this build serves the cache from inside the server instead of an
/// external Redis/Valkey; CACHE_URL, REDIS_URL or VALKEY_URL still win.
///
/// On Windows the gbgov edition has no bundled cache binary at all (Redis was
/// removed from the payload), so the built-in cache is always used regardless
/// of the `services_off` key.
fn uses_built_in_cache() -> bool {
    cfg!(all(windows, feature = "gblite"))
}

async fn start_built_in_cache() -> Option<Arc<redis::Client>> {
    let url = match super::embedded_cache::start_process_cache() {
        Ok(url) => url,
        Err(e) => {
            warn!("Built-in cache could not start: {e}");
            return None;
        }
    };
    let checked = tokio::task::spawn_blocking(move || {
        let client = redis::Client::open(url.as_str())?;
        let mut conn = client.get_connection_with_timeout(std::time::Duration::from_secs(3))?;
        redis::cmd("PING").query::<String>(&mut conn)?;
        Ok::<_, redis::RedisError>(client)
    })
    .await;
    match checked {
        Ok(Ok(client)) => {
            info!("Cache initialized - built-in cache on the loopback interface");
            Some(Arc::new(client))
        }
        Ok(Err(e)) => {
            warn!("Built-in cache did not answer: {e}");
            None
        }
        Err(e) => {
            warn!("Built-in cache check failed: {e}");
            None
        }
    }
}

/// A plain `redis://localhost` URL pointed at `127.0.0.1`.
///
/// The cache binds the IPv4 loopback only (the probe below assumes it too),
/// while `localhost` resolves to `::1` first. Every new connection then waits
/// for the refused IPv6 attempt before falling back: about 2 s on Windows, paid
/// by each synchronous cache read in a chat turn.
fn ipv4_loopback(cache_url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(cache_url) else {
        return cache_url.to_string();
    };
    if parsed.scheme() != "redis" || parsed.host_str() != Some("localhost") {
        return cache_url.to_string();
    }
    if parsed.set_host(Some("127.0.0.1")).is_err() {
        return cache_url.to_string();
    }
    parsed.to_string()
}

/// Quick TCP probe — returns `true` when the port accepts a connection.
fn cache_port_open(port: u16) -> bool {
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(500)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{cache_port_open, ipv4_loopback};

    #[test]
    fn localhost_cache_urls_use_the_ipv4_loopback() {
        assert_eq!(
            ipv4_loopback("redis://localhost:6379"),
            "redis://127.0.0.1:6379"
        );
        assert_eq!(
            ipv4_loopback("redis://:secret@localhost:6379/2"),
            "redis://:secret@127.0.0.1:6379/2"
        );
    }

    #[test]
    fn other_cache_urls_are_left_alone() {
        assert_eq!(
            ipv4_loopback("rediss://localhost:6380"),
            "rediss://localhost:6380"
        );
        assert_eq!(
            ipv4_loopback("redis://cache.internal:6379"),
            "redis://cache.internal:6379"
        );
        assert_eq!(ipv4_loopback(""), "");
    }

    #[test]
    fn closed_port_returns_false() {
        // Port 1 is almost certainly not listening on loopback.
        assert!(!cache_port_open(1));
    }
}
