//! Cost accounting for a code-execution run (#3097).
//!
//! A code run spends against the same per-run caps a chat turn does
//! (**Settings → Limits**: `run-max-tokens` / `run-max-seconds`): the tokens the
//! collected output costs and the wall clock of the whole run. What is new here
//! is the VM-seconds: every tool call the program makes runs on a sandbox
//! backend, and that wall time is charged to the run and reported on the trace.
//!
//! When a cap is breached the run stops with the existing explicit message, so
//! the conversation sees the same "Run stopped — time cap reached (Ns; cap Ns)"
//! sentence the turn loop writes. The budget is checked *before* every call,
//! not after: a breach ends the loop without dispatching one more command.

use std::time::Instant;

use super::super::caps::{CapBreach, CapKind, RunBudget, RunCaps};

/// Mutable budget for one code execution.
#[derive(Debug)]
pub struct CodeBudget {
    caps: RunCaps,
    started: Instant,
    /// Sandbox wall time charged so far, in milliseconds: the VM-seconds.
    vm_ms: u64,
    /// Characters of collected output, the token estimate's input.
    chars: u64,
    /// Calls dispatched.
    calls: u64,
}

impl CodeBudget {
    /// Starts a budget with the run's caps.
    pub fn start(caps: RunCaps) -> Self {
        Self {
            caps,
            started: Instant::now(),
            vm_ms: 0,
            chars: 0,
            calls: 0,
        }
    }

    /// Charges one tool call: its wall time as VM-seconds and the size of what
    /// came back as tokens.
    pub fn observe_call(&mut self, duration_ms: u64, summary_chars: usize) {
        self.calls = self.calls.saturating_add(1);
        self.vm_ms = self.vm_ms.saturating_add(duration_ms);
        self.chars = self
            .chars
            .saturating_add(u64::try_from(summary_chars).unwrap_or(u64::MAX));
    }

    /// Sandbox wall time charged, in whole seconds: the VM-seconds.
    pub fn vm_seconds(&self) -> u64 {
        self.vm_ms.div_ceil(1_000)
    }

    /// Milliseconds the run's cap still allows, or `None` when it is unlimited.
    /// A sandbox command never gets a deadline longer than the run has left.
    pub fn remaining_ms(&self) -> Option<u64> {
        let limit = self.caps.max_seconds;
        if limit == 0 {
            return None;
        }
        let elapsed = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let left_ms = limit.saturating_mul(1_000).saturating_sub(elapsed);
        Some(left_ms)
    }

    /// The first breached cap, tokens before seconds. The seconds limb counts
    /// the run's wall clock — which includes the sandbox's — so a long sandbox
    /// command can never outlive the cap that was supposed to bound it.
    pub fn check(&self) -> Option<CapBreach> {
        let tokens = self.observed_tokens();
        if self.caps.max_tokens > 0 && tokens >= self.caps.max_tokens {
            return Some(CapBreach {
                kind: CapKind::Tokens,
                limit: self.caps.max_tokens,
                observed: tokens,
            });
        }
        let seconds = u64::try_from(self.started.elapsed().as_secs()).unwrap_or(u64::MAX);
        if self.caps.max_seconds > 0 && seconds >= self.caps.max_seconds {
            return Some(CapBreach {
                kind: CapKind::Seconds,
                limit: self.caps.max_seconds,
                observed: seconds,
            });
        }
        None
    }

    /// Why the run must stop, in the words the run engine already writes. A
    /// capped run stops mid-loop and the partial trace is still persisted.
    pub fn stopped_message(&self) -> Option<String> {
        self.check()
            .as_ref()
            .map(|breach| format!("Run stopped — {}.", RunBudget::describe(breach)))
    }

    /// Approximate tokens: the same four-characters-per-token rule the turn
    /// loop uses, so a code run and a turn report one vocabulary.
    pub fn observed_tokens(&self) -> u64 {
        self.chars.div_ceil(4)
    }

    /// The caps this run spends against.
    pub fn caps(&self) -> RunCaps {
        self.caps
    }

    /// Calls dispatched so far.
    pub fn calls(&self) -> u64 {
        self.calls
    }
}

#[cfg(test)]
mod tests {
    use super::CodeBudget;
    use crate::core::bot::runs::caps::{CapBreach, CapKind, RunBudget, RunCaps};

    #[test]
    fn an_unlimited_run_never_stops() {
        let mut budget = CodeBudget::start(RunCaps::default());
        budget.observe_call(5_000, 100_000);
        budget.observe_call(5_000, 100_000);
        assert!(budget.stopped_message().is_none());
        assert!(budget.remaining_ms().is_none());
    }

    #[test]
    fn vm_seconds_and_calls_are_charged() {
        let mut budget = CodeBudget::start(RunCaps::default());
        budget.observe_call(1_500, 40);
        budget.observe_call(1_500, 40);
        assert_eq!(budget.calls(), 2);
        assert_eq!(budget.vm_seconds(), 3);
        assert_eq!(budget.observed_tokens(), 20);
    }

    #[test]
    fn a_token_cap_stops_with_the_existing_message() {
        let mut budget = CodeBudget::start(RunCaps {
            max_tokens: 10,
            max_seconds: 0,
        });
        budget.observe_call(10, 36);
        assert!(budget.stopped_message().is_none());
        budget.observe_call(10, 4);
        match budget.stopped_message() {
            Some(message) => {
                assert!(message.contains("Run stopped"), "{message}");
                assert!(message.contains("token cap reached"), "{message}");
            }
            None => assert!(false, "the token cap must trigger"),
        }
        match budget.check() {
            Some(breach) => {
                assert_eq!(breach.kind, CapKind::Tokens);
                assert_eq!(breach.observed, 10);
            }
            None => assert!(false, "the breach is reported"),
        }
    }

    #[test]
    fn the_remaining_budget_never_exceeds_the_cap() {
        let budget = CodeBudget::start(RunCaps {
            max_tokens: 0,
            max_seconds: 1,
        });
        match budget.remaining_ms() {
            Some(remaining) => assert!(remaining <= 1_000, "a command cannot outlive the run"),
            None => assert!(false, "a capped run has a budget"),
        }
        assert_eq!(budget.caps().max_seconds, 1);
    }

    #[test]
    fn a_time_breach_uses_the_turn_loops_wording() {
        let breach = CapBreach {
            kind: CapKind::Seconds,
            limit: 30,
            observed: 30,
        };
        let message = format!("Run stopped — {}.", RunBudget::describe(&breach));
        assert!(message.contains("time cap reached"), "{message}");
    }
}
