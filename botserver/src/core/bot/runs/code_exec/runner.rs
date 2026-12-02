//! The code-execution step of the run engine (#3097, TS-11).
//!
//! One entry point, [`run_code_exec`]: it takes the program the model emitted,
//! walks its loop, dispatches every tool call it is allowed to dispatch through
//! the shared [`SandboxRegistry`], records one trace frame per call plus a
//! summary frame on the run timeline, and hands back a single
//! [`CodeExecOutcome`] whose [`CodeExecOutcome::summary`] is the only text the
//! conversation reads.
//!
//! The invariants, in the order they are applied:
//!
//! 1. **Parse and bound.** A malformed program never reaches a backend: it is
//!    refused with an explicit, sanitized message and still leaves a frame.
//! 2. **Consent, then dispatch.** A call the session has no grant for fails
//!    before any backend is contacted and is recorded as a refusal.
//! 3. **No silent fallback.** The command is executed on the selected backend
//!    by [`SandboxRegistry::execute`], which owns the guard, the allowlist and
//!    the "never retried on the local backend" rule of #3093.
//! 4. **Cost caps.** The VM-seconds and the output of every call count against
//!    the run's caps; a run over its cap stops mid-loop with the message the
//!    run engine already writes, and the partial trace is persisted.
//! 5. **Only the final result returns.** Per-call output never reaches the
//!    conversation.
//!
//! The step is split by responsibility: [`dispatch`] builds the command one
//! call runs, [`record`] turns one outcome into the trace's call record,
//! [`ledger`] appends the frames, and [`budget`] accounts for the cost.

use std::sync::Arc;
use std::time::{Duration, Instant};

use botcore::shared::state::AppState;
use serde_json::Value;
use uuid::Uuid;

use super::budget::CodeBudget;
use super::consent::{CallRequest, GrantDecision, GrantGate};
use super::dispatch;
use super::ledger;
use super::program::{self, CodeProgram, ToolCall};
use super::record;
use super::trace::{self, CallOutcome, CallRecord, CodeStatus, CodeTrace};
use crate::core::bot::runs::caps::RunCaps;
use crate::core::sandbox::{self, SandboxRegistry, SandboxSelection};

/// The tool name a model calls to run a program in a sandbox.
pub const TOOL: &str = "code_exec";

/// Identity of one code execution in the run log.
#[derive(Debug, Clone)]
pub struct CodeStep {
    /// The session, which is the thread.
    pub thread_id: String,
    pub run_id: String,
    /// The step id; it becomes the tool-call id of the summary frame.
    pub step_id: String,
    pub bot_id: Uuid,
    pub user_id: Option<Uuid>,
    pub org_id: Option<Uuid>,
}

impl CodeStep {
    /// A fresh step for the given thread.
    #[must_use]
    pub fn fresh(
        thread_id: &str,
        run_id: &str,
        bot_id: Uuid,
        user_id: Option<Uuid>,
        org_id: Option<Uuid>,
    ) -> Self {
        Self {
            thread_id: thread_id.to_string(),
            run_id: run_id.to_string(),
            step_id: format!("code-{}", Uuid::new_v4()),
            bot_id,
            user_id,
            org_id,
        }
    }
}

/// What one execution reports.
#[derive(Debug, Clone)]
pub struct CodeExecOutcome {
    pub status: CodeStatus,
    pub step_id: String,
    /// Everything the loop did, for the run detail and the grants ledger.
    pub trace: CodeTrace,
    /// The final result: the only text the conversation reads.
    pub summary: String,
}

impl CodeExecOutcome {
    /// The run-detail and ledger payload.
    #[must_use]
    pub fn to_json(&self) -> Value {
        self.trace.to_json()
    }
}

/// Everything one iteration of the loop needs, so [`run_one`] stays a
/// four-argument function.
struct LoopContext<'a> {
    selection: &'a SandboxSelection,
    gate: &'a dyn GrantGate,
    /// The loop variable name used in `${...}` placeholders.
    var: &'a str,
    step: &'a CodeStep,
    /// How many calls this execution has already made, for the call id.
    index: usize,
    /// Milliseconds the run's cap still allows, for the sandbox deadline.
    remaining_ms: Option<u64>,
}

