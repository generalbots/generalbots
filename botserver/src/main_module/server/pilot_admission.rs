//! #3775 — opt-in admission for a dedicated pilot deployment.
//! The operator publishes a short-lived policy with scripts/pilot_cohort.py.
//! Each request reads the installed policy once, so replacing it atomically
//! stops new admissions while letting work already admitted finish.

use std::{
    collections::HashSet,
    path::PathBuf,
    pin::Pin,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes},
    extract::{MatchedPath, Request},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use http_body::{Body as HttpBody, Frame, SizeHint};
use serde::Deserialize;
use tokio::io::AsyncReadExt;
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

const MAX_POLICY_BYTES: u64 = 64 * 1024;
const POLICY_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(250);
const MAX_ACCOUNTS: usize = 20;
const MAX_POLICY_LIFETIME_SECONDS: i64 = 60;

const MAX_HANDLER_CONCURRENCY: usize = 128;
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static ADMITTED: AtomicU64 = AtomicU64::new(0);
static SATURATED: AtomicU64 = AtomicU64::new(0);

struct HandlerPermit;

impl HandlerPermit {
    fn try_acquire(limit: usize) -> Option<Self> {
        IN_FLIGHT
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < limit).then_some(count + 1)
            })
            .ok()
            .map(|_| Self)
    }
}

impl Drop for HandlerPermit {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::Release);
    }
}

struct AdmittedBody {
    body: Body,
    permits: Option<(HandlerPermit, super::pilot_slots::Claim)>,
}

