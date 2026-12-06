//! Classes, capacity and the bounds every local request is admitted under.
//!
//! The numbers are a policy, not a guess: the slot count must match what the
//! engine was started with (`--parallel`), so the launcher publishes it as
//! [`SLOTS_ENV`] and this module reads it. Everything else is an SLO knob the
//! operator can tune per deployment through the environment.

use std::time::Duration;

/// Environment variable with the engine's real slot count.
pub const SLOTS_ENV: &str = "GB_LLM_LOCAL_SLOTS";
/// Environment variable with the interactive queue bound.
pub const QUEUE_INTERACTIVE_ENV: &str = "GB_LLM_QUEUE_INTERACTIVE";
/// Environment variable with the agent/background queue bound.
pub const QUEUE_AGENT_ENV: &str = "GB_LLM_QUEUE_AGENT";
/// Environment variable with the interactive wait deadline in milliseconds.
pub const WAIT_INTERACTIVE_ENV: &str = "GB_LLM_WAIT_INTERACTIVE_MS";
/// Environment variable with the agent/background wait deadline in milliseconds.
pub const WAIT_AGENT_ENV: &str = "GB_LLM_WAIT_AGENT_MS";

/// The engine answers one generation at a time unless it was started with
/// `--parallel N`; 1 is therefore the only safe default.
const DEFAULT_SLOTS: usize = 1;
const DEFAULT_QUEUE_INTERACTIVE: usize = 64;
const DEFAULT_QUEUE_AGENT: usize = 32;
/// A person waiting for the first word: longer than this is a refusal, not a
/// wait.
const DEFAULT_WAIT_INTERACTIVE_MS: u64 = 20_000;
/// Agent and background work yields first: it is refused while chat still waits.
const DEFAULT_WAIT_AGENT_MS: u64 = 5_000;

/// Who is asking for the local engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkClass {
    /// A person waiting for the answer in chat.
    Interactive,
    /// Agent runs, titles, translation, repairs: work that can yield.
    Agent,
}

impl WorkClass {
    pub const COUNT: usize = 2;

    pub fn index(self) -> usize {
        match self {
            Self::Interactive => 0,
            Self::Agent => 1,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::Agent => "agent",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "interactive" => Some(Self::Interactive),
            "agent" | "background" => Some(Self::Agent),
            _ => None,
        }
    }
}

/// A request that entered the queue, or left it with a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueNotice {
    /// Sent once, when the request starts waiting. `depth` includes it.
    Waiting { class: WorkClass, depth: usize },
    /// Sent when the request finally holds a slot, with the time it waited.
    Admitted { class: WorkClass, waited_ms: u64 },
}

/// Bounds for the local engine. Built once from the environment; every value is
/// clamped to a usable minimum so a bad setting can never wedge the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionPolicy {
    slots: usize,
    queue_interactive: usize,
    queue_agent: usize,
    wait_interactive: Duration,
    wait_agent: Duration,
}

impl AdmissionPolicy {
    /// A policy with every value clamped to a usable minimum.
    pub fn new(
        slots: usize,
        queue_interactive: usize,
        queue_agent: usize,
        wait_interactive: Duration,
        wait_agent: Duration,
    ) -> Self {
        Self {
            slots: slots.max(1),
            queue_interactive: queue_interactive.max(1),
            queue_agent: queue_agent.max(1),
            wait_interactive: sane_wait(wait_interactive),
            wait_agent: sane_wait(wait_agent),
        }
    }

    /// The policy for this deployment, read from the environment.
    pub fn from_env() -> Self {
        Self::new(
            read_usize(SLOTS_ENV, DEFAULT_SLOTS),
            read_usize(QUEUE_INTERACTIVE_ENV, DEFAULT_QUEUE_INTERACTIVE),
            read_usize(QUEUE_AGENT_ENV, DEFAULT_QUEUE_AGENT),
            Duration::from_millis(read_u64(WAIT_INTERACTIVE_ENV, DEFAULT_WAIT_INTERACTIVE_MS)),
            Duration::from_millis(read_u64(WAIT_AGENT_ENV, DEFAULT_WAIT_AGENT_MS)),
        )
    }

    /// Generations the engine can run at once.
    pub fn slots(&self) -> usize {
        self.slots
    }

    /// Slots agent/background work may hold at the same time.
    ///
    /// One slot is kept for chat whenever the engine offers more than one; on a
    /// single-slot engine agents may use the slot only while the engine is
    /// idle (see the gate).
    pub fn agent_capacity(&self) -> usize {
        self.slots.saturating_sub(1)
    }

    /// Slots one named tenant may hold at the same time. A person never takes
    /// the whole engine, however many turns they send.
    pub fn tenant_cap(&self) -> usize {
        (self.slots / 2).max(1)
    }

    pub fn queue_limit(&self, class: WorkClass) -> usize {
        match class {
            WorkClass::Interactive => self.queue_interactive,
            WorkClass::Agent => self.queue_agent,
        }
    }

    pub fn wait(&self, class: WorkClass) -> Duration {
        match class {
            WorkClass::Interactive => self.wait_interactive,
            WorkClass::Agent => self.wait_agent,
        }
    }

    /// The refusal hint handed to a client whose queue is full.
    pub fn retry_after(&self, class: WorkClass) -> Duration {
        let hint = self.wait(class) / 4;
        if hint < Duration::from_millis(250) {
            Duration::from_millis(250)
        } else {
            hint
        }
    }
}

fn sane_wait(wait: Duration) -> Duration {
    if wait.as_millis() == 0 {
        Duration::from_millis(1)
    } else {
        wait
    }
}

fn read_usize(key: &str, default: usize) -> usize {
    match std::env::var(key) {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(value) if value > 0 => value,
            Ok(_) => {
                log::warn!("[llm_admission] {key}=0 is not usable; keeping {default}");
                default
            }
            Err(error) => {
                log::warn!("[llm_admission] {key}={raw} is not a number ({error}); keeping {default}");
                default
            }
        },
        Err(_) => default,
    }
}

fn read_u64(key: &str, default: u64) -> u64 {
    match std::env::var(key) {
        Ok(raw) => match raw.trim().parse::<u64>() {
            Ok(value) if value > 0 => value,
            Ok(_) => {
                log::warn!("[llm_admission] {key}=0 is not usable; keeping {default}");
                default
            }
            Err(error) => {
                log::warn!("[llm_admission] {key}={raw} is not a number ({error}); keeping {default}");
                default
            }
        },
        Err(_) => default,
    }
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;