/// What one admitted call dispatches, with the arguments it was resolved with.
#[derive(Debug)]
struct Dispatch {
    command: crate::core::sandbox::SandboxCommand,
    args: Value,
    call_id: String,
}

/// Runs one program and records its trace. Only [`CodeExecOutcome::summary`]
/// goes back to the conversation.
pub async fn run_code_exec(
    state: &Arc<AppState>,
    program: &Value,
    step: &CodeStep,
    selection: &SandboxSelection,
    caps: RunCaps,
    gate: &dyn GrantGate,
) -> CodeExecOutcome {
    let started = Instant::now();
    let mut budget = CodeBudget::start(caps);
    let parsed = match program::parse(program) {
        Ok(parsed) => parsed,
        Err(error) => {
            let detail = sandbox::sanitize_detail(&error.message(), "core::bot::runs::code_exec");
            return no_call_outcome(
                state,
                step,
                "",
                CodeStatus::Unavailable,
                Some(&detail),
                started,
                &budget,
            )
            .await;
        }
    };
    let Some(registry) = ledger::registry(state).await else {
        let detail = sandbox::sanitize_detail(
            "this node did not build a sandbox registry",
            "core::bot::runs::code_exec::registry",
        );
        return no_call_outcome(
            state,
            step,
            &parsed.source,
            CodeStatus::Unavailable,
            Some(&detail),
            started,
            &budget,
        )
        .await;
    };

    let mut records: Vec<CallRecord> = Vec::new();
    let mut stopped: Option<String> = None;
    'items: for item in &parsed.items {
        for call in &parsed.calls {
            if let Some(message) = budget.stopped_message() {
                stopped = Some(message);
                break 'items;
            }
            let context = LoopContext {
                selection,
                gate,
                var: &parsed.item_var,
                step,
                index: records.len(),
                remaining_ms: budget.remaining_ms(),
            };
            let record = run_one(registry.as_ref(), &context, call, item).await;
            budget.observe_call(record.duration_ms, record.summary.chars().count());
            ledger::record_call(state, step, &record).await;
            records.push(record);
        }
    }

    let (status, refusal, message) = match &stopped {
        Some(message) => (CodeStatus::Stopped, None, Some(message.clone())),
        None => overall(&records),
    };
    let summary = final_summary(
        &parsed,
        status,
        &records,
        &budget,
        started.elapsed(),
        &stopped,
    );
    let trace = CodeTrace {
        step_id: step.step_id.clone(),
        language: parsed.language.clone(),
        code: parsed.source.clone(),
        status,
        calls: records,
        duration_ms: ledger::elapsed_ms(started.elapsed()),
        vm_seconds: budget.vm_seconds(),
        refusal,
        message,
    };
    ledger::record_trace(state, step, &trace).await;
    CodeExecOutcome {
        status,
        step_id: step.step_id.clone(),
        trace,
        summary,
    }
}

/// Runs one tool call of one iteration: consent first, then the sandbox.
async fn run_one(
    registry: &SandboxRegistry,
    context: &LoopContext<'_>,
    call: &ToolCall,
    item: &Value,
) -> CallRecord {
    match admit(context, call, item).await {
        Err(record) => record,
        Ok(dispatch) => {
            let outcome = registry.execute(context.selection, &dispatch.command).await;
            record::record_for(&dispatch.call_id, &call.tool, &dispatch.args, &outcome)
        }
    }
}

