//! Durable Vibe run and terminal recovery adapter (#4566).

use std::collections::HashMap;
use std::sync::Mutex;

use botcontracts::run::{
    recover_interrupted_run, DurableRun, RunEventRecord, TerminalChunk, TerminalResume,
};

use crate::lock;

struct State {
    runs: HashMap<String, DurableRun>,
    events: HashMap<String, Vec<RunEventRecord>>,
    terminal: HashMap<String, Vec<TerminalChunk>>,
    terminal_retention_floor: HashMap<String, u64>,
}

pub struct RunCoordinator {
    state: Mutex<State>,
}

impl RunCoordinator {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                runs: HashMap::new(),
                events: HashMap::new(),
                terminal: HashMap::new(),
                terminal_retention_floor: HashMap::new(),
            }),
        }
    }

    pub fn register_run(&self, run: DurableRun) -> Result<(), String> {
        if run.run_id.trim().is_empty()
            || run.tenant_id.trim().is_empty()
            || run.project_id.trim().is_empty()
        {
            return Err("run, tenant and project are required".to_string());
        }
        lock(&self.state).runs.insert(run.run_id.clone(), run);
        Ok(())
    }

    pub fn assign_executor(
        &self,
        run_id: &str,
        owner: &str,
        generation: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut state = lock(&self.state);
        let run = state
            .runs
            .get_mut(run_id)
            .ok_or_else(|| "unknown run".to_string())?;
        run.assign_executor(owner, generation, now_ms)
    }

    /// Append a run event only with a gap-free sequence; duplicate event IDs
    /// are idempotent.
    pub fn append_event(
        &self,
        event_id: &str,
        run_id: &str,
        event_type: &str,
        payload: &str,
        now_ms: i64,
    ) -> Result<RunEventRecord, String> {
        let mut state = lock(&self.state);
        let existing = state
            .events
            .get(run_id)
            .and_then(|events| events.iter().find(|event| event.event_id.as_str() == event_id).cloned());
        if let Some(event) = existing {
            return Ok(event);
        }
        let next_sequence = state
            .runs
            .get(run_id)
            .ok_or_else(|| "unknown run".to_string())?
            .last_sequence
            + 1;
        let record = RunEventRecord {
            event_id: event_id.to_string(),
            run_id: run_id.to_string(),
            sequence: next_sequence,
            event_type: event_type.to_string(),
            payload: payload.to_string(),
            created_at_ms: now_ms,
        };
        {
            let run = state
                .runs
                .get_mut(run_id)
                .ok_or_else(|| "unknown run".to_string())?;
            run.apply_event(&record)?;
        }
        state
            .events
            .entry(run_id.to_string())
            .or_default()
            .push(record.clone());
        Ok(record)
    }

    pub fn resume_events(
        &self,
        tenant_id: &str,
        run_id: &str,
        after_sequence: u64,
        limit: usize,
    ) -> Result<Vec<RunEventRecord>, String> {
        let state = lock(&self.state);
        let run = state
            .runs
            .get(run_id)
            .ok_or_else(|| "unknown run".to_string())?;
        if run.tenant_id.as_str() != tenant_id {
            return Err("forbidden".to_string());
        }
        Ok(state
            .events
            .get(run_id)
            .map(|events| {
                events
                    .iter()
                    .filter(|event| event.sequence > after_sequence)
                    .take(limit.max(1))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn recover_host_loss(
        &self,
        run_id: &str,
        old_owner: &str,
        old_generation: u64,
        new_owner: Option<&str>,
        new_generation: u64,
        non_idempotent_in_flight: bool,
        now_ms: i64,
    ) -> Result<DurableRun, String> {
        let mut state = lock(&self.state);
        let run = state
            .runs
            .get(run_id)
            .ok_or_else(|| "unknown run".to_string())?;
        let recovered = recover_interrupted_run(
            run,
            old_owner,
            old_generation,
            new_owner,
            new_generation,
            non_idempotent_in_flight,
            now_ms,
        );
        state.runs.insert(run_id.to_string(), recovered.clone());
        Ok(recovered)
    }

    pub fn complete_run(
        &self,
        run_id: &str,
        owner: &str,
        generation: u64,
        event_type: &str,
        now_ms: i64,
    ) -> Result<(), String> {
        let state = lock(&self.state);
        let run = state
            .runs
            .get(run_id)
            .ok_or_else(|| "unknown run".to_string())?;
        if !run.fence_matches(owner, generation) {
            return Err("stale executor fence".to_string());
        }
        let next_event_id = format!("{run_id}:{}-{now_ms}", run.last_sequence + 1);
        drop(state);
        self.append_event(&next_event_id, run_id, event_type, "", now_ms)?;
        Ok(())
    }

    pub fn append_terminal_chunk(
        &self,
        session_id: &str,
        offset: u64,
        data: &str,
        now_ms: i64,
    ) -> Result<TerminalChunk, String> {
        let mut state = lock(&self.state);
        let chunks = state.terminal.entry(session_id.to_string()).or_default();
        if let Some(existing) = chunks.iter().find(|chunk| chunk.offset == offset) {
            return Ok(existing.clone());
        }
        let expected = chunks
            .last()
            .map(|chunk| chunk.offset + chunk.data.len() as u64)
            .unwrap_or(0);
        if offset != expected && offset != 0 {
            return Err(format!("terminal chunk offset gap: expected {expected}, got {offset}"));
        }
        let chunk = TerminalChunk {
            session_id: session_id.to_string(),
            offset,
            data: data.to_string(),
            created_at_ms: now_ms,
        };
        chunks.push(chunk.clone());
        Ok(chunk)
    }

    pub fn resume_terminal(
        &self,
        session_id: &str,
        requested_offset: u64,
    ) -> TerminalResume {
        let state = lock(&self.state);
        let chunks = state
            .terminal
            .get(session_id)
            .cloned()
            .unwrap_or_default();
        let oldest_offset = state
            .terminal_retention_floor
            .get(session_id)
            .copied()
            .unwrap_or_else(|| chunks.first().map(|chunk| chunk.offset).unwrap_or(0));
        let next_offset = chunks
            .last()
            .map(|chunk| chunk.offset + chunk.data.len() as u64)
            .unwrap_or(0);
        let gap = requested_offset < oldest_offset;
        let included: Vec<TerminalChunk> = if gap {
            chunks
        } else {
            chunks
                .into_iter()
                .filter(|chunk| chunk.offset >= requested_offset)
                .collect()
        };
        TerminalResume {
            session_id: session_id.to_string(),
            requested_offset,
            oldest_offset,
            next_offset,
            chunks: included,
            gap,
        }
    }

    pub fn set_terminal_retention_floor(&self, session_id: &str, oldest_offset: u64) {
        lock(&self.state)
            .terminal_retention_floor
            .insert(session_id.to_string(), oldest_offset);
    }

    #[must_use]
    pub fn run(&self, run_id: &str) -> Option<DurableRun> {
        lock(&self.state).runs.get(run_id).cloned()
    }
}

impl Default for RunCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcontracts::run::RunState;

    fn run(id: &str) -> DurableRun {
        DurableRun {
            run_id: id.to_string(),
            tenant_id: "t1".to_string(),
            project_id: "p1".to_string(),
            environment: "prod".to_string(),
            state: RunState::Running,
            executor_owner: Some("host-a".to_string()),
            executor_generation: 7,
            idempotency_key: format!("idem-{id}"),
            last_sequence: 0,
            outcome: None,
            updated_at_ms: 1,
        }
    }

    #[test]
    fn host_loss_recovers_or_marks_unknown_and_resumes_by_sequence() {
        let coordinator = RunCoordinator::new();
        coordinator.register_run(run("run-1")).unwrap_or_else(|e| panic!("{e}"));
        coordinator
            .append_event("e1", "run-1", "run.log", "hello", 10)
            .unwrap_or_else(|e| panic!("{e}"));
        let recovered = coordinator
            .recover_host_loss("run-1", "host-a", 7, Some("host-c"), 8, true, 20)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(recovered.state, RunState::OutcomeUnknown);
        let resumed = coordinator
            .resume_events("t1", "run-1", 0, 10)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(resumed.len(), 1);
        assert!(coordinator.resume_events("t2", "run-1", 0, 10).is_err());
    }

    #[test]
    fn terminal_output_resumes_from_offset_and_detects_gap() {
        let coordinator = RunCoordinator::new();
        coordinator
            .append_terminal_chunk("term-1", 0, "hello ", 1)
            .unwrap_or_else(|e| panic!("{e}"));
        coordinator
            .append_terminal_chunk("term-1", 6, "world", 2)
            .unwrap_or_else(|e| panic!("{e}"));
        let resume = coordinator.resume_terminal("term-1", 6);
        assert_eq!(resume.next_offset, 11);
        assert_eq!(resume.chunks.len(), 1);
        assert!(!resume.gap);
        coordinator.set_terminal_retention_floor("term-1", 6);
        let gap = coordinator.resume_terminal("term-1", 0);
        assert!(gap.gap);
    }
}