impl HttpBody for AdmittedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let frame = Pin::new(&mut self.body).poll_frame(cx);
        if matches!(&frame, Poll::Ready(None | Some(Err(_)))) || self.body.is_end_stream() {
            self.permits.take();
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

pub(in crate::main_module) fn handler_metrics() -> [(&'static str, f64); 3] {
    [
        ("gb_pilot_handlers_in_flight", IN_FLIGHT.load(Ordering::Relaxed) as f64),
        ("gb_pilot_handlers_admitted_total", ADMITTED.load(Ordering::Relaxed) as f64),
        ("gb_pilot_handlers_saturated_total", SATURATED.load(Ordering::Relaxed) as f64),
    ]
}

pub(super) struct Gate {
    pool: botcore::DbPool,
    path: Option<PathBuf>,
    build: String,
    digest: Option<String>,
    revision: Option<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Policy {
    version: u32,
    build: String,
    image_digest: String,
    config_revision: String,
    issued_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    max_accounts: usize,
    max_inflight_handlers_per_replica: usize,
    max_inflight_handlers_deployment: i32,
    accounts: Vec<Uuid>,
    routes: Vec<AllowedRoute>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct AllowedRoute {
    method: String,
    path: String,
}

impl Gate {
    /// A policy path is the opt-in. An explicitly empty or unusable path
    /// still enables the gate and fails closed.
    pub(super) fn from_env(pool: botcore::DbPool) -> Self {
        Self {
            pool,
            path: std::env::var_os("GB_PILOT_POLICY").map(PathBuf::from),
            build: botcore::product::build_info::full_commit(),
            digest: std::env::var("GB_DEPLOYED_IMAGE_DIGEST").ok(),
            revision: std::env::var("GB_DEPLOYED_CONFIG_REVISION").ok(),
        }
    }

    pub(super) async fn apply(&self, request: Request, next: Next) -> Response {
        let Some(path) = &self.path else {
            return next.run(request).await;
        };
        // A WebSocket accepts new work after the HTTP handshake. Until its
        // handlers enforce the live policy, do not admit upgrades.
        if request.headers().contains_key(axum::http::header::UPGRADE) {
            return denied(&request, StatusCode::FORBIDDEN, "error-permission-denied");
        }
        if maintenance_route(request.method(), request.uri().path()) {
            return next.run(request).await;
        }
        let Some(user_id) = request.extensions().get::<AuthenticatedUser>()
            .filter(|user| user.is_authenticated())
            .map(|user| user.user_id)
            .filter(|id| !id.is_nil())
        else {
            return denied(&request, StatusCode::FORBIDDEN, "error-permission-denied");
        };
        let Some(policy) = self.load_policy(path).await else {
            return denied(&request, StatusCode::SERVICE_UNAVAILABLE, "error-http-503");
        };
        if !policy.accounts.contains(&user_id) {
            return denied(&request, StatusCode::FORBIDDEN, "error-permission-denied");
        }
        let route = request.extensions().get::<MatchedPath>().map(MatchedPath::as_str);
        if !policy.routes.iter().any(|entry|
            entry.method == request.method().as_str() && Some(entry.path.as_str()) == route
        ) {
            return denied(&request, StatusCode::FORBIDDEN, "error-permission-denied");
        }
        // Each distributed slot occupies one pool connection. Leave room
        // for handlers themselves and for the surrounding middleware.
        let local_limit = policy.max_inflight_handlers_per_replica.min(self.pool.max_size() as usize / 4);
        let Some(permit) = HandlerPermit::try_acquire(local_limit) else {
            SATURATED.fetch_add(1, Ordering::Relaxed);
            return denied(&request, StatusCode::TOO_MANY_REQUESTS, "error-http-429");
        };
        let deployment_permit = match super::pilot_slots::acquire(
            self.pool.clone(), policy.max_inflight_handlers_deployment,
        ).await {
            Ok(permit) => permit,
            Err(super::pilot_slots::ClaimError::Full) => {
                SATURATED.fetch_add(1, Ordering::Relaxed);
                return denied(&request, StatusCode::TOO_MANY_REQUESTS, "error-http-429");
            }
            Err(super::pilot_slots::ClaimError::Unavailable) => {
                return denied(&request, StatusCode::SERVICE_UNAVAILABLE, "error-http-503");
            }
        };
        // The database claim may finish after an operator pauses admission or
        // lowers the cap. Recheck the exact policy before dispatching any work.
        if self.load_policy(path).await.as_ref() != Some(&policy) {
            return denied(&request, StatusCode::SERVICE_UNAVAILABLE, "error-http-503");
        }
        ADMITTED.fetch_add(1, Ordering::Relaxed);
        let (parts, body) = next.run(request).await.into_parts();
        if body.is_end_stream() {
            return Response::from_parts(parts, body);
        }
        Response::from_parts(parts, Body::new(AdmittedBody {
            body,
            permits: Some((permit, deployment_permit)),
        }))
    }

    async fn load_policy(&self, path: &std::path::Path) -> Option<Policy> {
        tokio::time::timeout(POLICY_READ_TIMEOUT, self.read_policy(path)).await.ok().flatten()
    }

    async fn read_policy(&self, path: &std::path::Path) -> Option<Policy> {
        if !path.is_absolute() || !tokio::fs::metadata(path).await.ok()?.is_file() {
            return None;
        }
        let file = tokio::fs::File::open(path).await.ok()?;
        if !file.metadata().await.ok()?.is_file() {
            return None;
        }
        let mut contents = Vec::new();
        file.take(MAX_POLICY_BYTES + 1).read_to_end(&mut contents).await.ok()?;
        if contents.len() as u64 > MAX_POLICY_BYTES {
            return None;
        }
        let policy: Policy = serde_json::from_slice(&contents).ok()?;
        let now = Utc::now();
        if policy.version != 1
            || policy.build.len() != 40
            || policy.build != self.build
            || Some(policy.image_digest.as_str()) != self.digest.as_deref()
            || Some(policy.config_revision.as_str()) != self.revision.as_deref()
            || policy.issued_at > now
            || policy.expires_at <= now
            || (policy.expires_at - policy.issued_at).num_seconds() > MAX_POLICY_LIFETIME_SECONDS
            || !(1..=MAX_ACCOUNTS).contains(&policy.max_accounts)
            || !(1..=MAX_HANDLER_CONCURRENCY).contains(&policy.max_inflight_handlers_per_replica)
            || !(1..=128).contains(&policy.max_inflight_handlers_deployment)
            || policy.max_inflight_handlers_per_replica > policy.max_inflight_handlers_deployment as usize
            || policy.accounts.is_empty()
            || policy.accounts.len() > policy.max_accounts
        {
            return None;
        }
        let mut seen = HashSet::new();
        if policy.accounts.iter().any(|id| id.is_nil() || !seen.insert(*id)) {
            return None;
        }
        Some(policy)
    }
}

fn maintenance_route(method: &Method, path: &str) -> bool {
    // Retain liveness and the existing auth lifecycle so paused tenants can
    // sign out. This is only an exemption from pilot policy, not from RBAC.
    ((*method == Method::GET || *method == Method::HEAD)
        && matches!(path, "/health" | "/api/health" | "/ready" | "/api/ready"
            | "/api/product" | "/api/version" | "/api/auth" | "/api/auth/me"
            | "/api/apps/catalog" | "/api/auth/suite-sso"))
        || (*method == Method::POST && matches!(path, "/api/auth/login" | "/api/auth/refresh"
            | "/api/auth/logout" | "/api/auth/2fa/verify" | "/api/auth/2fa/resend"))
        || *method == Method::OPTIONS
}

fn denied(request: &Request, status: StatusCode, code: &str) -> Response {
    let locale = botcore::i18n::locale_from_headers(request.headers());
    let message = botcore::i18n::t(&locale, code);
    (
        status,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({ "code": code, "error": message })),
    ).into_response()
}
