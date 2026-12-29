//! #4457 — verify no-tests metadata survives PostgreSQL telemetry hydration.

use super::no_tests_fixture::{counting_test_handler, fixture_descriptor, CapturingState};
use super::*;
use crate::harness::{
    ensure_workspace, restore_workspace_root, set_workspace_root, write_rel_file,
    WORKSPACE_ENV_LOCK,
};
use crate::tool_executor::ToolRegistry;
use crate::types::VibeTelemetryEventType;
use diesel::connection::SimpleConnection;
use std::sync::atomic::{AtomicUsize, Ordering};

#[tokio::test]
#[ignore = "requires BOTVIBE_TEST_DATABASE_URL; uses an isolated PostgreSQL temporary table"]
async fn persisted_no_tests_stage_survives_telemetry_rehydration(
) -> Result<(), Box<dyn std::error::Error>> {
    let _workspace_guard = WORKSPACE_ENV_LOCK.lock().await;
    let database_url = std::env::var("BOTVIBE_TEST_DATABASE_URL").map_err(|error| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("BOTVIBE_TEST_DATABASE_URL must be set: {error}"),
        )
    })?;
    if database_url.trim().is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "BOTVIBE_TEST_DATABASE_URL must not be empty",
        )
        .into());
    }

    // A single pooled connection keeps this TEMP table private to this test
    // and available to both write-through and hydration queries.
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&database_url);
    let pool = diesel::r2d2::Pool::builder().max_size(1).build(manager)?;
    {
        let mut conn = pool.get()?;
        conn.batch_execute(
            "CREATE TEMP TABLE vibe_telemetry (
                event_id UUID PRIMARY KEY,
                run_id UUID NOT NULL,
                event_type TEXT NOT NULL,
                tool_name TEXT,
                use_case TEXT NOT NULL,
                latency_ms BIGINT NOT NULL,
                tokens_used INTEGER,
                estimated_cost DOUBLE PRECISION NOT NULL,
                success BOOLEAN NOT NULL,
                error TEXT,
                timestamp TIMESTAMPTZ NOT NULL,
                metadata JSONB NOT NULL
            ) ON COMMIT PRESERVE ROWS",
        )?;
    }

    let project = format!("no-tests-persisted-{}", Uuid::new_v4());
    let workspace_root =
        std::env::temp_dir().join(format!("vibe-pipeline-4457-{}", Uuid::new_v4()));
    struct FixtureRoot(std::path::PathBuf, Option<std::path::PathBuf>);
    impl Drop for FixtureRoot {
        fn drop(&mut self) {
            restore_workspace_root(self.1.take());
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let previous_root = set_workspace_root(&workspace_root);
    let _root = FixtureRoot(workspace_root, previous_root);
    ensure_workspace(&project)?;
    write_rel_file(
        &project,
        "index.html",
        b"<!doctype html><html><body>static</body></html>",
    )?;

    let registry = Arc::new(ToolRegistry::new());
    let attempts = Arc::new(AtomicUsize::new(0));
    registry
        .register(
            fixture_descriptor("test/run"),
            counting_test_handler(Arc::clone(&attempts)),
        )
        .await;
    let executor = VibeToolExecutor::new(registry);
    let pipeline = RunPipeline {
        pipeline_id: "fixture/persisted-no-tests".to_string(),
        use_case: VibeUseCase::SoftwareDevelopment,
        stages: vec![stage("build_test", PipelineStageKind::BuildTest, 5)],
    };
    let run_id = Uuid::new_v4();
    let telemetry = Arc::new(VibeTelemetry::with_persistence(pool.clone()));
    let report = PipelineEngine::new(Arc::clone(&telemetry))
        .run(
            &pipeline,
            &executor,
            &CapturingState::new(),
            &PipelineRunContext {
                run_id,
                use_case: VibeUseCase::SoftwareDevelopment,
                intent: "check static site",
                project_id: Some("persisted-no-tests-project"),
                project_name: Some(&project),
                user_id: Uuid::nil(),
            },
        )
        .await;
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
    assert_eq!(report.stages[0].status, StageStatus::NoTests);
    assert_eq!(
        report.stages[0].error.as_deref(),
        Some("No test framework detected — nothing to run")
    );
    drop(telemetry);

    // A new telemetry instance runs the production hydration query against
    // the persisted row, unlike a serde-only round trip of the same event.
    let reloaded = VibeTelemetry::with_persistence(pool);
    let events = reloaded.get_events_for_run(run_id, 20).await;
    let outcome = events
        .iter()
        .find(|event| {
            event.tool_name.as_deref() == Some("pipeline/build_test")
                && event.event_type == VibeTelemetryEventType::ToolCallSkipped
                && event
                    .metadata
                    .get("pipeline_stage_status")
                    .map(String::as_str)
                    == Some("no_tests")
        })
        .expect("persisted no_tests stage must hydrate after telemetry restart");
    assert_eq!(
        outcome
            .metadata
            .get("pipeline_stage_error")
            .map(String::as_str),
        Some("No test framework detected — nothing to run")
    );
    assert!(!outcome.success);
    assert!(!events.iter().any(|event| {
        event.tool_name.as_deref() == Some("pipeline/build_test")
            && matches!(
                event.event_type,
                VibeTelemetryEventType::ToolCallCompleted | VibeTelemetryEventType::ToolCallFailed
            )
    }));

    Ok(())
}
