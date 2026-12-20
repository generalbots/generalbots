//! Typed dispatch requests and outcomes (#4570).

use crate::roles::Capability;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkOperation {
    OfficeConvert,
    BasicTask,
    Inference,
    MailSync,
    IntegrationImport,
}

impl WorkOperation {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OfficeConvert => "office.convert",
            Self::BasicTask => "basic.task",
            Self::Inference => "inference",
            Self::MailSync => "mail.sync",
            Self::IntegrationImport => "integration.import",
        }
    }

    #[must_use]
    pub fn required_capability(self) -> Capability {
        match self {
            Self::OfficeConvert => Capability::Office,
            Self::BasicTask => Capability::Basic,
            Self::Inference => Capability::Inference,
            Self::MailSync => Capability::Mail,
            Self::IntegrationImport => Capability::Integrations,
        }
    }
}

/// Transport-safe request. Large inputs and secrets are referenced by stable
/// IDs and resolved at execution time; no host filesystem path, bearer token
/// or caller-supplied executable code is forwarded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkRequest {
    pub operation_id: String,
    pub idempotency_key: String,
    pub tenant_id: String,
    pub actor_id: String,
    pub branch_id: String,
    pub operation: WorkOperation,
    pub input_ref: String,
    pub input_version: Option<u64>,
    pub deadline_ms: i64,
    pub correlation_id: Option<String>,
    pub required_labels: Vec<String>,
    pub input_bytes: Option<u64>,
}

impl WorkRequest {
    #[must_use]
    pub fn validate(&self, now_ms: i64) -> Result<(), String> {
        if self.operation_id.trim().is_empty()
            || self.idempotency_key.trim().is_empty()
            || self.tenant_id.trim().is_empty()
            || self.actor_id.trim().is_empty()
            || self.input_ref.trim().is_empty()
        {
            return Err("operation, idempotency key, tenant, actor and input reference are required".to_string());
        }
        if self.deadline_ms <= now_ms {
            return Err("request deadline already elapsed".to_string());
        }
        if self.input_ref.contains('/') && self.input_ref.starts_with('/') {
            return Err("local filesystem paths are not valid input references".to_string());
        }
        if self.input_ref.to_ascii_lowercase().contains("bearer ") {
            return Err("credentials must not travel in work requests".to_string());
        }
        Ok(())
    }

    #[must_use]
    pub fn capability(&self) -> Capability {
        self.operation.required_capability()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkOutcome {
    Completed {
        operation_id: String,
        output_ref: String,
        output_version: u64,
        owner: String,
        generation: u64,
    },
    Pending {
        operation_id: String,
        reason: String,
    },
    Unavailable {
        operation_id: String,
        capability: Capability,
        reason: String,
    },
    OutcomeUnknown {
        operation_id: String,
        reason: String,
    },
    Failed {
        operation_id: String,
        error: String,
    },
    Cancelled {
        operation_id: String,
    },
}

impl WorkOutcome {
    #[must_use]
    pub fn operation_id(&self) -> &str {
        match self {
            Self::Completed { operation_id, .. }
            | Self::Pending { operation_id, .. }
            | Self::Unavailable { operation_id, .. }
            | Self::OutcomeUnknown { operation_id, .. }
            | Self::Failed { operation_id, .. }
            | Self::Cancelled { operation_id } => operation_id,
        }
    }

    #[must_use]
    pub fn is_acknowledged_success(&self) -> bool {
        matches!(self, Self::Completed { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerRegistration {
    pub worker_id: String,
    pub replica_id: String,
    pub role: String,
    pub capabilities: Vec<Capability>,
    pub labels: Vec<String>,
    pub max_concurrency: u32,
    pub active_jobs: u32,
    pub version: String,
    pub last_heartbeat_ms: i64,
}

impl WorkerRegistration {
    #[must_use]
    pub fn accepts(&self, request: &WorkRequest, now_ms: i64, heartbeat_ttl_ms: i64) -> bool {
        self.capabilities.contains(&request.capability())
            && self.active_jobs < self.max_concurrency
            && now_ms.saturating_sub(self.last_heartbeat_ms) <= heartbeat_ttl_ms
            && request
                .required_labels
                .iter()
                .all(|label| self.labels.iter().any(|present| present == label))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchLimits {
    pub max_queue_depth: usize,
    pub max_per_tenant_in_flight: u32,
    pub max_input_bytes: u64,
}

impl DispatchLimits {
    #[must_use]
    pub fn check(&self, queue_depth: usize, tenant_in_flight: u32, input_bytes: Option<u64>) -> Result<(), String> {
        if queue_depth >= self.max_queue_depth {
            return Err("queue saturated".to_string());
        }
        if tenant_in_flight >= self.max_per_tenant_in_flight {
            return Err("tenant concurrency limit reached".to_string());
        }
        if let Some(bytes) = input_bytes {
            if bytes > self.max_input_bytes {
                return Err("input exceeds dispatch size limit".to_string());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WorkRequest {
        WorkRequest {
            operation_id: "op-1".to_string(),
            idempotency_key: "idem-1".to_string(),
            tenant_id: "t1".to_string(),
            actor_id: "u1".to_string(),
            branch_id: "b1".to_string(),
            operation: WorkOperation::OfficeConvert,
            input_ref: "gbdrive://bucket/input.docx@v3".to_string(),
            input_version: Some(3),
            deadline_ms: 5_000,
            correlation_id: None,
            required_labels: vec!["office".to_string()],
            input_bytes: Some(1_024),
        }
    }

    #[test]
    fn rejects_paths_tokens_and_expired_deadlines() {
        let mut request = sample();
        assert!(request.validate(1_000).is_ok());
        assert!(request.validate(9_000).is_err());
        request.input_ref = "/etc/passwd".to_string();
        assert!(request.validate(1_000).is_err());
        request.input_ref = "Bearer secret".to_string();
        assert!(request.validate(1_000).is_err());
    }

    #[test]
    fn worker_accepts_only_matching_capability_and_labels() {
        let request = sample();
        let worker = WorkerRegistration {
            worker_id: "w1".to_string(),
            replica_id: "r1".to_string(),
            role: "office".to_string(),
            capabilities: vec![Capability::Office],
            labels: vec!["office".to_string()],
            max_concurrency: 2,
            active_jobs: 0,
            version: "7.1.3".to_string(),
            last_heartbeat_ms: 1_000,
        };
        assert!(worker.accepts(&request, 2_000, 5_000));
        let mut wrong = worker.clone();
        wrong.capabilities = vec![Capability::Mail];
        assert!(!wrong.accepts(&request, 2_000, 5_000));
    }
}
