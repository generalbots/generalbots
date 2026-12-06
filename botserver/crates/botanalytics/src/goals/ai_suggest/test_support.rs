//! In-memory pieces the suggestion tests share (#3252): a config source, a
//! scripted fake provider and its call counter. Nothing here touches Vault, the
//! network or a database, so no test spends a real model call.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;

use super::budget::{
    RateLimiter, ShapeMemory, SuggestionCache, CACHE_CAPACITY, CACHE_TTL, RATE_LIMIT_WINDOW,
    SHAPE_MEMORY_CAPACITY,
};
use super::context::{ExistingGoals, ExistingKeyResult, ExistingObjective};
use super::prompt::PromptContext;
use super::provider::{
    CompletionShape, LlmConfigSource, Prompt, ProviderFailure, SuggestionProvider,
};

/// Config source with no environment and no Vault.
#[derive(Debug, Default)]
pub struct StubConfig {
    pub env: HashMap<String, String>,
    pub vault: HashMap<String, HashMap<String, String>>,
}

impl StubConfig {
    pub fn with_vault(mut self, path: &str, fields: &[(&str, &str)]) -> Self {
        self.vault.insert(
            path.to_string(),
            fields
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
        );
        self
    }

    pub fn with_env(mut self, name: &str, value: &str) -> Self {
        self.env.insert(name.to_string(), value.to_string());
        self
    }
}

impl LlmConfigSource for StubConfig {
    fn env(&self, name: &str) -> Option<String> {
        self.env.get(name).cloned()
    }

    fn vault(&self, path: &str) -> Option<HashMap<String, String>> {
        self.vault.get(path).cloned()
    }
}

/// A provider that answers with the next scripted text and counts the calls.
#[derive(Debug)]
pub struct FakeProvider {
    answers: Arc<Mutex<Vec<String>>>,
    calls: Arc<AtomicUsize>,
}

impl FakeProvider {
    pub fn new(answers: Vec<&str>) -> Self {
        Self {
            answers: Arc::new(Mutex::new(
                answers.into_iter().map(str::to_string).collect(),
            )),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn next_answer(&self) -> String {
        let mut answers = match self.answers.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if answers.is_empty() {
            return String::new();
        }
        answers.remove(0)
    }
}

#[async_trait]
impl SuggestionProvider for FakeProvider {
    fn model_id(&self) -> &str {
        "fake-model"
    }

    fn provider_id(&self) -> &str {
        "fake"
    }

    async fn complete(
        &self,
        _prompt: &Prompt,
        _shape: CompletionShape,
    ) -> Result<String, ProviderFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let answer = self.next_answer();
        if answer.is_empty() {
            return Err(ProviderFailure::EmptyBody);
        }
        Ok(answer)
    }
}

/// A provider that never answers inside the test budget.
#[derive(Debug)]
pub struct SlowProvider;

#[async_trait]
impl SuggestionProvider for SlowProvider {
    fn model_id(&self) -> &str {
        "slow-model"
    }

    fn provider_id(&self) -> &str {
        "fake"
    }

    async fn complete(
        &self,
        _prompt: &Prompt,
        _shape: CompletionShape,
    ) -> Result<String, ProviderFailure> {
        tokio::time::sleep(Duration::from_millis(200)).await;
        Ok("{}".to_string())
    }
}

/// A stable org/branch pair for the prompt tests.
pub const ORG: uuid::Uuid = uuid::Uuid::from_u128(0x0a);
pub const BRANCH: uuid::Uuid = uuid::Uuid::from_u128(0x0b);

/// A complete, contract-valid model answer with three key results.
pub fn valid_answer(objective_title: &str) -> String {
    format!(
        r#"{{"suggestions":[{{"objective":{{"title":"{objective_title}","description":"Measured across the support queue."}},"key_results":[
            {{"title":"Median first response time","metric_type":"number","target":2,"unit":"hours","scoring_type":"inverse","start_value":8}},
            {{"title":"Tickets answered inside the SLA","metric_type":"percentage","target":95,"unit":"%","scoring_type":"linear"}},
            {{"title":"Escalations per week","metric_type":"number","target":4,"unit":"count","scoring_type":"inverse","start_value":11}}
        ],"rationale":"Response time is the first driver of satisfaction."}}]}}"#
    )
}

