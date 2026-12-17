//! `pipeline::runner` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use crate::types::{VibeProgressEvent, VibeRunState, VibeTelemetryEvent, VibeTelemetryEventType};
use crate::workspace_run::{BudgetLimits, BudgetOutcome, TraceRecorder, TraceStatus};
use std::collections::HashMap;

/// A single runnable stage of a pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStage {
    pub id: String,
    pub name: String,
    pub kind: PipelineStageKind,
    pub timeout_secs: u64,
    pub requires_approval: bool,
    /// vibe33 #812 — when false (default) a failed stage aborts the pipeline
    /// and the remaining stages are marked Skipped (fail-fast). Set true for
    /// non-critical stages that must not block the rest.
    pub continue_on_failure: bool,
}

/// Ordered pipeline definition for a use case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunPipeline {
    pub pipeline_id: String,
    pub use_case: VibeUseCase,
    pub stages: Vec<PipelineStage>,
}

pub(crate) fn stage(id: &str, kind: PipelineStageKind, timeout_secs: u64) -> PipelineStage {
    stage_approval(id, kind, timeout_secs, false)
}

/// #1268 — a stage whose failure must not abort the deploy (DNS propagation
/// delays, upstream ACME hiccups): the pipeline continues when it fails.
pub(crate) fn stage_continue(
    id: &str,
    kind: PipelineStageKind,
    timeout_secs: u64,
) -> PipelineStage {
    PipelineStage {
        id: id.to_string(),
        name: kind.display_name().to_string(),
        kind,
        timeout_secs,
        requires_approval: false,
        continue_on_failure: true,
    }
}

pub(crate) fn stage_approval(
    id: &str,
    kind: PipelineStageKind,
    timeout_secs: u64,
    requires_approval: bool,
) -> PipelineStage {
    PipelineStage {
        id: id.to_string(),
        name: kind.display_name().to_string(),
        kind,
        timeout_secs,
        requires_approval,
        continue_on_failure: false,
    }
}

/// Final outcome of a single pipeline stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Completed,
    Failed,
    /// The test tool found no configured suite to run.
    NoTests,
    /// vibe33 #812 — stage not executed because a previous fail-fast stage
    /// aborted the pipeline (e.g. publish skipped when tests failed).
    Skipped,
    /// #2045 — the stage outlived its workspace budget. It is a blocking
    /// failure (a deploy must not continue on a half-built tree), but it is
    /// reported apart from `Failed` so the chat can show which step was cut
    /// off together with the rows that already finished.
    TimedOut,
}

/// Per-stage result within a pipeline run report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStageReport {
    pub stage_id: String,
    pub stage_name: String,
    pub tool_name: String,
    pub status: StageStatus,
    pub took_ms: u64,
    pub error: Option<String>,
}

/// Full report of one pipeline execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineRunReport {
    pub pipeline_id: String,
    pub use_case: String,
    pub run_id: Uuid,
    pub stages: Vec<PipelineStageReport>,
}

/// Drives pipeline stages through the tool executor with telemetry.
pub struct PipelineEngine {
    pub(crate) telemetry: Arc<VibeTelemetry>,
}

/// Run-scoped inputs for [`PipelineEngine::run`], bundled to keep the method
/// signature within clippy's argument-count threshold.
pub struct PipelineRunContext<'a> {
    pub run_id: Uuid,
    pub use_case: VibeUseCase,
    pub intent: &'a str,
    pub project_id: Option<&'a str>,
    pub project_name: Option<&'a str>,
    /// #1280 — the run's acting user, forwarded to the RBAC-guarded
    /// deployment API via publish args (the pipeline path never passes
    /// through the agent-loop arg injection).
    pub user_id: Uuid,
}

impl PipelineEngine {
    pub fn new(telemetry: Arc<VibeTelemetry>) -> Self {
        Self { telemetry }
    }

    pub async fn run(
        &self,
        pipeline: &RunPipeline,
        executor: &VibeToolExecutor,
        state: &dyn VibeState,
        ctx: &PipelineRunContext<'_>,
    ) -> PipelineRunReport {
        self.run_with_limits(pipeline, executor, state, ctx, BudgetLimits::from_env())
            .await
    }

