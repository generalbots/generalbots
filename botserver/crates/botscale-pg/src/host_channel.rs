//! Outbound authenticated host-agent channel client (#4563).
//!
//! Host agents prefer this network channel when `GB_CONTROL_PLANE_URL` is
//! configured. Requests carry the per-host token in `x-host-token` and travel
//! through the control plane's TLS-terminated endpoint; the control plane
//! verifies the SHA-256 token hash stored in `scale_hosts` and enforces the
//! placement generation fence. Direct PostgreSQL polling remains the local
//! compatibility fallback when no control-plane URL is configured.

use std::time::Duration;

use botcontracts::placement::{HostRecord, HostState};
use serde_json::{json, Value};

fn auth_error(status: reqwest::StatusCode, body: &str) -> String {
    let detail = body.trim();
    if detail.is_empty() {
        format!("host control-plane request failed with HTTP {status}")
    } else {
        format!("host control-plane request failed with HTTP {status}: {detail}")
    }
}

#[derive(Debug, Clone)]
pub struct HostCommand {
    pub job_id: String,
    pub tenant_id: String,
    pub role: String,
    pub occurrence_key: String,
    pub generation: u64,
    pub idempotency_key: String,
    pub payload: Value,
    pub lease_owner: String,
}

#[derive(Debug, Clone)]
pub struct HostHeartbeatResult {
    pub state: HostState,
    pub draining: bool,
}

#[derive(Clone)]
pub struct HostChannelClient {
    base_url: String,
    host_id: String,
    token: String,
    enrollment_token: Option<String>,
    http: reqwest::blocking::Client,
}

impl HostChannelClient {
    pub fn from_env(host_id: &str) -> Option<Self> {
        let base_url = std::env::var("GB_CONTROL_PLANE_URL")
            .ok()
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty())?;
        let token = std::env::var("GB_HOST_AUTH_TOKEN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())?;
        let enrollment_token = std::env::var("GB_ENROLLMENT_TOKEN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let timeout_ms = std::env::var("GB_HOST_CHANNEL_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(10_000)
            .clamp(500, 120_000);
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(timeout_ms))
            .build()
            .ok()?;
        Some(Self {
            base_url,
            host_id: host_id.to_string(),
            token,
            enrollment_token,
            http,
        })
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut request = self
            .http
            .post(&url)
            .header("x-host-id", self.host_id.as_str())
            .header("x-host-token", self.token.as_str())
            .json(body);
        if let Some(enrollment) = self.enrollment_token.as_deref() {
            if path.ends_with("/register") {
                request = request.header("x-enrollment-token", enrollment);
            }
        }
        let response = request
            .send()
            .map_err(|error| format!("host control-plane request failed: {error}"))?;
        let status = response.status();
        let text = response
            .text()
            .map_err(|error| format!("host control-plane response read failed: {error}"))?;
        if !status.is_success() {
            return Err(auth_error(status, &text));
        }
        serde_json::from_str::<Value>(&text)
            .map_err(|error| format!("host control-plane response json: {error}"))
    }

    pub fn register(&self, host: &HostRecord) -> Result<(), String> {
        self.post(
            "/api/scale/hosts/register",
            &json!({
                "address": host.address,
                "cpu_millicores_total": host.cpu_millicores_total,
                "memory_mb_total": host.memory_mb_total,
                "disk_mb_total": host.disk_mb_total,
                "max_vms": host.max_vms,
                "labels": host.labels,
                "version": host.version,
                "reserved_headroom_percent": host.reserved_headroom_percent,
            }),
        )
        .map(|_| ())
    }

    pub fn heartbeat(
        &self,
        cpu_used: u32,
        memory_used_mb: u64,
        active_vms: u32,
    ) -> Result<HostHeartbeatResult, String> {
        let response = self.post(
            "/api/scale/hosts/heartbeat",
            &json!({
                "cpu_millicores_used": cpu_used,
                "memory_mb_used": memory_used_mb,
                "active_vms": active_vms,
            }),
        )?;
        let state = match response
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("ready")
        {
            "draining" => HostState::Draining,
            "maintenance" => HostState::Maintenance,
            "revoked" => HostState::Revoked,
            "unreachable" => HostState::Unreachable,
            _ => HostState::Ready,
        };
        Ok(HostHeartbeatResult {
            state,
            draining: response
                .get("draining")
                .and_then(Value::as_bool)
                .unwrap_or(state == HostState::Draining),
        })
    }

    pub fn claim(&self, worker_id: &str, lease_ms: i64) -> Result<Option<HostCommand>, String> {
        let response = self.post(
            "/api/scale/hosts/commands/claim",
            &json!({
                "worker_id": worker_id,
                "lease_ms": lease_ms,
            }),
        )?;
        let Some(job) = response.get("job").filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        let job_id = job
            .get("job_id")
            .and_then(Value::as_str)
            .ok_or_else(|| "host command missing job_id".to_string())?
            .to_string();
        let generation = job
            .get("generation")
            .and_then(Value::as_u64)
            .ok_or_else(|| "host command missing generation".to_string())?;
        let payload = job.get("payload").cloned().unwrap_or(Value::Null);
        let lease_owner = job
            .get("lease_owner")
            .and_then(Value::as_str)
            .ok_or_else(|| "host command missing lease_owner".to_string())?
            .to_string();
        Ok(Some(HostCommand {
            job_id,
            tenant_id: job
                .get("tenant_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            role: job
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("vibe-host")
                .to_string(),
            occurrence_key: job
                .get("occurrence_key")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            generation,
            idempotency_key: job
                .get("idempotency_key")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            payload,
            lease_owner,
        }))
    }

    pub fn complete(
        &self,
        worker_id: &str,
        job_id: &str,
        generation: u64,
        result_ref: &str,
    ) -> Result<(), String> {
        self.post(
            &format!("/api/scale/hosts/commands/{job_id}/complete"),
            &json!({
                "worker_id": worker_id,
                "generation": generation,
                "result_ref": result_ref,
            }),
        )
        .map(|_| ())
    }

    pub fn fail(
        &self,
        worker_id: &str,
        job_id: &str,
        generation: u64,
        ambiguous: bool,
        error: &str,
    ) -> Result<(), String> {
        self.post(
            &format!("/api/scale/hosts/commands/{job_id}/fail"),
            &json!({
                "worker_id": worker_id,
                "generation": generation,
                "ambiguous": ambiguous,
                "error": error,
            }),
        )
        .map(|_| ())
    }
}
