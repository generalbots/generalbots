//! Q05 (#4721) process-level rollback harness — TEST ONLY.
//!
//! This example boots the real `botdocs` Axum route table over a real TCP
//! socket with the production `DocState` save/story-patch handlers, an on-disk
//! `DriveRepository` stand-in and a real PostgreSQL pool (only for the
//! `drive_public_links` and `resource_permissions` lookups used by Docs save
//! and export). It deliberately does NOT claim to be the full `botserver`
//! distribution, a deployed staging environment, OtterIO/S3 or browser UAT.
//!
//! The harness is loopback-only. It injects a verified `DocUser` from the
//! `x-q05-owner` header so the CI script can simulate two HTTP clients across
//! process restarts; this is not a production authentication path. It refuses
//! to start unless `Q05_HARNESS_ACK=1` is explicitly set.

use std::fs;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use botcore::shared::analytics::MetricsCollector;
use botdocs::state::DocState;
use botdocs::DocUser;
use diesel::r2d2::ConnectionManager;
use diesel::PgConnection;

#[path = "q05_rollback_stage/disk_drive.rs"]
mod disk_drive;

use disk_drive::DiskDrive;

/// Test-only bridge from the loopback header to the verified `DocUser` the
/// real Docs handlers extract. Never use this authentication model in a server.
async fn inject_test_owner(mut request: Request<Body>, next: Next) -> Response {
    let owner = request
        .headers()
        .get("x-q05-owner")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if let Some(user) = DocUser::verified(owner, owner) {
        request.extensions_mut().insert(user);
    }
    next.run(request).await
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true }))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if botlib::dev_env_value!("Q05_HARNESS_ACK").as_deref() != Some("1") {
        eprintln!(
            "q05_rollback_stage is a TEST-ONLY process harness; set Q05_HARNESS_ACK=1 to start"
        );
        std::process::exit(2);
    }
    let storage_dir = botlib::dev_env_value!("Q05_STORAGE_DIR")
        .ok_or("Q05_STORAGE_DIR is required (persistent on-disk Drive root)")?;
    let database_url =
        botlib::dev_env_value!("DATABASE_URL").ok_or("DATABASE_URL is required (PostgreSQL)")?;
    let fixture_path = botlib::dev_env_value!("Q05_FIXTURE")
        .ok_or("Q05_FIXTURE is required (synthetic DOCX accepted by the test-only scanner)")?;
    let fixture_bytes = fs::read(&fixture_path)
        .map_err(|error| format!("read fixture {fixture_path}: {error}"))?;
    let bucket = botlib::dev_env_value!("Q05_BUCKET")
        .unwrap_or_else(|| "q05-tenant".to_string());
    let bind = botlib::dev_env_value!("Q05_BIND")
        .unwrap_or_else(|| "127.0.0.1:18085".to_string());
    let address: SocketAddr = bind
        .parse()
        .map_err(|error| format!("invalid Q05_BIND {bind:?}: {error}"))?;
    if !address.ip().is_loopback() {
        return Err("q05 harness must bind a loopback address".into());
    }

    let manager = ConnectionManager::<PgConnection>::new(&database_url);
    let pool = diesel::r2d2::Pool::builder()
        .max_size(4)
        .build(manager)
        .map_err(|error| format!("connect PostgreSQL: {error}"))?;
    let pool = Arc::new(pool);
    let drive = Arc::new(DiskDrive::new(storage_dir)?);
    let state = Arc::new(DocState::with_in_memory_kb_index(
        pool,
        drive,
        bucket.clone(),
        Arc::new(MetricsCollector::new()),
    ));

    let rollout = botsecurity_core::office_release_rollout::ResolvedRolloutPolicy::from_env();
    eprintln!(
        "Q05_HARNESS_CONFIG bucket={bucket} configured={} config_valid={} rollback_active={} refusal={:?}",
        rollout.configured,
        rollout.config_valid,
        rollout.rollback_active,
        rollout.preflight_refusal_code()
    );
    let build_sha = botlib::dev_env_value!("Q05_BUILD_SHA")
        .unwrap_or_else(|| "unknown".to_string());
    eprintln!("Q05_HARNESS_BUILD_SHA={build_sha}");

    // The production import gate fails closed without a registered scanner.
    // This loopback test-only harness registers a deterministic scanner that
    // accepts only the bundled synthetic fixture bytes, so it cannot be used
    // to admit arbitrary uploads even if someone runs the example locally.
    let scanner: Box<botsecurity_core::upload_policy::MalwareScanner> =
        Box::new(move |data: &[u8], _filename: &str| {
            if data == fixture_bytes.as_slice() {
                botsecurity_core::upload_policy::MalwareScanDecision::Clean {
                    scanner: "q05-synthetic-fixture-scanner".to_string(),
                }
            } else {
                botsecurity_core::upload_policy::MalwareScanDecision::Failed {
                    detail: "q05 harness scanner only accepts the bundled synthetic fixture"
                        .to_string(),
                }
            }
        });
    if !botsecurity_core::upload_policy::set_malware_scanner(scanner) {
        return Err(
            "upload malware scanner hook already occupied; refusing Q05 harness startup".into(),
        );
    }
    eprintln!("Q05_HARNESS_SCANNER=fixture-only:{fixture_path}");

    let app: Router = botdocs::configure_docs_routes()
        .route("/__q05/health", get(health))
        .layer(middleware::from_fn(inject_test_owner))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(address).await?;
    let local = listener.local_addr()?;
    eprintln!("Q05_HARNESS_LISTENING=http://{local}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
