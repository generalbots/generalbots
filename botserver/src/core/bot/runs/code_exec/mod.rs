//! Programmatic tool calling and code execution (#3097, TS-11).
//!
//! The model does not have to narrate one tool call at a time. For a task that
//! repeats — "loop over these items, call the tool, summarize" — it emits one
//! short program in the `gbcode/1` language ([`program`]), and the run engine
//! executes that program as a single step:
//!
//! 1. **Parse and bound.** [`program::parse`] validates the envelope before
//!    anything runs, so an oversized or malformed program is refused with an
//!    explicit message instead of being half-executed.
//! 2. **Consent, then dispatch.** Every tool call in the loop is checked
//!    against the session's stored consent grants first ([`consent`]). A call
//!    the session has no grant for never reaches a backend and is recorded as a
//!    refusal, exactly like any other command refusal. A code execution never
//!    raises a consent card: only an existing grant lets a call through.
//! 3. **Run in a sandbox.** The accepted call becomes one [`SandboxCommand`]
//!    executed through the shared [`crate::core::sandbox::SandboxRegistry`], so
//!    the guard, the allowlist, the isolation contract and the "no silent
//!    fallback" rule of #3093 hold unchanged. A tool name outside the shared
//!    allowlist is refused by that guard with the same text on every backend.
//! 4. **Account for it.** VM-seconds and output characters of every call count
//!    against the run's caps ([`budget`]); a run over its cap stops with the
//!    existing explicit message and the partial trace is still persisted.
//! 5. **Only the final result returns.** The loop's per-call output never
//!    reaches the conversation; [`CodeExecOutcome::summary`] is the only text
//!    the caller hands back. Everything else lands in the auditable [`trace`]
//!    on the run timeline.
//!
//! The trace is one append-only frame per tool call plus one summary frame on
//! the existing `run_events` log ([`crate::core::bot::runs::store::append`]),
//! sequenced by the same `botevents` pipeline the chat turns use — a second
//! pipeline would mint duplicate sequence numbers and silently drop frames.
//! No new table and no Diesel `table!` is required: `run_events` already models
//! the timeline.
//!
//! ## Errors
//!
//! Nothing in this module panics. A parse failure, a missing registry, an
//! unavailable pool or a rejected frame is reported through the outcome or
//! logged, and every operator-facing detail passes through the production
//! sanitizer before it is stored.

pub mod budget;
pub mod consent;
pub mod dispatch;
pub mod ledger;
pub mod program;
pub mod record;
pub mod runner;
pub mod trace;

pub use budget::CodeBudget;
pub use consent::{default_gate, CallRequest, GrantDecision, GrantGate};
pub use dispatch::{command_for, MAX_ARGV_CHARS};
pub use ledger::{elapsed_ms, record_call, record_trace, registry};
pub use program::{parse, render, resolve_args, CodeProgram, ProgramError, ToolCall, LANGUAGE};
pub use record::record_for;
pub use runner::{run_code_exec, CodeExecOutcome, CodeStep, TOOL};
pub use trace::{
    append_call, append_empty, append_trace, call_detail, code_trace_counts, pending_call,
    pending_empty, pending_trace, redact_args, CallOutcome, CallRecord, CodeStatus, CodeTrace,
    CODE_EXEC_CALL_EVENT, CODE_EXEC_EVENT,
};
