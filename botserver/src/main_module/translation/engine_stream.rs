//! Streaming translation runs (#3096).
//!
//! The reviewer watches a draft fill in instead of waiting for one big answer:
//! each numbered line the provider streams is sanitised, glossary-enforced,
//! persisted and pushed to the browser. The run carries on through a line the
//! provider never sent and stops the moment the run's cost cap is reached, so
//! the stream is a real progress channel and not a decoration.

use std::sync::Arc;
use std::time::Instant;

use botcore::shared::state::AppState;
use serde::Serialize;
use serde_json::Value;

use super::budget::CostLedger;
use super::budget::Pricing;
use super::engine::{
    apply_passes, batches, direct, elapsed_ms, finish, persist, resolve, EngineError,
    PendingSegment, Plan, TranslatedSegment,
};
use super::prompt;
use super::store;
use super::store_spend;
use super::types::run_state;
use super::{job, store_job};

/// Budget position, streamed so the client can show what a run is costing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BudgetState {
    pub cap_micro: i64,
    pub spent_micro: i64,
}

/// End of a streamed run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunSummary {
    pub translated: usize,
    pub pending: usize,
    pub cost_micro: i64,
    pub latency_ms: i64,
}

/// One frame of the streamed run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEvent {
    Segment(TranslatedSegment),
    Budget(BudgetState),
    Failed(String),
    Done(RunSummary),
}

/// Receiver the HTTP layer polls to build server-sent events.
pub type StreamReceiver = tokio::sync::mpsc::Receiver<StreamEvent>;

/// Streams a run, persisting each segment as it arrives. The returned receiver
/// ends when the run finishes or fails.
pub async fn run_stream(
    state: Arc<AppState>,
    plan: Plan,
    pending: Vec<PendingSegment>,
    ledger: CostLedger,
    pricing: Pricing,
) -> StreamReceiver {
    let (sender, receiver) = tokio::sync::mpsc::channel::<StreamEvent>(16);
    let failure = sender.clone();
    let owner_id = plan.owner_id.clone();
    let job_id = plan.job_id.clone();
    let mut ledger = ledger;
    tokio::spawn(async move {
        let outcome = drive(state.clone(), plan, pending, &mut ledger, pricing, sender).await;
        let cost_micro = ledger.spent_micro();
        settle(&state, &owner_id, &job_id, &outcome, cost_micro);
        if let Err(error) = outcome {
            let _ = failure
                .send(StreamEvent::Failed(error.code().to_string()))
                .await;
        }
    });
    receiver
}

/// Records how a streamed run ended, so a status request after the stream
/// closed reports the state the engine reached instead of `running` forever.
/// The cost already incurred (even by a failed or cancelled run that persisted
/// some segments) is charged to the draft and to the caller's daily ledger,
/// exactly like the non-streaming route.
fn settle(
    state: &Arc<AppState>,
    owner_id: &str,
    job_id: &str,
    outcome: &Result<(), EngineError>,
    cost_micro: i64,
) {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("translation: cannot reach the database to settle the run: {error}");
            return;
        }
    };
    if cost_micro > 0 {
        if let Err(error) = store::add_job_cost(&mut conn, job_id, cost_micro) {
            log::warn!("translation: run cost could not be charged to the draft: {error}");
        }
        if let Err(error) = store_spend::charge_spend(&mut conn, owner_id, cost_micro) {
            log::warn!("translation: run cost could not be charged to spend: {error}");
        }
    }
    let settled = match outcome {
        Ok(()) => store_job::mark_done(&mut conn, owner_id, job_id),
        Err(error) => {
            let reason = job::reason_from_engine(error);
            store_job::mark_failed(
                &mut conn,
                owner_id,
                job_id,
                reason,
                job::failure_message(reason),
            )
        }
    };
    if let Err(error) = settled {
        log::warn!("translation: run state could not be settled: {error}");
    }
}

/// True once a cancel landed while the stream was producing segments. A
/// cancelled run stops before writing the next segment back.
fn is_cancelled(state: &Arc<AppState>, owner_id: &str, job_id: &str) -> bool {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("translation: cannot check run state: {error}");
            return false;
        }
    };
    match store_job::load_state(&mut conn, owner_id, job_id) {
        Ok(Some(current)) => current == run_state::CANCELLED,
        Ok(None) => true,
        Err(error) => {
            log::warn!("translation: run state check failed: {error}");
            false
        }
    }
}

