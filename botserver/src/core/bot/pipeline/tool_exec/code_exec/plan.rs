//! Parsing and bounding one model-issued `gbcode/1` program (#3097, TS-11).
//!
//! The chat path shares the envelope the run engine already defines
//! (`crate::core::bot::runs::code_exec::program`): one language, one parser, one
//! set of per-call bounds. What this module adds is the *turn* budget — a chat
//! turn cannot spend an unbounded number of sandbox runs on one program — so the
//! total dispatches, the wall clock and the output window are bounded here,
//! before a single command is built. A program outside those bounds is refused
//! with an explicit message and nothing runs.
//!
//! `items` is optional: a model that wants the same call once sends the calls
//! alone, and [`iterations`] yields a single `null` item so the loop still runs.

use serde_json::Value;

use crate::core::bot::runs::code_exec::program::{self, CodeProgram};

/// Most tool calls one chat-issued program may dispatch (`items × calls`).
///
/// The shared envelope already caps the parts (100 items, 8 calls); this cap
/// bounds their product so one turn never becomes a batch job.
pub const MAX_DISPATCHES: usize = 24;

/// Wall clock one chat-issued program may spend, in milliseconds. Every call's
/// own deadline is clamped to what this budget still allows.
pub const PROGRAM_BUDGET_MS: u64 = 120_000;

/// Longest wall clock one call may ask for, in milliseconds. The shared
/// command contract allows more; a chat turn does not wait that long.
pub const MAX_CALL_MS: u64 = 60_000;

/// Characters of one captured stream the model reads per call. The full window
/// (16 000 characters) stays on the run timeline; the model gets this one.
pub const MODEL_OUTPUT_CHARS: usize = 2_000;

/// A parsed, bounded program and the number of dispatches it will make.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub program: CodeProgram,
    pub dispatches: usize,
}

/// Why a program was refused before anything ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// The envelope is malformed or outside the shared per-call bounds.
    Envelope(String),
    /// The program would dispatch more calls than one chat turn may spend.
    TooManyDispatches {
        items: usize,
        calls: usize,
        dispatches: usize,
    },
}

impl PlanError {
    /// The typed code the report carries.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Envelope(_) => "invalid_program",
            Self::TooManyDispatches { .. } => "program_too_large",
        }
    }

    /// The refusal the model reads. It names the bound, never a payload.
    pub fn message(&self) -> String {
        match self {
            Self::Envelope(detail) => detail.clone(),
            Self::TooManyDispatches {
                items,
                calls,
                dispatches,
            } => format!(
                "a program may dispatch at most {MAX_DISPATCHES} calls, but {items} item(s) × \
                 {calls} call(s) is {dispatches}; send fewer items or fewer calls"
            ),
        }
    }
}

/// The iterations a program makes: its own items, or one `null` item when it
/// declared none, so a program without a loop still runs its calls once.
pub fn iterations(program: &CodeProgram) -> Vec<Value> {
    if program.items.is_empty() {
        vec![Value::Null]
    } else {
        program.items.clone()
    }
}

/// Parses and bounds one program the model sent as tool arguments.
pub fn plan_from(payload: &Value) -> Result<Plan, PlanError> {
    let program = program::parse(payload).map_err(|error| PlanError::Envelope(error.message()))?;
    let items = program.items.len().max(1);
    let dispatch_count = items.saturating_mul(program.calls.len());
    if dispatch_count > MAX_DISPATCHES {
        return Err(PlanError::TooManyDispatches {
            items,
            calls: program.calls.len(),
            dispatches: dispatch_count,
        });
    }
    Ok(Plan {
        program,
        dispatches: dispatch_count,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{iterations, plan_from, PlanError, MAX_DISPATCHES};

    #[test]
    fn a_single_call_without_items_dispatches_once() {
        let plan = plan_from(&json!({
            "calls": [{ "tool": "pandoc", "args": { "in": "a.md" } }]
        }))
        .expect("a one-call program is valid");
        assert_eq!(plan.dispatches, 1);
        assert_eq!(iterations(&plan.program).len(), 1);
        assert!(iterations(&plan.program)[0].is_null());
    }

    #[test]
    fn a_loop_over_items_dispatches_once_per_item() {
        let plan = plan_from(&json!({
            "items": [{ "sku": "A1" }, { "sku": "B2" }, { "sku": "C3" }],
            "calls": [{ "tool": "pandoc", "args": { "in": "${item.sku}.md" } }]
        }))
        .expect("a three-item program is valid");
        assert_eq!(plan.dispatches, 3);
        assert_eq!(iterations(&plan.program).len(), 3);
    }

    #[test]
    fn an_oversized_product_is_refused_before_anything_runs() {
        let items = (0..100).map(|i| json!({ "n": i })).collect::<Vec<_>>();
        let calls = (0..8)
            .map(|i| json!({ "tool": "pandoc", "args": { "in": format!("{i}.md") } }))
            .collect::<Vec<_>>();
        let error = plan_from(&json!({ "items": items, "calls": calls }))
            .expect_err("800 dispatches are over the chat cap");
        let PlanError::TooManyDispatches { dispatches, .. } = error else {
            panic!("an oversized program is a dispatch refusal");
        };
        assert_eq!(dispatches, 800);
        assert!(dispatches > MAX_DISPATCHES);
    }

    #[test]
    fn a_malformed_envelope_is_refused_with_its_own_code() {
        let error = plan_from(&json!({ "items": [] })).expect_err("no calls is malformed");
        assert_eq!(error.code(), "invalid_program");
        assert!(error.message().contains("at least one tool call"));
    }
}
