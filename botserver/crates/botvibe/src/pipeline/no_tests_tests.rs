//! #4457 — deterministic fixtures for no-tests, configured-suite, timeout,
//! unavailable-runner and cancellation outcomes through the real pipeline.

use super::no_tests_fixture::{
    counting_test_handler, fixture_descriptor, ok_handler, recording_handler, CapturingState,
};
use super::*;
use crate::harness::{
    ensure_workspace, restore_workspace_root, set_workspace_root, write_rel_file,
    WORKSPACE_ENV_LOCK,
};
use crate::tool_executor::{ToolHandler, ToolRegistry};
use crate::types::{
    VibeProgressEvent, VibeRun, VibeRunConfig, VibeRunState, VibeTelemetryEvent,
    VibeTelemetryEventType, VibeToolResult,
};
use crate::workspace_run::BudgetLimits;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tokio::sync::Notify;

#[tokio::test]
async fn full_deploy_pipeline_carries_no_tests_through_live_and_reloaded_telemetry() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-pipeline-4457-{}", Uuid::new_v4()));
    let previous = set_workspace_root(&tmp);
    let cases = [
        (
            "static-index-4457",
            "static",
            "No test framework detected — nothing to run",
        ),
        (
            "package-no-script-4457",
            "package",
            "No test script in package.json — nothing to run",
        ),
    ];
    for (project, kind, expected_reason) in cases {
        ensure_workspace(project).expect("create fixture workspace");
        match kind {
            "static" => write_rel_file(
                project,
                "index.html",
                b"<!doctype html><html><head><title>No Tests</title></head><body><h1>Static</h1></body></html>",
            )
            .expect("write static index"),
            _ => write_rel_file(
                project,
                "package.json",
                br#"{"name":"package-no-script-4457","scripts":{"build":"echo build"}}"#,
            )
            .expect("write package.json"),
        }
        let pipeline = RunPipeline::deploy_pipeline(VibeUseCase::SoftwareDevelopment);
        let registry = Arc::new(ToolRegistry::new());
        let attempts = Arc::new(AtomicUsize::new(0));
        let publish_calls: Arc<Mutex<Vec<serde_json::Value>>> =
            Arc::new(Mutex::new(Vec::new()));
        let promote_calls: Arc<Mutex<Vec<serde_json::Value>>> =
            Arc::new(Mutex::new(Vec::new()));
        for pipeline_stage in &pipeline.stages {
            let name = pipeline_stage.kind.tool_name();
            let handler = match pipeline_stage.kind {
                PipelineStageKind::BuildTest => counting_test_handler(Arc::clone(&attempts)),
                PipelineStageKind::PublishApp => recording_handler(Arc::clone(&publish_calls)),
                PipelineStageKind::PromoteBotProd => recording_handler(Arc::clone(&promote_calls)),
                _ => ok_handler(),
            };
            registry.register(fixture_descriptor(name), handler).await;
        }
        let executor = VibeToolExecutor::new(registry);
        let state = CapturingState::new();
        let telemetry = Arc::new(VibeTelemetry::new());
        let run_id = Uuid::new_v4();
        let report = PipelineEngine::new(Arc::clone(&telemetry))
            .run(
                &pipeline,
                &executor,
                &state,
                &PipelineRunContext {
                    run_id,
                    use_case: VibeUseCase::SoftwareDevelopment,
                    intent: "deploy the site",
                    project_id: Some("project-4457"),
                    project_name: Some(project),
                    user_id: Uuid::nil(),
                },
            )
            .await;
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            1,
            "{kind}: BuildTest must be invoked exactly once"
        );
        let build_index = pipeline
            .stages
            .iter()
            .position(|stage| stage.kind == PipelineStageKind::BuildTest)
            .expect("deploy pipeline includes BuildTest");
        assert_eq!(report.stages[build_index].status, StageStatus::NoTests);
        assert_eq!(
            report.stages[build_index].error.as_deref(),
            Some(expected_reason)
        );
        for (index, stage_report) in report.stages.iter().enumerate() {
            if index == build_index {
                continue;
            }
            assert_eq!(
                stage_report.status,
                StageStatus::Completed,
                "{kind}: optional stages must still complete after no tests; {:?}",
                report.stages
            );
        }
        assert_eq!(
            publish_calls.lock().map(|calls| calls.len()).unwrap_or(0),
            1
        );
        {
            let calls = publish_calls.lock().expect("publish calls");
            assert_eq!(calls[0]["project_id"], serde_json::json!("project-4457"));
            assert_eq!(calls[0]["env"], serde_json::json!("production"));
            assert_eq!(
                calls[0]["on_behalf_of_user"],
                serde_json::json!(Uuid::nil().to_string())
            );
        }
        let expected_promote_calls = if pipeline
            .stages
            .iter()
            .any(|stage| stage.kind == PipelineStageKind::PromoteBotProd)
        {
            1
        } else {
            0
        };
        assert_eq!(
            promote_calls.lock().map(|calls| calls.len()).unwrap_or(0),
            expected_promote_calls
        );

        // Reconnect: the live progress frame survives JSON serialization with
        // a structured no_tests status and the actual reason.
        let live_events = state.events();
        let live = live_events
            .iter()
            .find(|event| {
                event.stage_id.as_deref() == Some("build_test")
                    && event.stage_status.as_deref() == Some("no_tests")
            })
            .expect("live no_tests pipeline stage event");
        assert_eq!(live.stage_error.as_deref(), Some(expected_reason));
        let reconnected: VibeProgressEvent =
            serde_json::from_str(&serde_json::to_string(live).expect("serialize live event"))
                .expect("deserialize live event");
        assert_eq!(reconnected.stage_status.as_deref(), Some("no_tests"));
        assert_eq!(reconnected.stage_error.as_deref(), Some(expected_reason));
        assert_eq!(reconnected.stage_id.as_deref(), Some("build_test"));

        // History reload: telemetry persisted as JSON keeps the same
        // structured outcome and reason, and never counts as a passed test.
        let telemetry_events = telemetry.get_events_for_run(run_id, 200).await;
        let persisted = telemetry_events
            .iter()
            .find(|event| {
                event.tool_name.as_deref() == Some("pipeline/build_test")
                    && event.event_type == VibeTelemetryEventType::ToolCallSkipped
            })
            .expect("persisted no_tests stage event");
        assert_eq!(
            persisted
                .metadata
                .get("pipeline_stage_status")
                .map(String::as_str),
            Some("no_tests")
        );
        assert_eq!(
            persisted
                .metadata
                .get("pipeline_stage_error")
                .map(String::as_str),
            Some(expected_reason)
        );
        assert!(!persisted.success);
        let reloaded: VibeTelemetryEvent = serde_json::from_str(
            &serde_json::to_string(persisted).expect("serialize telemetry"),
        )
        .expect("deserialize telemetry");
        assert_eq!(
            reloaded
                .metadata
                .get("pipeline_stage_status")
                .map(String::as_str),
            Some("no_tests")
        );
        assert_eq!(
            reloaded
                .metadata
                .get("pipeline_stage_error")
                .map(String::as_str),
            Some(expected_reason)
        );
        assert!(!telemetry_events.iter().any(|event| {
            event.metadata.get("pipeline_stage_id").map(String::as_str) == Some("build_test")
                && matches!(
                    event.event_type,
                    VibeTelemetryEventType::ToolCallCompleted
                        | VibeTelemetryEventType::ToolCallFailed
                )
        }));
        let metrics = telemetry.get_run_metrics(run_id).await.expect("run metrics");
        let completed_stages = report
            .stages
            .iter()
            .filter(|stage_report| stage_report.status == StageStatus::Completed)
            .count() as u32;
        assert_eq!(metrics.total_tool_calls, completed_stages);
        assert_eq!(metrics.successful_tool_calls, completed_stages);
        assert_eq!(metrics.failed_tool_calls, 0);
    }
    let _ = std::fs::remove_dir_all(&tmp);
    restore_workspace_root(previous);
}

