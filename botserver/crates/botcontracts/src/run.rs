//! Durable Vibe run and terminal delivery contracts (#4566).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Pending,
    Running,
    AwaitingApproval,
    Succeeded,
    Failed,
    Cancelled,
    OutcomeUnknown,
}

impl RunState {
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }

    #[must_use]
    pub fn is_live(self) -> bool {
        matches!(self, Self::Pending | Self::Running | Self::AwaitingApproval)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurableRun {
    pub run_id: String,
    pub tenant_id: String,
    pub project_id: String,
    pub environment: String,
    pub state: RunState,
    pub executor_owner: Option<String>,
    pub executor_generation: u64,
    pub idempotency_key: String,
    pub last_sequence: u64,
    pub outcome: Option<String>,
    pub updated_at_ms: i64,
}

impl DurableRun {
    #[must_use]
    pub fn fence_matches(&self, owner: &str, generation: u64) -> bool {
        self.executor_owner.as_deref() == Some(owner) && self.executor_generation == generation
    }

    pub fn assign_executor(&mut self, owner: &str, generation: u64, now_ms: i64) -> Result<(), String> {
        if self.state.is_terminal() {
            return Err("terminal run cannot be reassigned".to_string());
        }
        if owner.trim().is_empty() || generation == 0 {
            return Err("executor owner and generation are required".to_string());
        }
        self.executor_owner = Some(owner.to_string());
        self.executor_generation = generation;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    pub fn apply_event(&mut self, event: &RunEventRecord) -> Result<(), String> {
        if event.run_id != self.run_id {
            return Err("run event belongs to another run".to_string());
        }
        if event.sequence <= self.last_sequence {
            return Ok(());
        }
        if event.sequence != self.last_sequence + 1 {
            return Err(format!(
                "run event sequence gap: expected {}, got {}",
                self.last_sequence + 1,
                event.sequence
            ));
        }
        self.last_sequence = event.sequence;
        self.updated_at_ms = event.created_at_ms;
        match event.event_type.as_str() {
            "run.completed" => self.state = RunState::Succeeded,
            "run.failed" => self.state = RunState::Failed,
            "run.cancelled" => self.state = RunState::Cancelled,
            "run.outcome_unknown" => {
                self.state = RunState::OutcomeUnknown;
                self.outcome = Some(event.payload.clone());
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunEventRecord {
    pub event_id: String,
    pub run_id: String,
    pub sequence: u64,
    pub event_type: String,
    pub payload: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalChunk {
    pub session_id: String,
    pub offset: u64,
    pub data: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalResume {
    pub session_id: String,
    pub requested_offset: u64,
    pub oldest_offset: u64,
    pub next_offset: u64,
    pub chunks: Vec<TerminalChunk>,
    pub gap: bool,
}

/// Recover an interrupted run on host loss. Non-idempotent ambiguous work is
/// explicitly marked unknown; safe operations can be retried after fencing.
#[must_use]
pub fn recover_interrupted_run(
    run: &DurableRun,
    old_owner: &str,
    old_generation: u64,
    new_owner: Option<&str>,
    new_generation: u64,
    non_idempotent_in_flight: bool,
    now_ms: i64,
) -> DurableRun {
    if !run.fence_matches(old_owner, old_generation) || !run.state.is_live() {
        return run.clone();
    }
    let mut recovered = run.clone();
    if non_idempotent_in_flight {
        recovered.state = RunState::OutcomeUnknown;
        recovered.outcome = Some("executor disappeared during non-idempotent operation".to_string());
        recovered.executor_owner = None;
    } else if let Some(owner) = new_owner {
        recovered.executor_owner = Some(owner.to_string());
        recovered.executor_generation = new_generation;
        recovered.state = RunState::Running;
    } else {
        recovered.state = RunState::Pending;
        recovered.executor_owner = None;
    }
    recovered.updated_at_ms = now_ms;
    recovered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_non_idempotent_run_is_outcome_unknown_not_ignored() {
        let run = DurableRun {
            run_id: "run-1".to_string(),
            tenant_id: "t1".to_string(),
            project_id: "p1".to_string(),
            environment: "prod".to_string(),
            state: RunState::Running,
            executor_owner: Some("host-a".to_string()),
            executor_generation: 7,
            idempotency_key: "idem".to_string(),
            last_sequence: 4,
            outcome: None,
            updated_at_ms: 100,
        };
        let recovered = recover_interrupted_run(&run, "host-a", 7, Some("host-c"), 8, true, 200);
        assert_eq!(recovered.state, RunState::OutcomeUnknown);
        let safe = recover_interrupted_run(&run, "host-a", 7, Some("host-c"), 8, false, 200);
        assert_eq!(safe.state, RunState::Running);
        assert_eq!(safe.executor_owner.as_deref(), Some("host-c"));
    }

    #[test]
    fn run_events_are_gap_free() {
        let mut run = DurableRun {
            run_id: "run-2".to_string(),
            tenant_id: "t1".to_string(),
            project_id: "p1".to_string(),
            environment: "prod".to_string(),
            state: RunState::Running,
            executor_owner: None,
            executor_generation: 0,
            idempotency_key: "idem".to_string(),
            last_sequence: 0,
            outcome: None,
            updated_at_ms: 0,
        };
        let gap = RunEventRecord {
            event_id: "e2".to_string(),
            run_id: "run-2".to_string(),
            sequence: 2,
            event_type: "run.log".to_string(),
            payload: String::new(),
            created_at_ms: 1,
        };
        assert!(run.apply_event(&gap).is_err());
        let first = RunEventRecord {
            event_id: "e1".to_string(),
            run_id: "run-2".to_string(),
            sequence: 1,
            event_type: "run.log".to_string(),
            payload: String::new(),
            created_at_ms: 1,
        };
        assert!(run.apply_event(&first).is_ok());
        assert!(run.apply_event(&gap).is_ok());
        assert_eq!(run.last_sequence, 2);
    }
}
