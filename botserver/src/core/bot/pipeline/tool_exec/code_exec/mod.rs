//! Programmatic tool calling from a chat turn (#3097, TS-11).
//!
//! The model normally narrates one tool call at a time. For a task that repeats
//! — "run this with each of these items, then summarize" — it sends **one short
//! program** instead: a `gbcode/1` envelope with the loop `items`, the `calls`
//! made per item, the `item_var` for `${item.field}` placeholders and a
//! `summary` template. `code_exec` executes that program as one turn step.
//!
//! The contract, in the order the entry point applies it:
//!
//! 1. **Parse and bound** ([`plan`]) — the envelope, the language, ≤100 items,
//!    ≤8 calls, ≤16 arguments per call, ≤24 dispatches per turn, a bounded
//!    source and summary. A malformed or oversized program is refused with its
//!    own typed code (`invalid_program`, `program_too_large`) and is never
//!    half-executed.
//! 2. **Authorize every call** ([`gate`]) — the tool must already be associated
//!    with the session, the same `USE TOOL` association the single tool-call
//!    path enforces. A call without an association is a typed refusal
//!    (`tool_not_associated`) and never reaches a backend. A program cannot
//!    widen what the conversation was given.
//! 3. **Run on the sandbox** ([`run`]) — the admitted call becomes one
//!    `SandboxCommand` executed through the shared `SandboxRegistry`, so the
//!    guard, the allowlist, the isolation contract and the "no silent fallback"
//!    rule of #3093 are unchanged. Each step is appended to the run timeline by
//!    the same sandbox ledger the `sandbox_exec` tool uses.
//! 4. **Bound the cost** — a call's deadline never outlives the program's
//!    wall-clock budget ([`plan::PROGRAM_BUDGET_MS`]) nor exceeds
//!    [`plan::MAX_CALL_MS`]; an expired sandbox deadline is the typed
//!    `sandbox_timeout`, a spent program budget stops the loop with
//!    `budget_exhausted`, and a call that never ran is reported as `skipped`
//!    instead of disappearing.
//! 5. **Return structure, never a stream** ([`report`]) — the model reads one
//!    JSON document with a typed `code`, exit status, duration, truncation flag
//!    and a *bounded* stdout/stderr window per call; it never receives raw
//!    process output. The person reads one headline line.
//!
//! This is the chat-facing entry point. The run engine's own loop
//! ([`crate::core::bot::runs::code_exec`]) shares the envelope parser, the
//! dispatch mapping and the sandbox, but gates on the run's consent ledger and
//! returns a run-timeline summary: two entry points, one language, one sandbox.
//!
//! ## Errors
//!
//! Nothing here panics. A parse failure, a refusal, an unavailable backend and
//! an expired deadline all become fields of the report; operator detail is
//! logged without arguments.

mod gate;
mod plan;
mod report;
mod run;

pub use run::{is_code_tool, run_tool};