struct SuiteCase {
    report: PipelineRunReport,
    test_attempts: Arc<AtomicUsize>,
    publish_attempts: Arc<AtomicUsize>,
}

async fn run_suite_case(
    handler: ToolHandler,
    limits: BudgetLimits,
    cancelled: bool,
    project: Option<&str>,
) -> SuiteCase {
    let test_attempts = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&test_attempts);
    let test_handler: ToolHandler = Arc::new(move |args, state| {
        counted.fetch_add(1, Ordering::SeqCst);
        handler(args, state)
    });
    let publish_attempts = Arc::new(AtomicUsize::new(0));
    let counted_publish = Arc::clone(&publish_attempts);
    let publish_handler: ToolHandler = Arc::new(move |_, _| {
        counted_publish.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { super::no_tests_fixture::ok_result() })
    });
    let registry = Arc::new(ToolRegistry::new());
    registry
        .register(fixture_descriptor("test/run"), test_handler)
        .await;
    registry
        .register(fixture_descriptor("bot/deploy-prod"), publish_handler)
        .await;
    let executor = VibeToolExecutor::new(registry);
    let pipeline = RunPipeline {
        pipeline_id: "fixture/suite-outcomes".to_string(),
        use_case: VibeUseCase::SoftwareDevelopment,
        stages: vec![
            stage("test", PipelineStageKind::BuildTest, 5),
            stage("publish", PipelineStageKind::PromoteBotProd, 5),
        ],
    };
    let state = CapturingState::new();
    let run_id = Uuid::new_v4();
    if cancelled {
        let mut run = VibeRun::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            "deploy".to_string(),
            VibeRunConfig::default(),
        );
        run.run_id = run_id;
        run.transition(VibeRunState::Running);
        run.transition(VibeRunState::Cancelled);
        state.runs.write().await.insert(run_id, run);
    }
    let report = PipelineEngine::new(Arc::new(VibeTelemetry::new()))
        .run_with_limits(
            &pipeline,
            &executor,
            &state,
            &PipelineRunContext {
                run_id,
                use_case: VibeUseCase::SoftwareDevelopment,
                intent: "deploy",
                project_id: None,
                project_name: project,
                user_id: Uuid::nil(),
            },
            limits,
        )
        .await;
    SuiteCase {
        report,
        test_attempts,
        publish_attempts,
    }
}