    /// #2045 — same pipeline, explicit budget limits. The deploy path uses the
    /// environment-derived limits; tests pin them so a cut-off is deterministic
    /// instead of waiting minutes.
    pub async fn run_with_limits(
        &self,
        pipeline: &RunPipeline,
        executor: &VibeToolExecutor,
        state: &dyn VibeState,
        ctx: &PipelineRunContext<'_>,
        limits: BudgetLimits,
    ) -> PipelineRunReport {
        let PipelineRunContext {
            run_id,
            use_case,
            intent,
            project_id,
            project_name,
            user_id,
        } = *ctx;
        let mut reports = Vec::new();
        let total_stages = pipeline.stages.len().max(1);
        for (stage_index, stage) in pipeline.stages.iter().enumerate() {
            let start = std::time::Instant::now();
            let tool_name = stage.kind.tool_name();
            let stage_sequence = stage_index as u64;
            let cancelled = {
                let runs = state.active_runs().read().await;
                runs.get(&run_id)
                    .is_some_and(|run| run.state == VibeRunState::Cancelled)
            };
            if cancelled {
                reports.push(PipelineStageReport {
                    stage_id: stage.id.clone(),
                    stage_name: stage.name.clone(),
                    tool_name: tool_name.to_string(),
                    status: StageStatus::Skipped,
                    took_ms: 0,
                    error: Some("Run cancelled".to_string()),
                });
                continue;
            }
            // vibe33 #811/#812 — stage tool args are injected from the run
            // intent for the intent-dependent stages; the project-scoped
            // stages (test/run, git/commit, publish/project, domain/bind)
            // receive the run's project context so validation passes and the
            // tools operate on the right project instead of failing with
            // "Parâmetro obrigatório ausente: 'project'" (issue #8xx).
            let arguments = if matches!(
                stage.kind,
                PipelineStageKind::ClassifyIntent
                    | PipelineStageKind::CompilePlan
                    | PipelineStageKind::ExecutePlan
            ) {
                serde_json::json!({ "intent": intent })
            } else {
                match stage.kind {
                    PipelineStageKind::PublishApp => {
                        // #1280 — deployment API enforces deploy RBAC even on
                        // internal (X-Internal-Token) calls; without the acting
                        // user the request is rejected as anonymous.
                        serde_json::json!({
                            "project_id": project_id.unwrap_or(""),
                            "env": "production",
                            "on_behalf_of_user": user_id.to_string(),
                        })
                        // The deploy pipeline is the ONLY sanctioned writer of
                        // a site project's public slug: the stamp is injected
                        // by the executor for internal calls (see
                        // `VibeToolCall::internal`), keeping it out of the
                        // schema so a client payload can never supply it.
                    }
                    PipelineStageKind::BindDomain => serde_json::json!({
                        "project_id": project_id.unwrap_or(""),
                        "env": "production",
                        "domain": format!("{}.{domain}", project_name.unwrap_or("app"), domain = crate::publish::published_domain()),
                    }),
                    // #1268 — verify/verify-then-issue for the just-bound
                    // host. domain/verify reads the binding itself (token
                    // already recorded at bind time); domain/tls re-applies
                    // the route so ACME issues on first request.
                    PipelineStageKind::VerifyDomain | PipelineStageKind::IssueTls => {
                        serde_json::json!({
                            "env": "production",
                            "domain": format!("{}.{domain}", project_name.unwrap_or("app"), domain = crate::publish::published_domain()),
                        })
                    }
                    PipelineStageKind::BuildTest | PipelineStageKind::SnapshotPrevious => {
                        serde_json::json!({ "project": project_name.unwrap_or("") })
                    }
                    PipelineStageKind::CommitPush => {
                        serde_json::json!({
                            "project": project_name.unwrap_or(""),
                            // git/commit declares 'message' as required; the
                            // stage derives one from the project name so the
                            // deploy pipeline no longer dies with
                            // "Parâmetro obrigatório ausente: 'message'".
                            "message": format!("Deploy {} via deploy pipeline", project_name.unwrap_or("app")),
                        })
                    }
                    // #1504 — bot PROD promotion takes the project id only;
                    // the tool resolves the branch/bot layout server-side.
                    PipelineStageKind::PromoteBotProd => serde_json::json!({
                        "project_id": project_id.unwrap_or(""),
                    }),
                    _ => serde_json::json!({}),
                }
            };
            let mut tool_call = VibeToolCall::new(run_id, tool_name.to_string(), arguments, false);
            // #2751 — every project-admin stage (publish, domain/bind,
            // domain/tls) carries the authenticated acting user so the tool's
            // project-Admin RBAC check can authorize it.
            crate::tool_executor::stamp_acting_user(tool_name, &mut tool_call.arguments, user_id);
            // Approval gate removed — all stages run automatically; decisions
            // and failures surface in the Vibe chat instead of blocking.
            // The engine is the authorized orchestrator: approval policy is
            // decided upstream (e.g. the agent loop), not per stage here.
            tool_call.approved = true;
            // Internal pipeline stages may carry sanctioned hidden arguments
            // (the publish production stamp); agent-loop calls never do.
            tool_call.internal = true;
            // #2045/#2046 — every stage runs under the resolved workspace
            // budget and reports a trace row: what is running, for how long
            // and how much budget is left. A stage cut off by the budget keeps
            // its row (and every finished row) instead of collapsing into a
            // bare error with no partial progress.
            let budget = limits.resolve(Some(stage.timeout_secs.saturating_mul(1_000)));
            let mut trace = TraceRecorder::new(run_id.to_string(), budget);
            trace.begin(&stage.name, &budget.describe());
            let running_progress = ((stage_index * 100) / total_stages) as u8;
            let running_message = format!("{} · running · {}", stage.name, budget.describe());
            broadcast_stage(
                state,
                run_id,
                StageBroadcast {
                    stage,
                    status: "running",
                    sequence: stage_sequence,
                    total_stages,
                    progress: running_progress,
                    message: &running_message,
                    error: None,
                },
            );
            record_stage_event(
                &self.telemetry,
                StageEvent {
                    run_id,
                    use_case,
                    stage,
                    status: "running",
                    sequence: stage_sequence,
                    took_ms: 0,
                    error: None,
                },
            )
            .await;
            let outcome = trace
                .run(executor.execute(&mut tool_call, use_case, state))
                .await;
            let took_ms = start.elapsed().as_millis() as u64;
            let (status, error) = match &outcome {
                BudgetOutcome::TimedOut { .. } => (
                    StageStatus::TimedOut,
                    Some(budget.timeout_message(&stage.name, trace.artifacts())),
                ),
                BudgetOutcome::Completed { .. }
                    if stage.kind == PipelineStageKind::BuildTest
                        && tool_call.result.as_ref().is_some_and(|result| {
                            result.success && result.data["skipped"].as_bool() == Some(true)
                        }) =>
                {
                    let reason = tool_call.result.as_ref()
                        .and_then(|result| result.data["message"].as_str())
                        .unwrap_or("No tests were run")
                        .to_string();
                    (StageStatus::NoTests, Some(reason))
                }
                BudgetOutcome::Completed { .. } => stage_outcome(
                    &Ok(()),
                    tool_call.result.as_ref().map(|r| r.success),
                    tool_call.result.as_ref().and_then(|r| r.error.clone()),
                ),
                BudgetOutcome::Failed { error, .. } => (StageStatus::Failed, Some(error.clone())),
            };
            let trace_status = match status {
                StageStatus::Completed => TraceStatus::Ok,
                StageStatus::TimedOut => TraceStatus::TimedOut,
                StageStatus::NoTests => TraceStatus::Skipped,
                StageStatus::Failed | StageStatus::Skipped => TraceStatus::Error,
            };
            let finish_detail = error.clone().unwrap_or_else(String::new);
            let _ = trace.finish(&stage.name, trace_status, &finish_detail);
            let status_word = stage_status_word(status);
            let finished_progress = if matches!(status, StageStatus::Completed | StageStatus::NoTests) {
                (((stage_index + 1) * 100) / total_stages) as u8
            } else {
                ((stage_index * 100) / total_stages) as u8
            };
            let finished_message = format!(
                "{} · {} · {} · {took_ms} ms · {} ms of budget left{}",
                stage.name,
                status_word,
                trace_status.as_str(),
                trace.remaining_ms(),
                error
                    .as_deref()
                    .map(|e| format!(" · {e}"))
                    .unwrap_or_default()
            );
            broadcast_stage(
                state,
                run_id,
                StageBroadcast {
                    stage,
                    status: status_word,
                    sequence: stage_sequence,
                    total_stages,
                    progress: finished_progress,
                    message: &finished_message,
                    error: error.as_deref(),
                },
            );
            record_stage_event(
                &self.telemetry,
                StageEvent {
                    run_id,
                    use_case,
                    stage,
                    status: status_word,
                    sequence: stage_sequence,
                    took_ms,
                    error: error.clone(),
                },
            )
            .await;
            if matches!(status, StageStatus::Failed | StageStatus::TimedOut)
                && !stage.continue_on_failure
            {
                let mut failed_metadata = HashMap::new();
                failed_metadata.insert("pipeline_stage_id".to_string(), stage.id.clone());
                failed_metadata.insert("pipeline_stage_name".to_string(), stage.name.clone());
                failed_metadata.insert("pipeline_stage_status".to_string(), status_word.to_string());
                failed_metadata.insert("pipeline_stage_sequence".to_string(), stage_sequence.to_string());
                reports.push(PipelineStageReport {
                    stage_id: stage.id.clone(),
                    stage_name: stage.name.clone(),
                    tool_name: tool_name.to_string(),
                    status,
                    took_ms,
                    error: error.clone(),
                });
                self.telemetry
                    .record_tool_call(ToolCallRecord {
                        run_id,
                        use_case,
                        tool_name: tool_name.to_string(),
                        latency_ms: took_ms,
                        tokens: None,
                        cost: 0.0,
                        success: false,
                        error,
                        metadata: failed_metadata,
                    })
                    .await;
                for (rest_index, rest) in pipeline.stages[reports.len()..].iter().enumerate() {
                    let skip_sequence = (stage_index + 1 + rest_index) as u64;
                    let skip_reason = format!("skipped because {} did not complete", stage.name);
                    let skipped_message = format!("{} · skipped · {skip_reason}", rest.name);
                    broadcast_stage(
                        state,
                        run_id,
                        StageBroadcast {
                            stage: rest,
                            status: "skipped",
                            sequence: skip_sequence,
                            total_stages,
                            progress: finished_progress,
                            message: &skipped_message,
                            error: Some(skip_reason.as_str()),
                        },
                    );
                    record_stage_event(
                        &self.telemetry,
                        StageEvent {
                            run_id,
                            use_case,
                            stage: rest,
                            status: "skipped",
                            sequence: skip_sequence,
                            took_ms: 0,
                            error: Some(skip_reason.clone()),
                        },
                    )
                    .await;
                    reports.push(PipelineStageReport {
                        stage_id: rest.id.clone(),
                        stage_name: rest.name.clone(),
                        tool_name: rest.kind.tool_name().to_string(),
                        status: StageStatus::Skipped,
                        took_ms: 0,
                        error: Some(skip_reason),
                    });
                }
                break;
            }
            reports.push(PipelineStageReport {
                stage_id: stage.id.clone(),
                stage_name: stage.name.clone(),
                tool_name: tool_name.to_string(),
                status,
                took_ms,
                error: error.clone(),
            });
            if status == StageStatus::NoTests {
                // The stage event above already carries this outcome. A tool
                // success or error record would distort execution counters.
                continue;
            }
            let mut metadata = HashMap::new();
            metadata.insert("pipeline_stage_id".to_string(), stage.id.clone());
            metadata.insert("pipeline_stage_name".to_string(), stage.name.clone());
            metadata.insert("pipeline_stage_status".to_string(), status_word.to_string());
            metadata.insert("pipeline_stage_sequence".to_string(), stage_sequence.to_string());
            self.telemetry
                .record_tool_call(ToolCallRecord {
                    run_id,
                    use_case,
                    tool_name: tool_name.to_string(),
                    latency_ms: took_ms,
                    tokens: None,
                    cost: 0.0,
                    success: status == StageStatus::Completed,
                    error,
                    metadata,
                })
                .await;
        }
        PipelineRunReport {
            pipeline_id: pipeline.pipeline_id.clone(),
            use_case: use_case_str(use_case).to_string(),
            run_id,
            stages: reports,
        }
    }
}

