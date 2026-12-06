//! The model's programmatic-tool-calling entry point (#3097, TS-11).
//!
//! A `code_exec` tool call carries one bounded `gbcode/1` program
//! ([`super::plan`]). This module walks its loop and, for every call:
//!
//! 1. **Authorizes.** The tool must already be associated with the session
//!    ([`super::gate`]); a call without an association is refused with the
//!    typed code `tool_not_associated` and never reaches a backend.
//! 2. **Builds one command.** The shared envelope mapping turns the call into a
//!    [`crate::core::sandbox::SandboxCommand`], bounded by what the program's
//!    wall clock still allows and by [`MAX_CALL_MS`].
//! 3. **Runs it on the selected sandbox backend** through the same
//!    [`run_and_record`] the single `sandbox_exec` tool uses, so the guard, the
//!    allowlist, the isolation contract and the "no silent fallback" rule are
//!    unchanged, and the run timeline keeps one `gb.sandbox.exec` frame per
//!    step.
//!
//! What comes back is one [`ProgramReport`]: structured JSON with a typed code,
//! the exit status, the duration, the truncation flag and a bounded
//! stdout/stderr window per call ([`super::report`]). A program that spends its
//! wall-clock budget stops mid-loop with the typed code `budget_exhausted`; a
//! sandbox deadline that expires is the typed `sandbox_timeout`, never a hang.

use std::time::Instant;

use uuid::Uuid;

use super::super::super::types::SessionIdentity;
use super::gate;
use super::plan::{iterations, plan_from, MAX_CALL_MS, MODEL_OUTPUT_CHARS, PROGRAM_BUDGET_MS};
use super::report::{CallReport, ProgramReport};
use super::super::{run_and_record, StepRef};
use crate::core::bot::runs::code_exec::{dispatch, program};

/// The tool name a model calls to run a program in a sandbox.
pub const TOOL: &str = "code_exec";

/// True when the model's tool call names the code-execution path.
pub fn is_code_tool(name: &str) -> bool {
    name == TOOL
}

/// Milliseconds one program's budget still allows.
fn remaining_ms(budget: u64, spent: u64) -> u64 {
    budget.saturating_sub(spent)
}

/// Elapsed milliseconds since `started`, saturating instead of wrapping.
fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Runs one program the model sent and hands the structured report back.
///
/// The returned text is the JSON the model reads on the follow-up turn; the
/// person reads one headline line in chat.
pub async fn run_tool(identity: &SessionIdentity<'_>, args: &str) -> String {
    let payload = match crate::core::bot::pipeline::native_args::parse_args(args) {
        Ok(value) => value,
        Err(error) => {
            let report = ProgramReport::invalid(
                "invalid_program",
                &format!("could not read the program: {error}"),
            );
            return finish(identity, report).await;
        }
    };
    let plan = match plan_from(&payload) {
        Ok(plan) => plan,
        Err(error) => {
            let report = ProgramReport::invalid(error.code(), &error.message());
            return finish(identity, report).await;
        }
    };
    let SessionIdentity {
        state,
        bot_uuid,
        session_id,
        user_id,
        ..
    } = *identity;
    let thread_id = session_id.to_string();
    let run_id = crate::core::bot::runs::bus::bus()
        .current_run_id(&thread_id)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let org_id = botcoresession::org_id_for_bot(&state.conn, bot_uuid);
    let selection = super::super::sandbox_settings::selection_for(
        state,
        bot_uuid,
        Some(user_id),
        Some(&thread_id),
        None,
    )
    .await;
    let invocation = Uuid::new_v4().simple().to_string();
    let marker: String = invocation.chars().take(8).collect();
    let started = Instant::now();
    let items = iterations(&plan.program);
    let mut calls: Vec<CallReport> = Vec::with_capacity(plan.dispatches);
    let mut stopped: Option<&'static str> = None;
    for (item_index, item) in items.iter().enumerate() {
        for call in &plan.program.calls {
            let index = calls.len();
            if stopped.is_none() && remaining_ms(PROGRAM_BUDGET_MS, elapsed_ms(started)) == 0 {
                stopped = Some("budget_exhausted");
            }
            if let Some(code) = stopped {
                calls.push(CallReport::skipped(index, item_index, &call.tool, code));
                continue;
            }
            let resolved = program::resolve_args(&call.args, item, &plan.program.item_var);
            log::info!(
                "code_exec: call {index} tool '{}' {}",
                call.tool,
                super::super::args_summary(&call.tool, &resolved.to_string())
            );
            if let Err(denial) = gate::admit(&state.conn, &session_id, &call.tool) {
                calls.push(CallReport::refused(
                    index,
                    item_index,
                    &call.tool,
                    denial.code,
                    &denial.message,
                ));
                continue;
            }
            let left = remaining_ms(PROGRAM_BUDGET_MS, elapsed_ms(started)).min(MAX_CALL_MS);
            let Some(mut command) = dispatch::command_for(call, &resolved, Some(left)) else {
                calls.push(CallReport::invalid_arguments(index, item_index, &call.tool));
                continue;
            };
            command.timeout_ms = Some(command.timeout_ms.unwrap_or(MAX_CALL_MS).min(MAX_CALL_MS));
            let step = StepRef {
                thread_id: thread_id.clone(),
                run_id: run_id.clone(),
                step_id: format!("code-{marker}-{index}"),
                bot_id: bot_uuid,
                user_id: Some(user_id),
                org_id,
            };
            let outcome = run_and_record(state, &selection, &command, &step).await;
            calls.push(CallReport::from_outcome(
                index,
                item_index,
                &call.tool,
                &outcome,
                MODEL_OUTPUT_CHARS,
            ));
        }
    }
    let report = ProgramReport::from_calls(plan.dispatches, calls, elapsed_ms(started), stopped);
    finish(identity, report).await
}

/// Hands the model its JSON and the person one line, then returns the JSON.
async fn finish(identity: &SessionIdentity<'_>, report: ProgramReport) -> String {
    let text = report.for_model();
    crate::core::bot::pipeline::native_tools::tell_model(identity.session_id, &text);
    announce(identity, &report.headline()).await;
    text
}

/// Shows the one-line outcome in chat, without touching the model's capture.
async fn announce(identity: &SessionIdentity<'_>, text: &str) {
    let SessionIdentity {
        sink,
        bot_uuid,
        session_id,
        user_id,
        ..
    } = *identity;
    let response = botlib::models::BotResponse::new(
        bot_uuid.to_string(),
        session_id.to_string(),
        user_id.to_string(),
        text,
        sink.channel_type(),
    );
    if let Err(error) = sink.send_bot_response(&response).await {
        log::warn!("code_exec: outcome notice not delivered: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::{elapsed_ms, is_code_tool, remaining_ms, TOOL};
    use std::time::Instant;

    #[test]
    fn only_the_code_tool_name_is_dispatched_here() {
        assert!(is_code_tool(TOOL));
        assert_eq!(TOOL, "code_exec");
        assert!(!is_code_tool("sandbox_exec"));
        assert!(!is_code_tool("pandoc"));
    }

    #[test]
    fn a_spent_program_budget_has_no_milliseconds_left() {
        assert_eq!(remaining_ms(120_000, 0), 120_000);
        assert_eq!(remaining_ms(120_000, 119_500), 500);
        assert_eq!(remaining_ms(120_000, 130_000), 0);
    }

    #[test]
    fn elapsed_time_is_reported_in_milliseconds() {
        let started = Instant::now();
        assert!(elapsed_ms(started) < 60_000);
    }
}