/// A branch summary with the given objective titles and one tracked key result.
pub fn existing_with(titles: &[&str]) -> ExistingGoals {
    ExistingGoals {
        objectives: titles
            .iter()
            .map(|title| ExistingObjective {
                title: (*title).to_string(),
                period: "q4-2026".to_string(),
                status: "in_progress".to_string(),
            })
            .collect(),
        key_results: vec![ExistingKeyResult {
            title: "Median first response time".to_string(),
            target: 8.0,
            unit: Some("hours".to_string()),
        }],
    }
}

/// A prompt context bound to the stable org/branch pair.
pub fn prompt_context<'a>(
    intent: &'a str,
    period: &'a str,
    existing: &'a ExistingGoals,
) -> PromptContext<'a> {
    PromptContext {
        org_id: ORG,
        branch_id: BRANCH,
        period,
        role: Some("support-lead"),
        department: Some("Customer Success"),
        intent,
        existing,
    }
}

/// A provider whose answer depends on the requested shape, recording each
/// shape it saw. This is how the tests pin the "retry without
/// `response_format`" fallback.
#[derive(Debug)]
pub struct ShapeProvider {
    structured: String,
    plain: String,
    shapes: Arc<Mutex<Vec<CompletionShape>>>,
}

impl ShapeProvider {
    pub fn new(structured: &str, plain: &str) -> Self {
        Self {
            structured: structured.to_string(),
            plain: plain.to_string(),
            shapes: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn shapes(&self) -> Vec<CompletionShape> {
        match self.shapes.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn answer(&self, shape: CompletionShape) -> Result<String, ProviderFailure> {
        let answer = match shape {
            CompletionShape::Structured => &self.structured,
            CompletionShape::Plain => &self.plain,
        };
        if answer.is_empty() {
            return Err(ProviderFailure::EmptyBody);
        }
        Ok(answer.clone())
    }
}

#[async_trait]
impl SuggestionProvider for ShapeProvider {
    fn model_id(&self) -> &str {
        "shape-model"
    }

    fn provider_id(&self) -> &str {
        "fake"
    }

    async fn complete(
        &self,
        _prompt: &Prompt,
        shape: CompletionShape,
    ) -> Result<String, ProviderFailure> {
        match self.shapes.lock() {
            Ok(mut guard) => guard.push(shape),
            Err(poisoned) => poisoned.into_inner().push(shape),
        }
        self.answer(shape)
    }
}

/// A provider that spends a different delay per shape: the first call burns part
/// of the shared budget, the second one finds less of it left.
#[derive(Debug)]
pub struct DelayedProvider {
    structured_delay: Duration,
    plain_delay: Duration,
    plain_answer: String,
}

impl DelayedProvider {
    pub fn new(structured_delay: Duration, plain_delay: Duration, plain_answer: &str) -> Self {
        Self {
            structured_delay,
            plain_delay,
            plain_answer: plain_answer.to_string(),
        }
    }
}

#[async_trait]
impl SuggestionProvider for DelayedProvider {
    fn model_id(&self) -> &str {
        "delayed-model"
    }

    fn provider_id(&self) -> &str {
        "fake"
    }

    async fn complete(
        &self,
        _prompt: &Prompt,
        shape: CompletionShape,
    ) -> Result<String, ProviderFailure> {
        match shape {
            CompletionShape::Structured => {
                tokio::time::sleep(self.structured_delay).await;
                Err(ProviderFailure::EmptyBody)
            }
            CompletionShape::Plain => {
                tokio::time::sleep(self.plain_delay).await;
                if self.plain_answer.is_empty() {
                    return Err(ProviderFailure::EmptyBody);
                }
                Ok(self.plain_answer.clone())
            }
        }
    }
}

/// A cache with the production TTL and capacity.
pub fn fresh_cache() -> SuggestionCache {
    SuggestionCache::new(CACHE_TTL, CACHE_CAPACITY)
}

/// A limiter with the given per-window allowance.
pub fn fresh_limiter(limit: u32) -> RateLimiter {
    RateLimiter::new(limit, RATE_LIMIT_WINDOW)
}

/// An empty learned-shape memory.
pub fn fresh_shapes() -> ShapeMemory {
    ShapeMemory::new(SHAPE_MEMORY_CAPACITY)
}