struct StageEvent<'a> {
    run_id: Uuid,
    use_case: VibeUseCase,
    stage: &'a PipelineStage,
    status: &'a str,
    sequence: u64,
    took_ms: u64,
    error: Option<String>,
}

fn stage_status_word(status: StageStatus) -> &'static str {
    match status {
        StageStatus::Completed => "completed",
        StageStatus::Failed => "failed",
        StageStatus::NoTests => "no_tests",
        StageStatus::Skipped => "skipped",
        StageStatus::TimedOut => "timed_out",
    }
}

struct StageBroadcast<'a> {
    stage: &'a PipelineStage,
    status: &'a str,
    sequence: u64,
    total_stages: usize,
    progress: u8,
    message: &'a str,
    error: Option<&'a str>,
}

/// Broadcasts a stage lifecycle event under the stable parent run id. The
/// step keeps the stage identity (`pipeline:<id>`) and the structured fields
/// carry the stage identity, outcome and order; `progress` is overall pipeline
/// progress so a finished first stage can never report the whole run as
/// complete.
fn broadcast_stage(state: &dyn VibeState, run_id: Uuid, event: StageBroadcast<'_>) {
    state.broadcast_progress(VibeProgressEvent {
        event_type: "pipeline_stage".to_string(),
        run_id: run_id.to_string(),
        step: format!("pipeline:{}", event.stage.id),
        message: format!("{} · {} · {}", event.stage.id, event.status, event.message),
        progress: event.progress.min(100),
        total_steps: event.total_stages.min(u8::MAX as usize) as u8,
        current_step: event.sequence.min(u8::MAX as u64) as u8,
        timestamp: chrono::Utc::now().to_rfc3339(),
        stage_id: Some(event.stage.id.clone()),
        stage_name: Some(event.stage.name.clone()),
        stage_status: Some(event.status.to_string()),
        stage_sequence: Some(event.sequence),
        stage_error: event.error.map(str::to_string),
    });
}