async fn drive(
    state: Arc<AppState>,
    plan: Plan,
    pending: Vec<PendingSegment>,
    ledger: &mut CostLedger,
    pricing: Pricing,
    sender: tokio::sync::mpsc::Sender<StreamEvent>,
) -> Result<(), EngineError> {
    let Some(session) = resolve(&state, &plan).await else {
        return Err(EngineError::NoProvider);
    };
    let started = Instant::now();
    let mut translated = 0usize;
    for group in batches(&pending) {
        if is_cancelled(&state, &plan.owner_id, &plan.job_id) {
            return Ok(());
        }
        let sources: Vec<String> = group.iter().map(|segment| segment.source.clone()).collect();
        let instruction =
            prompt::system_instruction(plan.strategy, &plan.source_language, &plan.target_language);
        let text = prompt::batch(&instruction, &plan.terms, &sources, 1);
        let (model_sender, mut model_receiver) = tokio::sync::mpsc::channel::<String>(32);
        let provider = session.provider.clone();
        let model = session.model.clone();
        let key = session.key.clone();
        let prompt_text = text.clone();
        let call = tokio::spawn(async move {
            provider
                .generate_stream(&prompt_text, &Value::Null, model_sender, &model, &key, None)
                .await
        });
        let mut answered = vec![false; group.len()];
        let mut texts: Vec<Option<String>> = vec![None; group.len()];
        let mut buffer = String::new();
        while let Some(chunk) = model_receiver.recv().await {
            buffer.push_str(&chunk);
            // A completed line is a finished segment: sanitise, enforce the
            // glossary, persist and hand it to the browser.
            while let Some(newline) = buffer.find('\n') {
                let line: String = buffer[..newline].trim().to_string();
                buffer.drain(..=newline);
                let Some((index, translation)) = prompt::parse_line(&line) else {
                    continue;
                };
                if index >= group.len() || answered[index] {
                    continue;
                }
                answered[index] = true;
                let segment = finish(
                    &session,
                    &plan,
                    group[index],
                    translation.clone(),
                    &mut *ledger,
                    &pricing,
                )
                .await?;
                if is_cancelled(&state, &plan.owner_id, &plan.job_id) {
                    return Ok(());
                }
                texts[index] = Some(translation);
                persist(&state, &plan, &segment);
                translated += 1;
                let _ = sender.send(StreamEvent::Segment(segment)).await;
            }
        }
        let _ = call.await;
        // The last line of a reply rarely ends with a newline.
        let tail = buffer.trim().to_string();
        if let Some((index, translation)) = prompt::parse_line(&tail) {
            if index < group.len() && !answered[index] {
                answered[index] = true;
                let segment = finish(
                    &session,
                    &plan,
                    group[index],
                    translation,
                    &mut *ledger,
                    &pricing,
                )
                .await?;
                if is_cancelled(&state, &plan.owner_id, &plan.job_id) {
                    return Ok(());
                }
                persist(&state, &plan, &segment);
                translated += 1;
                let _ = sender.send(StreamEvent::Segment(segment)).await;
            }
        }
        // A segment the stream never produced is translated on its own, so a
        // partial reply cannot leave a hole in the draft.
        let missing: Vec<&PendingSegment> = group
            .iter()
            .zip(answered.iter())
            .filter(|(_, answered)| !**answered)
            .map(|(segment, _)| *segment)
            .collect();
        if !missing.is_empty() {
            for segment in direct(&session, &plan, &missing, &mut *ledger, &pricing).await? {
                if is_cancelled(&state, &plan.owner_id, &plan.job_id) {
                    return Ok(());
                }
                persist(&state, &plan, &segment);
                translated += 1;
                let _ = sender.send(StreamEvent::Segment(segment)).await;
            }
        }
        // The strategy's follow-up passes run over the whole batch; each segment
        // whose text changed is sent again, so the review table ends on the
        // text the chosen strategy promised.
        let refined =
            apply_passes(&session, &plan, &sources, texts, &mut *ledger, &pricing).await?;
        for (segment, answer) in group.iter().zip(refined.into_iter()) {
            let Some(answer) = answer else {
                continue;
            };
            let segment =
                finish(&session, &plan, segment, answer, &mut *ledger, &pricing).await?;
            if is_cancelled(&state, &plan.owner_id, &plan.job_id) {
                return Ok(());
            }
            persist(&state, &plan, &segment);
            let _ = sender.send(StreamEvent::Segment(segment)).await;
        }
        let _ = sender
            .send(StreamEvent::Budget(BudgetState {
                cap_micro: ledger.cap_micro(),
                spent_micro: ledger.spent_micro(),
            }))
            .await;
    }
    let cost_micro = ledger.spent_micro();
    let _ = sender
        .send(StreamEvent::Done(RunSummary {
            translated,
            pending: pending.len().saturating_sub(translated),
            cost_micro,
            latency_ms: elapsed_ms(&started),
        }))
        .await;
    Ok(())
}