#[tokio::test]
async fn configured_suite_outcomes_are_distinct_and_invoked_once() {
    let passed = run_suite_case(ok_handler(), BudgetLimits::default(), false, None).await;
    assert_eq!(passed.test_attempts.load(Ordering::SeqCst), 1);
    assert_eq!(passed.publish_attempts.load(Ordering::SeqCst), 1);
    assert_eq!(passed.report.stages[0].status, StageStatus::Completed);
    assert_eq!(passed.report.stages[1].status, StageStatus::Completed);

    let failing_handler: ToolHandler = Arc::new(|_, _| {
        Box::pin(async {
            VibeToolResult {
                success: false,
                data: serde_json::Value::Null,
                error: Some("suite failed: 1 test failed".to_string()),
                latency_ms: 0,
            }
        })
    });
    let failed = run_suite_case(failing_handler, BudgetLimits::default(), false, None).await;
    assert_eq!(failed.test_attempts.load(Ordering::SeqCst), 1);
    assert_eq!(failed.publish_attempts.load(Ordering::SeqCst), 0);
    assert_eq!(failed.report.stages[0].status, StageStatus::Failed);
    assert!(failed.report.stages[0]
        .error
        .as_deref()
        .is_some_and(|error| error.contains("1 test failed")));
    assert_eq!(failed.report.stages[1].status, StageStatus::Skipped);

    let slow_handler: ToolHandler = Arc::new(|_, _| {
        Box::pin(async {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            super::no_tests_fixture::ok_result()
        })
    });
    let limits = BudgetLimits::from_values(Some(1), Some(1), Some(0), None);
    let timed_out = run_suite_case(slow_handler, limits, false, None).await;
    assert_eq!(timed_out.test_attempts.load(Ordering::SeqCst), 1);
    assert_eq!(timed_out.publish_attempts.load(Ordering::SeqCst), 0);
    assert_eq!(timed_out.report.stages[0].status, StageStatus::TimedOut);
    assert!(timed_out.report.stages[0]
        .error
        .as_deref()
        .is_some_and(|error| error.contains("budget")));
    assert_eq!(timed_out.report.stages[1].status, StageStatus::Skipped);

    let cancelled = run_suite_case(ok_handler(), BudgetLimits::default(), true, None).await;
    assert_eq!(cancelled.test_attempts.load(Ordering::SeqCst), 0);
    assert_eq!(cancelled.publish_attempts.load(Ordering::SeqCst), 0);
    assert!(cancelled.report.stages.iter().all(|stage_report| {
        stage_report.status == StageStatus::Skipped
            && stage_report.error.as_deref() == Some("Run cancelled")
    }));
    assert_ne!(StageStatus::Completed, StageStatus::NoTests);
    assert_ne!(StageStatus::Failed, StageStatus::TimedOut);
}

