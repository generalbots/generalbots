//! Pins the translation engine behaviour that broke in production: the
//! `(provider, key, model)` order [`session_from`] must honour (#1709, #3096),
//! the batching limits and the shape of an unanswered segment.

use super::*;

fn segment(id: &str, position: i32, source: &str) -> PendingSegment {
    PendingSegment {
        id: id.to_string(),
        position,
        source: source.to_string(),
    }
}

#[test]
fn batches_respect_both_the_segment_and_the_character_limit() {
    let many: Vec<PendingSegment> = (0..30)
        .map(|index| segment(&format!("s{index}"), index, "short slice"))
        .collect();
    let groups = batches(&many);
    assert_eq!(groups.len(), 3);
    for group in &groups {
        assert!(group.len() <= MAX_BATCH_SEGMENTS);
    }

    let bulky: Vec<PendingSegment> = (0..4)
        .map(|index| {
            segment(
                &format!("b{index}"),
                index,
                &"x".repeat(MAX_BATCH_CHARS / 2 + 10),
            )
        })
        .collect();
    assert_eq!(batches(&bulky).len(), 4);
}

#[test]
fn an_oversized_segment_travels_alone() {
    let pending = vec![
        segment("a", 0, "first"),
        segment("b", 1, &"y".repeat(MAX_BATCH_CHARS * 2)),
        segment("c", 2, "third"),
    ];
    let groups = batches(&pending);
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[1].len(), 1);
}

#[test]
fn an_unanswered_segment_is_a_pending_placeholder() {
    let placeholder = unanswered(&segment("a", 4, "source"));
    assert_eq!(placeholder.status, status::PENDING);
    assert!(placeholder.target.is_empty());
    assert_eq!(placeholder.position, 4);
}

#[test]
fn error_codes_are_machine_readable() {
    assert_eq!(
        EngineError::NoProvider.code(),
        "translation_provider_unavailable"
    );
    assert_eq!(
        EngineError::Budget {
            cap_micro: 10,
            spent_micro: 20
        }
        .code(),
        "translation_budget_exceeded"
    );
}

#[test]
fn no_pending_segments_means_no_batches() {
    assert!(batches(&[]).is_empty());
}

/// A provider that remembers the model and key it was handed, so the test sees
/// exactly what would travel to the wire.
#[derive(Debug, Default)]
struct RecordingProvider {
    seen: std::sync::Mutex<Option<(String, String)>>,
}

#[async_trait::async_trait]
impl LLMProvider for RecordingProvider {
    async fn generate(
        &self,
        _prompt: &str,
        _config: &Value,
        model: &str,
        key: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        match self.seen.lock() {
            Ok(mut seen) => *seen = Some((model.to_string(), key.to_string())),
            Err(error) => return Err(format!("recording provider poisoned: {error}").into()),
        }
        Ok("ok".to_string())
    }

    async fn generate_stream(
        &self,
        _prompt: &str,
        _config: &Value,
        _tx: tokio::sync::mpsc::Sender<String>,
        _model: &str,
        _key: &str,
        _tools: Option<&Vec<Value>>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }
}

/// #3096 — `resolve_bot_llm_provider` yields `(provider, key, model)`. Reading
/// the last two in the other order put the API key in the model field and the
/// model name in the bearer token, so every run answered 401 while chat on the
/// same bot worked.
#[tokio::test]
async fn the_api_key_travels_as_the_key_and_the_model_as_the_model() {
    let provider = Arc::new(RecordingProvider::default());
    let session = session_from((
        provider.clone() as Arc<dyn LLMProvider>,
        "sk-live-api-key".to_string(),
        "deepseek/deepseek-v4.1-flash-1017-free".to_string(),
    ));
    assert_eq!(session.key, "sk-live-api-key");
    assert_eq!(session.model, "deepseek/deepseek-v4.1-flash-1017-free");

    let called = session
        .provider
        .generate("prompt", &Value::Null, &session.model, &session.key)
        .await;
    assert!(called.is_ok(), "the provider call must succeed");

    let seen = match provider.seen.lock() {
        Ok(seen) => seen.clone(),
        Err(error) => panic!("recording provider poisoned: {error}"),
    };
    assert_eq!(
        seen,
        Some((
            "deepseek/deepseek-v4.1-flash-1017-free".to_string(),
            "sk-live-api-key".to_string()
        ))
    );
}
