//! The translation engine (#3096).
//!
//! The workspace never talks to a provider directly. It resolves the same
//! per-bot provider a chat turn uses — Vault configuration first, the
//! deployment default second — then translates a bounded batch of segments per
//! call so one oversized document cannot blow the context. Every returned
//! segment is sanitised, the glossary is enforced on it, and the estimated cost
//! of the call is charged to the run's ledger before the next batch starts.
//!
//! `translate` answers a whole run in one response; `engine_stream::run_stream`
//! streams a segment as soon as its line arrives and persists it, so the
//! reviewer sees text appear instead of a spinner. Both share the helpers in
//! this file, so a segment can never be treated differently by the two paths.

use std::sync::Arc;
use std::time::Instant;

use botcore::shared::state::AppState;
use botlib::traits::LLMProvider;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use super::budget::{CostLedger, Pricing};
use super::glossary::{self, GlossaryTerm};
use super::prompt;
use super::sanitize;
use super::store;
use super::strategy::Strategy;
use super::types::status;

/// Segments sent in one model call.
pub const MAX_BATCH_SEGMENTS: usize = 12;

/// Characters sent in one model call.
pub const MAX_BATCH_CHARS: usize = 6_000;

/// One segment awaiting translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSegment {
    pub id: String,
    pub position: i32,
    pub source: String,
}

/// One segment the engine finished, glossary and all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranslatedSegment {
    pub id: String,
    pub position: i32,
    pub target: String,
    pub status: String,
    pub glossary_hits: Vec<String>,
    /// Terms the model still misses, so the reviewer sees the gap.
    pub glossary_misses: Vec<String>,
}

/// Everything one run needs.
#[derive(Debug, Clone)]
pub struct Plan {
    pub job_id: String,
    pub owner_id: String,
    pub bot_id: Uuid,
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub source_language: String,
    pub target_language: String,
    pub strategy: Strategy,
    pub terms: Vec<GlossaryTerm>,
}

/// Why a run could not finish. The cause stays in the log; the client only
/// receives the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// No provider is configured for this bot or this deployment.
    NoProvider,
    /// The provider failed.
    Model,
    /// The per-run cap stopped the run.
    Budget { cap_micro: i64, spent_micro: i64 },
}

impl EngineError {
    /// Machine-readable code sent to the client.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoProvider => "translation_provider_unavailable",
            Self::Model => "translation_failed",
            Self::Budget { .. } => "translation_budget_exceeded",
        }
    }
}

/// What one finished run produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunReport {
    pub segments: Vec<TranslatedSegment>,
    pub cost_micro: i64,
    pub latency_ms: i64,
}

pub(super) struct Session {
    pub(super) provider: Arc<dyn LLMProvider>,
    pub(super) model: String,
    pub(super) key: String,
}

/// Translates every pending segment of a draft in one response.
pub async fn translate(
    state: &Arc<AppState>,
    plan: &Plan,
    pending: &[PendingSegment],
    ledger: &mut CostLedger,
    pricing: &Pricing,
) -> Result<RunReport, EngineError> {
    let Some(session) = resolve(state, plan).await else {
        return Err(EngineError::NoProvider);
    };
    let started = Instant::now();
    let mut segments: Vec<TranslatedSegment> = Vec::with_capacity(pending.len());
    for group in batches(pending) {
        segments.extend(direct(&session, plan, &group, ledger, pricing).await?);
    }
    Ok(RunReport {
        segments,
        cost_micro: ledger.spent_micro(),
        latency_ms: elapsed_ms(&started),
    })
}

/// One batch answered without streaming, used by `translate` and by the
/// fallback for a segment the stream missed.
pub(super) async fn direct(
    session: &Session,
    plan: &Plan,
    group: &[&PendingSegment],
    ledger: &mut CostLedger,
    pricing: &Pricing,
) -> Result<Vec<TranslatedSegment>, EngineError> {
    let sources: Vec<String> = group.iter().map(|segment| segment.source.clone()).collect();
    let instruction =
        prompt::system_instruction(plan.strategy, &plan.source_language, &plan.target_language);
    let text = prompt::batch(&instruction, &plan.terms, &sources, 1);
    let raw = call_model(session, &text).await?;
    charge(ledger, pricing, text.chars().count(), raw.chars().count())?;
    let answers = prompt::parse_reply(&raw, group.len());
    let texts = apply_passes(session, plan, &sources, answers, ledger, pricing).await?;
    let mut segments: Vec<TranslatedSegment> = Vec::with_capacity(group.len());
    for (segment, answer) in group.iter().zip(texts.into_iter()) {
        match answer {
            Some(answer) => {
                segments.push(finish(session, plan, segment, answer, ledger, pricing).await?)
            }
            None => segments.push(unanswered(segment)),
        }
    }
    Ok(segments)
}