#[tokio::test]
async fn cancellation_between_live_stages_skips_remaining_tool_dispatch(
) -> Result<(), Box<dyn std::error::Error>> {
    // This models the real worker boundary: the first tool is already in
    // flight when the cancel endpoint marks the shared run snapshot. The
    // pipeline must finish that in-flight call but dispatch no later stage.
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let attempts = Arc::new(AtomicUsize::new(0));
    let first_started = Arc::clone(&started);
    let first_release = Arc::clone(&release);
    let first_attempts = Arc::clone(&attempts);
    let first: ToolHandler = Arc::new(move |_, _| {
        first_attempts.fetch_add(1, Ordering::SeqCst);
        first_started.notify_one();
        let release = Arc::clone(&first_release);
        Box::pin(async move {
            release.notified().await;
            super::no_tests_fixture::ok_result()
        })
    });
    let publish_attempts = Arc::new(AtomicUsize::new(0));
    let publish_count = Arc::clone(&publish_attempts);
    let publish: ToolHandler = Arc::new(move |_, _| {
        publish_count.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { super::no_tests_fixture::ok_result() })
    });

    let registry = Arc::new(ToolRegistry::new());
    registry.register(fixture_descriptor("test/run"), first).await;
    registry
        .register(fixture_descriptor("bot/deploy-prod"), publish)
        .await;
    let executor = VibeToolExecutor::new(registry);
    let state = Arc::new(CapturingState::new());
    let run_id = Uuid::new_v4();
    let mut live = VibeRun::new(
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
        "deploy".to_string(),
        VibeRunConfig::default(),
    );
    live.run_id = run_id;
    live.transition(VibeRunState::Running);
    state.runs.write().await.insert(run_id, live);

    let pipeline = RunPipeline {
        pipeline_id: "fixture/cancel-between-stages".to_string(),
        use_case: VibeUseCase::SoftwareDevelopment,
        stages: vec![
            stage("test", PipelineStageKind::BuildTest, 5),
            stage("publish", PipelineStageKind::PromoteBotProd, 5),
        ],
    };
    let run_state = Arc::clone(&state);
    let worker = tokio::spawn(async move {
        PipelineEngine::new(Arc::new(VibeTelemetry::new()))
            .run(
                &pipeline,
                &executor,
                run_state.as_ref(),
                &PipelineRunContext {
                    run_id,
                    use_case: VibeUseCase::SoftwareDevelopment,
                    intent: "deploy",
                    project_id: None,
                    project_name: None,
                    user_id: Uuid::nil(),
                },
            )
            .await
    });

    let deadline = std::time::Duration::from_secs(5);
    tokio::time::timeout(deadline, started.notified()).await?;
    {
        let mut runs = state.runs.write().await;
        let run = runs.get_mut(&run_id).ok_or("missing live fixture run")?;
        run.transition(VibeRunState::Cancelled);
    }
    release.notify_one();
    let report = tokio::time::timeout(deadline, worker).await??;

    assert_eq!(attempts.load(Ordering::SeqCst), 1);
    assert_eq!(publish_attempts.load(Ordering::SeqCst), 0);
    assert_eq!(report.stages[0].status, StageStatus::Completed);
    assert_eq!(report.stages[1].status, StageStatus::Skipped);
    assert_eq!(report.stages[1].error.as_deref(), Some("Run cancelled"));
    Ok(())
}

#[tokio::test]
async fn unavailable_test_runner_is_a_failure_not_a_clean_pass() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-pipeline-4457-{}", Uuid::new_v4()));
    let previous = set_workspace_root(&tmp);
    let project = "pkg-configured-suite-4457";
    ensure_workspace(project).expect("create workspace");
    write_rel_file(
        project,
        "package.json",
        br#"{"name":"pkg-configured-suite-4457","scripts":{"test":"node --test"}}"#,
    )
    .expect("write configured package.json");
    let real = crate::harness::test_tools::test_run();
    let runner_handler: ToolHandler = Arc::new(move |args, state| real(args, state));
    let case = run_suite_case(
        runner_handler,
        BudgetLimits::default(),
        false,
        Some(project),
    )
    .await;
    assert_eq!(case.test_attempts.load(Ordering::SeqCst), 1);
    assert_eq!(case.publish_attempts.load(Ordering::SeqCst), 0);
    assert_eq!(case.report.stages[0].status, StageStatus::Failed);
    assert_ne!(case.report.stages[0].status, StageStatus::Completed);
    assert_ne!(case.report.stages[0].status, StageStatus::NoTests);
    assert!(
        case.report.stages[0]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("command not in allowlist: npm")),
        "missing runtime must not be presented as a pass: {:?}",
        case.report.stages[0]
    );
    assert_eq!(case.report.stages[1].status, StageStatus::Skipped);
    let _ = std::fs::remove_dir_all(&tmp);
    restore_workspace_root(previous);
}