/// Decides what one call may do, before any backend is contacted.
///
/// The consent gate answers first: a call the session has no grant for never
/// reaches a backend and comes back as the refusal record the trace keeps.
/// Otherwise the call becomes one command, bounded by what the run's cap still
/// allows.
async fn admit(
    context: &LoopContext<'_>,
    call: &ToolCall,
    item: &Value,
) -> Result<Dispatch, CallRecord> {
    let call_id = format!("{}/call{}", context.step.step_id, context.index);
    let args = program::resolve_args(&call.args, item, context.var);
    let request = CallRequest {
        tool: &call.tool,
        args: &args,
        user_id: context.step.user_id,
        thread_id: &context.step.thread_id,
        run_id: &context.step.run_id,
    };
    if let GrantDecision::Denied { reason } = context.gate.decide(&request).await {
        return Err(CallRecord {
            call_id,
            tool: call.tool.clone(),
            args: trace::redact_args(&args),
            status: CallOutcome::Refused,
            summary: reason.clone(),
            refusal: Some(reason),
            message: None,
            duration_ms: 0,
        });
    }
    let Some(command) = dispatch::command_for(call, &args, context.remaining_ms) else {
        return Err(CallRecord {
            call_id,
            tool: call.tool.clone(),
            args: trace::redact_args(&args),
            status: CallOutcome::Refused,
            summary: "the tool call carries no dispatchable arguments".to_string(),
            refusal: Some(
                "refused: the tool call carries no arguments the sandbox could run".to_string(),
            ),
            message: None,
            duration_ms: 0,
        });
    };
    Ok(Dispatch {
        command,
        args,
        call_id,
    })
}

/// The overall status of an execution from its calls.
fn overall(records: &[CallRecord]) -> (CodeStatus, Option<String>, Option<String>) {
    let (_, failed, refused) = trace::code_trace_counts(records);
    let refusal = records
        .iter()
        .find(|record| record.status == CallOutcome::Refused)
        .and_then(|record| record.refusal.clone());
    let message = records
        .iter()
        .find(|record| record.message.is_some())
        .and_then(|record| record.message.clone());
    // A run is only Completed when every call succeeded: a refusal is not a
    // success, and a mix of outcomes is a failure. All-refused is its own
    // status so the conversation can say why nothing ran.
    let status = if refused > 0 && refused == records.len() {
        CodeStatus::Refused
    } else if failed == 0 && refused == 0 {
        CodeStatus::Completed
    } else {
        CodeStatus::Failed
    };
    (status, refusal, message)
}

/// The final result: the only text the conversation reads.
fn final_summary(
    program: &CodeProgram,
    status: CodeStatus,
    records: &[CallRecord],
    budget: &CodeBudget,
    elapsed: Duration,
    stopped: &Option<String>,
) -> String {
    let (ok, failed, refused) = trace::code_trace_counts(records);
    let mut summary = format!(
        "{} over {} items: {} calls, {} ok, {} refused, {} failed in {}s ({}s of sandbox time)",
        status.as_str(),
        program.items.len(),
        records.len(),
        ok,
        refused,
        failed,
        elapsed.as_secs(),
        budget.vm_seconds(),
    );
    if let Some(message) = stopped {
        summary.push_str(&format!("; {message}"));
    } else if let Some(refusal) = records
        .iter()
        .find(|record| record.status == CallOutcome::Refused)
        .and_then(|record| record.refusal.clone())
    {
        summary.push_str(&format!("; {refusal}"));
    } else if let Some(last) = records
        .iter()
        .rev()
        .find(|record| record.status == CallOutcome::Ok)
    {
        summary.push_str(&format!("; {}", last.summary));
    }
    summary
}

/// An execution that produced no call at all: a refused program, or a node
/// without a registry. It still owes the timeline a frame.
async fn no_call_outcome(
    state: &Arc<AppState>,
    step: &CodeStep,
    code: &str,
    status: CodeStatus,
    detail: Option<&str>,
    started: Instant,
    budget: &CodeBudget,
) -> CodeExecOutcome {
    let trace = CodeTrace {
        step_id: step.step_id.clone(),
        language: super::program::LANGUAGE.to_string(),
        code: code.to_string(),
        status,
        calls: Vec::new(),
        duration_ms: ledger::elapsed_ms(started.elapsed()),
        vm_seconds: budget.vm_seconds(),
        refusal: detail.map(str::to_string),
        message: detail.map(str::to_string),
    };
    ledger::record_trace(state, step, &trace).await;
    CodeExecOutcome {
        status,
        step_id: step.step_id.clone(),
        trace,
        summary: format!(
            "{}: {}",
            status.as_str(),
            detail.unwrap_or("the code execution made no tool call")
        ),
    }
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
