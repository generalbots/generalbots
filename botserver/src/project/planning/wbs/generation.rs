//! Transactional WBS generation, retry and resumable batches (#4289).
//!
//! The Goals suggestion contract is adapted here: prose/fenced JSON is
//! extracted conservatively, every field is validated before scheduling,
//! malformed or interrupted responses leave the last valid draft untouched,
//! and batches are bounded by the existing WBS/import limits with no silent
//! truncation.

use super::errors::oversized_validation;
pub use super::errors::GenerationFailure;
use super::parse::parse_raw_tasks;
use super::structure::{recalculate_wbs_codes, validate_wbs};
use super::types::*;
use super::{MAX_WBS_TASKS, WBS_BATCH_SIZE};

/// Parses and validates a complete generated WBS without mutating any draft.
pub fn parse_generated_tasks(raw: &str, seed: &str) -> Result<Vec<PlanningTask>, GenerationFailure> {
    let mut tasks = parse_raw_tasks(raw, seed, &[])?;
    recalculate_wbs_codes(&mut tasks);
    let validation = validate_wbs(&tasks);
    if !validation.valid {
        return Err(GenerationFailure::Validation(validation));
    }
    Ok(tasks)
}

/// Replaces `tasks` only when the model output parses and validates. Any
/// malformed, oversized or invalid response preserves the previous valid
/// draft exactly (no fake work packages are inserted as a fallback).
pub fn apply_generated_tasks(
    tasks: &mut Vec<PlanningTask>,
    raw: &str,
    seed: &str,
) -> Result<WbsValidation, GenerationFailure> {
    let mut candidate = parse_raw_tasks(raw, seed, tasks)?;
    if candidate.len() > MAX_WBS_TASKS {
        return Err(GenerationFailure::Validation(oversized_validation(
            candidate.len(),
        )));
    }
    recalculate_wbs_codes(&mut candidate);
    let validation = validate_wbs(&candidate);
    if !validation.valid {
        return Err(GenerationFailure::Validation(validation));
    }
    *tasks = candidate;
    Ok(validate_wbs(tasks))
}

/// Versioned, resumable generation state. `tasks` is always the last valid
/// draft; rejected batches, malformed output and interruptions never mutate it.
#[derive(Debug, Clone)]
pub struct ResumableWbsDraft {
    pub seed: String,
    pub inputs: PlanningInputs,
    pub tasks: Vec<PlanningTask>,
    pub revision: u32,
    pub batch_size: usize,
    pub next_batch: usize,
    pub accepted_batches: usize,
    pub attempts: u32,
    pub completed: bool,
    pub last_error: Option<String>,
}

impl ResumableWbsDraft {
    pub fn new(seed: &str, inputs: PlanningInputs) -> Self {
        Self {
            seed: seed.to_string(),
            inputs,
            tasks: Vec::new(),
            revision: 0,
            batch_size: WBS_BATCH_SIZE as usize,
            next_batch: 0,
            accepted_batches: 0,
            attempts: 0,
            completed: false,
            last_error: None,
        }
    }

    pub fn from_last_valid(seed: &str, inputs: PlanningInputs, tasks: Vec<PlanningTask>) -> Self {
        let mut draft = Self::new(seed, inputs);
        draft.tasks = tasks;
        draft.revision = 1;
        draft
    }

    pub fn last_valid_tasks(&self) -> &[PlanningTask] {
        &self.tasks
    }

    pub fn accept_batch(
        &mut self,
        batch_index: usize,
        raw: &str,
    ) -> Result<WbsValidation, GenerationFailure> {
        if batch_index != self.accepted_batches {
            let failure = GenerationFailure::BatchOutOfOrder {
                expected: self.accepted_batches,
                got: batch_index,
            };
            self.last_error = Some(failure.code().to_string());
            return Err(failure);
        }
        let outcome = (|| -> Result<(Vec<PlanningTask>, WbsValidation), GenerationFailure> {
            let parsed = parse_raw_tasks(raw, &self.seed, &self.tasks)?;
            let mut candidate = self.tasks.clone();
            candidate.extend(parsed);
            if candidate.len() > MAX_WBS_TASKS {
                return Err(GenerationFailure::Validation(oversized_validation(
                    candidate.len(),
                )));
            }
            recalculate_wbs_codes(&mut candidate);
            let validation = validate_wbs(&candidate);
            if !validation.valid {
                return Err(GenerationFailure::Validation(validation));
            }
            Ok((candidate, validation))
        })();
        match outcome {
            Ok((candidate, validation)) => {
                self.tasks = candidate;
                self.accepted_batches = self.accepted_batches.saturating_add(1);
                self.next_batch = self.accepted_batches;
                self.revision = self.revision.saturating_add(1);
                self.last_error = None;
                Ok(validation)
            }
            Err(failure) => {
                self.last_error = Some(failure.code().to_string());
                Err(failure)
            }
        }
    }

    /// Marks an interrupted request without touching the last valid draft.
    pub fn mark_interrupted(&mut self) {
        self.last_error = Some(GenerationFailure::Interrupted.code().to_string());
        self.completed = false;
    }

    pub fn retry_batch<F>(
        &mut self,
        max_attempts: u32,
        mut fetch: F,
    ) -> Result<WbsValidation, GenerationFailure>
    where
        F: FnMut(usize, u32) -> Result<String, GenerationFailure>,
    {
        let mut last_failure = GenerationFailure::Interrupted;
        for attempt in 1..=max_attempts.max(1) {
            self.attempts = self.attempts.saturating_add(1);
            let batch = self.next_batch;
            match fetch(batch, attempt) {
                Ok(raw) => match self.accept_batch(batch, &raw) {
                    Ok(validation) => return Ok(validation),
                    Err(failure) => last_failure = failure,
                },
                Err(failure) => {
                    self.last_error = Some(failure.code().to_string());
                    last_failure = failure;
                }
            }
        }
        Err(last_failure)
    }

    pub fn complete(&mut self) {
        self.completed = true;
    }
}

pub trait BatchWorkPlanProvider {
    fn generate_batch(
        &self,
        seed: &str,
        inputs: &PlanningInputs,
        batch: usize,
    ) -> Result<String, GenerationFailure>;
}

/// Runs bounded provider batches into `draft`; retries malformed/interrupted
/// batches and keeps the draft's last valid tasks on failure.
pub fn run_provider_batches(
    provider: &dyn BatchWorkPlanProvider,
    draft: &mut ResumableWbsDraft,
    max_batches: usize,
) -> Result<(), GenerationFailure> {
    let bound = max_batches.clamp(1, (MAX_WBS_TASKS / WBS_BATCH_SIZE as usize).max(1));
    for _ in 0..bound {
        let seed = draft.seed.clone();
        let inputs = draft.inputs.clone();
        let outcome = draft.retry_batch(2, |next, _| provider.generate_batch(&seed, &inputs, next));
        let validation = outcome?;
        if !validation.resumable || draft.tasks.len() >= MAX_WBS_TASKS {
            draft.complete();
            return Ok(());
        }
    }
    draft.complete();
    Ok(())
}