async fn record_stage_event(telemetry: &VibeTelemetry, event: StageEvent<'_>) {
    let stage_status = event.status;
    let event_type = match stage_status {
        "running" => VibeTelemetryEventType::ToolCallStarted,
        "completed" => VibeTelemetryEventType::ToolCallCompleted,
        "no_tests" | "skipped" => VibeTelemetryEventType::ToolCallSkipped,
        _ => VibeTelemetryEventType::ToolCallFailed,
    };
    let mut metadata = HashMap::new();
    metadata.insert("pipeline_stage_id".to_string(), event.stage.id.clone());
    metadata.insert("pipeline_stage_name".to_string(), event.stage.name.clone());
    metadata.insert(
        "pipeline_stage_status".to_string(),
        stage_status.to_string(),
    );
    metadata.insert("pipeline_stage_sequence".to_string(), event.sequence.to_string());
    metadata.insert("pipeline_stage_tool".to_string(), event.stage.kind.tool_name().to_string());
    metadata.insert("pipeline_stage_took_ms".to_string(), event.took_ms.to_string());
    if let Some(error) = event.error.as_ref() {
        metadata.insert("pipeline_stage_error".to_string(), error.clone());
    }
    telemetry
        .record(VibeTelemetryEvent {
            event_id: Uuid::new_v4(),
            run_id: event.run_id,
            event_type,
            tool_name: Some(format!("pipeline/{}", event.stage.id)),
            use_case: event.use_case,
            latency_ms: event.took_ms,
            tokens_used: None,
            estimated_cost: 0.0,
            success: stage_status == "completed",
            error: event.error,
            timestamp: chrono::Utc::now(),
            metadata,
        })
        .await;
}

/// Maps the executor outcome plus the handler result into a stage status.
pub(crate) fn stage_outcome(
    outcome: &Result<(), String>,
    result_success: Option<bool>,
    result_error: Option<String>,
) -> (StageStatus, Option<String>) {
    match outcome {
        Err(e) => (StageStatus::Failed, Some(e.clone())),
        Ok(()) if result_success == Some(true) => (StageStatus::Completed, None),
        Ok(()) => (StageStatus::Failed, result_error),
    }
}

pub(crate) fn use_case_str(use_case: VibeUseCase) -> &'static str {
    match use_case {
        VibeUseCase::SoftwareDevelopment => "software_development",
        VibeUseCase::CustomerSupport => "customer_support",
        VibeUseCase::FinancialAnalysis => "financial_analysis",
    }
}
