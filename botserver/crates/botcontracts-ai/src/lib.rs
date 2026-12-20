//! Contract types for inference, embeddings, cancellation and quotas
//! (#4558/#4570).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBudget {
    pub max_input_tokens: u32,
    pub max_output_tokens: u32,
    pub deadline_ms: i64,
}

impl TokenBudget {
    #[must_use]
    pub fn valid(&self) -> bool {
        self.max_output_tokens > 0 && self.max_input_tokens > 0 && self.deadline_ms > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderQuota {
    pub tenant_id: String,
    pub provider_id: String,
    pub requests_per_minute: u32,
    pub tokens_per_minute: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InferenceRequest {
    pub operation_id: String,
    pub tenant_id: String,
    pub actor_id: String,
    pub model_hint: String,
    pub prompt_ref: String,
    pub budget: TokenBudget,
    pub idempotency_key: String,
    pub correlation_id: Option<String>,
}

impl InferenceRequest {
    #[must_use]
    pub fn validate(&self) -> Result<(), String> {
        if self.operation_id.trim().is_empty()
            || self.tenant_id.trim().is_empty()
            || self.actor_id.trim().is_empty()
            || self.idempotency_key.trim().is_empty()
        {
            return Err("operation, tenant, actor and idempotency key are required".to_string());
        }
        if !self.budget.valid() {
            return Err("invalid token budget".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InferenceCancel {
    Cancelled {
        operation_id: String,
        acknowledged_by: String,
    },
    AlreadyFinished,
    Unknown {
        operation_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddingRequest {
    pub tenant_id: String,
    pub collection: String,
    pub text_refs: Vec<String>,
    pub dimension: usize,
}

impl EmbeddingRequest {
    #[must_use]
    pub fn valid(&self) -> bool {
        !self.tenant_id.trim().is_empty()
            && !self.collection.trim().is_empty()
            && !self.text_refs.is_empty()
            && self.dimension > 0
    }
}

pub trait InferenceProvider: Send + Sync {
    fn complete(&self, request: &InferenceRequest) -> Result<String, String>;
    fn embed(&self, request: &EmbeddingRequest) -> Result<Vec<Vec<f32>>, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_validation_rejects_empty_scope_or_budget() {
        let mut request = InferenceRequest {
            operation_id: "op-1".to_string(),
            tenant_id: "t".to_string(),
            actor_id: "u".to_string(),
            model_hint: "local".to_string(),
            prompt_ref: "blob:1".to_string(),
            budget: TokenBudget {
                max_input_tokens: 100,
                max_output_tokens: 50,
                deadline_ms: 1_000,
            },
            idempotency_key: "idem-1".to_string(),
            correlation_id: None,
        };
        assert!(request.validate().is_ok());
        request.budget.max_output_tokens = 0;
        assert!(request.validate().is_err());
    }
}