/// Runs the strategy's follow-up passes over one batch.
///
/// A segment a pass did not answer keeps the text it already had, so a partial
/// reply can never erase a translation that was there before.
pub(super) async fn apply_passes(
    session: &Session,
    plan: &Plan,
    sources: &[String],
    texts: Vec<Option<String>>,
    ledger: &mut CostLedger,
    pricing: &Pricing,
) -> Result<Vec<Option<String>>, EngineError> {
    let mut current = texts;
    for pass in plan.strategy.follow_up_passes() {
        let draft: Vec<String> = current.iter().flatten().cloned().collect();
        if draft.is_empty() {
            break;
        }
        let text = prompt::stage(pass, sources, &draft, 1);
        let raw = call_model(session, &text).await?;
        charge(ledger, pricing, text.chars().count(), raw.chars().count())?;
        let answers = prompt::parse_reply(&raw, draft.len());
        let mut index = 0usize;
        for slot in current.iter_mut() {
            if slot.is_none() {
                continue;
            }
            if let Some(answer) = answers.get(index).and_then(|answer| answer.clone()) {
                *slot = Some(answer);
            }
            index += 1;
        }
    }
    Ok(current)
}

/// Sanitises one translation, enforces the glossary on it and charges the retry
/// when the model skipped a term.
pub(super) async fn finish(
    session: &Session,
    plan: &Plan,
    segment: &PendingSegment,
    answer: String,
    ledger: &mut CostLedger,
    pricing: &Pricing,
) -> Result<TranslatedSegment, EngineError> {
    let mut target = sanitize::sanitize_text(&answer);
    let (enforced, mut report) = glossary::enforce(&segment.source, &target, &plan.terms);
    target = enforced;
    if !report.misses.is_empty() {
        let follow_up = prompt::correction(&[segment.source.clone()], 1, &report.misses);
        let retry = call_model(session, &follow_up).await?;
        charge(
            ledger,
            pricing,
            follow_up.chars().count(),
            retry.chars().count(),
        )?;
        let answers = prompt::parse_reply(&retry, 1);
        if let Some(retry_text) = answers.into_iter().next().flatten() {
            let retried = sanitize::sanitize_text(&retry_text);
            let (retried, retry_report) = glossary::enforce(&segment.source, &retried, &plan.terms);
            if retry_report.misses.len() < report.misses.len() {
                target = retried;
                report = retry_report;
            }
        }
    }
    Ok(TranslatedSegment {
        id: segment.id.clone(),
        position: segment.position,
        target,
        status: status::TRANSLATED.to_string(),
        glossary_hits: report.applied,
        glossary_misses: report.misses,
    })
}

/// The placeholder for a segment the model never answered.
fn unanswered(segment: &PendingSegment) -> TranslatedSegment {
    TranslatedSegment {
        id: segment.id.clone(),
        position: segment.position,
        target: String::new(),
        status: status::PENDING.to_string(),
        glossary_hits: Vec::new(),
        glossary_misses: Vec::new(),
    }
}

async fn call_model(session: &Session, prompt_text: &str) -> Result<String, EngineError> {
    session
        .provider
        .generate(prompt_text, &Value::Null, &session.model, &session.key)
        .await
        .map_err(|error| {
            log::warn!("translation: model call failed: {error}");
            EngineError::Model
        })
}

fn charge(
    ledger: &mut CostLedger,
    pricing: &Pricing,
    input_chars: usize,
    output_chars: usize,
) -> Result<(), EngineError> {
    let cost = pricing.estimate_micro(input_chars, output_chars);
    ledger.charge(cost).map_err(|breach| EngineError::Budget {
        cap_micro: breach.cap_micro,
        spent_micro: breach.spent_micro,
    })
}

pub(super) fn persist(state: &Arc<AppState>, plan: &Plan, segment: &TranslatedSegment) {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("translation: cannot reach the database to save a segment: {error}");
            return;
        }
    };
    if let Err(error) = store::save_translation(&mut conn, &plan.job_id, segment) {
        log::warn!(
            "translation: segment {} could not be saved: {error}",
            segment.id
        );
    }
}

/// Splits the pending segments into the batches one call carries.
pub(super) fn batches(pending: &[PendingSegment]) -> Vec<Vec<&PendingSegment>> {
    let mut groups: Vec<Vec<&PendingSegment>> = Vec::new();
    let mut current: Vec<&PendingSegment> = Vec::new();
    let mut chars = 0usize;
    for segment in pending {
        let size = segment.source.chars().count();
        if !current.is_empty()
            && (current.len() >= MAX_BATCH_SEGMENTS || chars + size > MAX_BATCH_CHARS)
        {
            groups.push(std::mem::take(&mut current));
            chars = 0;
        }
        chars += size;
        current.push(segment);
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// Resolves the provider for this plan: the bot's own configuration first, the
/// deployment default second. No key or host is ever hardcoded.
pub(super) async fn resolve(state: &Arc<AppState>, plan: &Plan) -> Option<Session> {
    let resolved = crate::core::bot::pipeline::enriched_llm::resolve_bot_llm_provider(
        state,
        plan.bot_id,
        plan.user_id,
        plan.session_id,
        "auto",
    )
    .await
    .ok()
    .flatten()
    .or_else(|| {
        state.llm_provider.clone().map(|provider| {
            // #3243 — Settings → Model, never `LLM_MODEL`/`LLM_KEY`.
            let model = botcore::config::llm_model();
            let key = botcore::config::llm_key();
            (provider, model, key)
        })
    });
    resolved.map(|(provider, model, key)| Session {
        provider,
        model,
        key,
    })
}

pub(super) fn elapsed_ms(started: &Instant) -> i64 {
    i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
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
}
