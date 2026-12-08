//! Offline HTTPS fixture for the Vault health probe (#3297).
//!
//! Production reported `vault: unreachable` on a Vault that answered
//! `200 {"initialized":true,"sealed":false}` to `curl -k` in 27 ms from the
//! same container, while every request to that process waited 5–13 s behind a
//! busy worker pool. A test over the classifier cannot see that failure: it
//! lives between `probe_client()` and the TLS handshake. These tests start a
//! throwaway TLS listener with a self-signed certificate on loopback and run
//! the real `probe()` against it, so "healthy listener, `error sending
//! request`" reproduces without network access or a Vault binary.

use super::{probe, VaultState};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Environment variables are process-global; the fixture tests set them, so
/// they must not run at the same time as each other. The lock is async because
/// each test holds it across `probe()`.
static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const HEALTHY_BODY: &str = r#"{"initialized":true,"sealed":false,"standby":false}"#;
const SEALED_BODY: &str = r#"{"initialized":true,"sealed":true,"standby":false}"#;

/// A loopback HTTPS listener that answers HTTP requests with `body` after
/// `delay`. The delay is what makes a probe budget expire on a healthy store.
struct HttpsFixture {
    addr: String,
}

impl HttpsFixture {
    async fn start(
        status_line: &'static str,
        body: &'static str,
        delay: Duration,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let _ = rustls::crypto::ring::default_provider().install_default();

        let key = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()])?;
        let certificate = key.cert.der().clone();
        let private_key = rustls::pki_types::PrivateKeyDer::Pkcs8(
            rustls::pki_types::PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()),
        );

        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![certificate], private_key)?;
        let acceptor = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(config));

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = format!("https://{}", listener.local_addr()?);

        tokio::spawn(async move {
            // Bounded: the client may reconnect once; never loop forever.
            for _ in 0..4 {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let Ok(mut tls) = acceptor.accept(stream).await else {
                    continue;
                };
                let mut request = [0u8; 2048];
                let _ = tls.read(&mut request).await;
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let response = format!(
                    "{status_line}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(response.as_bytes()).await;
                let _ = tls.shutdown().await;
            }
        });

        Ok(Self { addr })
    }
}

/// Points the probe at the fixture. `VAULT_CACERT` must not leak in from the
/// caller's environment: the fixture certificate is unknown to any CA bundle.
fn point_probe_at(addr: &str, skip_verify: bool) {
    std::env::set_var("VAULT_ADDR", addr);
    if skip_verify {
        std::env::set_var("VAULT_SKIP_VERIFY", "true");
    } else {
        std::env::remove_var("VAULT_SKIP_VERIFY");
    }
    std::env::remove_var("VAULT_CACERT");
}

fn restore() {
    std::env::remove_var("VAULT_ADDR");
    std::env::remove_var("VAULT_SKIP_VERIFY");
    std::env::remove_var("VAULT_CACERT");
}

#[tokio::test]
async fn a_self_signed_vault_is_read_not_reported_unreachable() -> TestResult {
    let _guard = ENV_LOCK.lock().await;
    let fixture = HttpsFixture::start("HTTP/1.1 200 OK", HEALTHY_BODY, Duration::ZERO).await?;
    point_probe_at(&fixture.addr, true);

    let health = probe(Duration::from_secs(3)).await;
    restore();

    assert_eq!(
        health.state,
        VaultState::Ok,
        "probe of a healthy self-signed Vault returned {}",
        health.state.as_str()
    );
    assert_eq!(health.status_code, Some(200));
    assert!(health.initialized);
    assert!(!health.sealed);
    Ok(())
}

#[tokio::test]
async fn a_sealed_self_signed_vault_is_reported_as_sealed() -> TestResult {
    let _guard = ENV_LOCK.lock().await;
    let fixture = HttpsFixture::start(
        "HTTP/1.1 503 Service Unavailable",
        SEALED_BODY,
        Duration::ZERO,
    )
    .await?;
    point_probe_at(&fixture.addr, true);

    let health = probe(Duration::from_secs(3)).await;
    restore();

    assert_eq!(
        health.state,
        VaultState::Sealed,
        "got {}",
        health.state.as_str()
    );
    assert_eq!(health.status_code, Some(503));
    Ok(())
}

/// The production failure, reproduced deterministically: the store is healthy,
/// the answer is slower than the probe's budget, and a timed-out probe must not
/// claim the store is unreachable.
#[tokio::test]
async fn an_answer_slower_than_the_budget_is_probe_unavailable() -> TestResult {
    let _guard = ENV_LOCK.lock().await;
    let fixture =
        HttpsFixture::start("HTTP/1.1 200 OK", HEALTHY_BODY, Duration::from_millis(400)).await?;
    point_probe_at(&fixture.addr, true);

    let health = probe(Duration::from_millis(80)).await;
    restore();

    assert_eq!(
        health.state,
        VaultState::ProbeUnavailable,
        "a probe whose own budget expired claimed {}",
        health.state.as_str()
    );
    assert_eq!(health.status_code, None);
    Ok(())
}

/// A busy process runtime must not decide the probe's verdict: the probe runs
/// on its own thread, so a worker blocked for longer than the probe budget does
/// not turn a healthy store into `unreachable`.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_busy_runtime_does_not_make_a_healthy_vault_unreachable() -> TestResult {
    let _guard = ENV_LOCK.lock().await;
    let fixture = HttpsFixture::start("HTTP/1.1 200 OK", HEALTHY_BODY, Duration::ZERO).await?;
    point_probe_at(&fixture.addr, true);

    let running = tokio::spawn(async { probe(Duration::from_millis(250)).await });
    // Let the probe reach its own thread, then starve the single worker for
    // longer than the budget — what a busy process does to every timer.
    tokio::task::yield_now().await;
    std::thread::sleep(Duration::from_millis(600));

    let health = running.await?;
    restore();

    assert_eq!(
        health.state,
        VaultState::Ok,
        "a starved runtime turned a healthy Vault into {}",
        health.state.as_str()
    );
    Ok(())
}

/// An explicitly configured CA that is missing is a probe that cannot run, not
/// a store that is down.
#[tokio::test]
async fn a_missing_configured_ca_is_probe_unavailable_not_unreachable() -> TestResult {
    let _guard = ENV_LOCK.lock().await;
    std::env::set_var("VAULT_ADDR", "https://127.0.0.1:1");
    std::env::remove_var("VAULT_SKIP_VERIFY");
    std::env::set_var("VAULT_CACERT", "/nonexistent/gb-3297-ca.crt");

    let health = probe(Duration::from_millis(500)).await;
    restore();

    assert_eq!(
        health.state,
        VaultState::ProbeUnavailable,
        "a probe that could not be built claimed {}",
        health.state.as_str()
    );
    Ok(())
}
