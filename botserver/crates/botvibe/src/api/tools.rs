//! `api::tools` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

/// Upper bound on tool-call loops per run (#925).
pub(crate) const MAX_TOOL_CALLS: u32 = 500;

/// Heuristic for #1286: is this intent a MODifying turn (tools that write to
/// the project workspace) or a read-only query? Only modifying turns take
/// the project's exclusive edit lock; read-only queries stay parallel.
pub(crate) fn is_modifying_intent(intent: &str) -> bool {
    const MODIFY_HINTS: &[&str] = &[
        "create",
        "make",
        "build",
        "write",
        "generate",
        "develop",
        "add",
        "change",
        "update",
        "edit",
        "refactor",
        "fix",
        "remove",
        "delete",
        "rename",
        "deploy",
        "run",
        "modify",
        "implement",
        "replace",
        "move",
        "crie",
        "criar",
        "mude",
        "mudar",
        "atualize",
        "atualizar",
        "edite",
        "editar",
        "adicione",
        "adiccionar",
        "corrija",
        "corrigir",
        "remova",
        "remover",
        "implemente",
        "implementar",
    ];
    let lower = intent.to_lowercase();
    // Bounded scan: the intent is already capped at MAX_INTENT_CHARS.
    MODIFY_HINTS.iter().any(|h| {
        lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == *h)
    })
}

#[derive(Debug, Deserialize)]
pub struct CreateRunRequest {
    pub intent: String,
    /// Bot this run operates on. When absent, falls back to the default bot.
    /// The frontend passes the authenticated session's bot so runs are scoped
    /// to the user's tenant (not the global default).
    pub bot_id: Option<Uuid>,
    pub use_case: Option<String>,
    pub lang: Option<String>,
    pub auto_approve: Option<bool>,
    pub max_tool_calls: Option<u32>,
    pub timeout_seconds: Option<u64>,
    pub model: Option<String>,
    /// Vibe agent slot: `reasoning` | `agentic` | `fast`. Resolves the
    /// per-agent LLM provider configured in Settings → Vibe.
    pub agent: Option<String>,
    pub budget_cents: Option<u64>,
    /// vibe33 #811 — when "deploy", the run executes through the graph
    /// (PipelineEngine, approval-gated deploy pipeline) instead of the
    /// agent loop.
    pub pipeline_mode: Option<String>,
    /// Vibe project this run operates on (uuid string). When set, the
    /// deploy pipeline and the agent's harness tools resolve the project
    /// workspace instead of guessing from the intent text.
    pub project_id: Option<String>,
    /// Project name (workspace key) — the value the agent passes to
    /// file/run/git tools as `project`.
    pub project_name: Option<String>,
    /// Source-control mode for a project auto-created by this run:
    /// `native` (default), `git` (Forgejo-backed) or `github` (clone an
    /// external repository — see `clone_url`).
    pub source_control: Option<String>,
    /// External repository URL for `source_control = "github"` projects
    /// auto-created by this run.
    pub clone_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct GetRunResponse {
    pub run_id: Uuid,
    pub bot_id: Uuid,
    pub session_id: Uuid,
    pub state: String,
    pub use_case: String,
    pub intent: String,
    pub tool_call_count: usize,
    /// #1394 — name of the most recent executed tool call, so chat/Runner Log
    /// can say WHAT the agent is doing instead of only counting calls.
    pub last_tool_name: Option<String>,
    pub last_tool_success: Option<bool>,
    pub last_tool_error: Option<String>,
    pub last_result_summary: Option<String>,
    /// Bounded description of the last useful check/tool result (entry,
    /// tests, readiness or workspace operation) shown in Properties, Run Dock
    /// and Chat (#4467).
    #[serde(default)]
    pub last_useful_check: Option<String>,
    pub failed_tool_call_count: usize,
    pub skipped_tool_call_count: usize,
    pub retried_tool_call_count: usize,
    /// Model turns (`llm/chat`) are accounted separately from tool calls.
    pub model_call_count: usize,
    pub token_usage: u64,
    pub current_operation: Option<String>,
    pub waiting_condition: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub error: Option<String>,
    /// Tool requests skipped when the configured tool-call limit was reached.
    #[serde(default)]
    pub skipped_tool_calls: Vec<String>,
    /// Run budget in cents (from `VibeRunConfig`) so the Run Dock budget
    /// meter survives a page reload / persisted-run re-focus (#930).
    pub budget_cents: u64,
    pub lang: String,
    pub model: Option<String>,
    pub max_tool_calls: u32,
    pub auto_approve: bool,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// "deploy" when the run executed the production pipeline; None for
    /// development runs. Lets the UI skip dev-only actions (like opening
    /// the dev browser) after a deploy run (#1271).
    pub pipeline_mode: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ListToolsResponse {
    pub tools: Vec<ToolDescriptor>,
}

/// #2541 — bounded rebuild of the live run map from the durable store at
/// boot. The Postgres `vibe_runs` table is the source of truth; this map is a
/// latency cache. Bounded so a long-lived install cannot hydrate an
/// unbounded number of rows into memory.
pub(crate) const BOOT_RUN_REBUILD_LIMIT: i64 = 500;

/// Rebuilds the in-memory run map from the persisted snapshot. Live entries
/// win over persisted ones for the same id (they carry fresher in-flight
/// state). Pure so the rebuild contract is unit-testable without a DB (#2541).
pub(crate) fn rebuild_run_map(
    persisted: Vec<VibeRun>,
    live: HashMap<Uuid, VibeRun>,
) -> HashMap<Uuid, VibeRun> {
    let mut rebuilt = HashMap::with_capacity(persisted.len() + live.len());
    for run in persisted {
        rebuilt.insert(run.run_id, run);
    }
    rebuilt.extend(live);
    rebuilt
}

pub(crate) struct VibeApiInner {
    pub(crate) state: Arc<dyn VibeState>,
    pub(crate) prompt_manager: Arc<VibePromptManager>,
    pub(crate) tool_executor: Arc<VibeToolExecutor>,
    pub(crate) telemetry: Arc<VibeTelemetry>,
    pub(crate) permissions: crate::permissions::PermissionEngineRef,
    pub(crate) skills: Arc<crate::skills::SkillStore>,
    pub(crate) runs: Arc<RwLock<HashMap<Uuid, VibeRun>>>,
    pub(crate) runs_store: crate::run_store::VibeRunStore,
    pub(crate) project_registry: ProjectRegistryRef,
    pub(crate) project_rbac: crate::rbac::ProjectRbac,
    /// #1286 — per-project edit locks: one exclusive write slot per project
    /// so parallel multi-chat sessions queue instead of interleaving writes.
    pub(crate) project_locks: Arc<crate::project_locks::ProjectLockRegistry>,
}

/// Bundled security dependencies (permissions + skills) wired into the Vibe
/// API, grouped so the router keeps a readable signature.
pub struct VibeSecurityDeps {
    pub permissions: crate::permissions::PermissionEngineRef,
    pub skills: Arc<crate::skills::SkillStore>,
}

/// Everything the Vibe API router is wired with, grouped so the router keeps a
/// short signature.
pub struct VibeApiDeps {
    pub state: Arc<dyn VibeState>,
    pub prompt_manager: Arc<VibePromptManager>,
    pub tool_executor: Arc<VibeToolExecutor>,
    pub telemetry: Arc<VibeTelemetry>,
    pub security: VibeSecurityDeps,
    pub pool: crate::types::DbPool,
    pub project_registry: ProjectRegistryRef,
    pub project_rbac: crate::rbac::ProjectRbac,
}

pub fn router(deps: VibeApiDeps) -> axum::Router {
    let VibeApiDeps {
        state,
        prompt_manager,
        tool_executor,
        telemetry,
        security,
        pool,
        project_registry,
        project_rbac,
    } = deps;
    // #2541 — rebuild run status from the durable store at boot instead of
    // starting with an empty map. Boot reconciliation (recover_orphaned_runs)
    // has already folded stale live rows into `failed`, so the hydrated map
    // reports a truthful terminal state rather than a silent "not found".
    let runs_store = crate::run_store::VibeRunStore::new(pool.clone());
    let boot_runs = rebuild_run_map(runs_store.list_runs(BOOT_RUN_REBUILD_LIMIT), HashMap::new());
    let api = Arc::new(VibeApiInner {
        state,
        prompt_manager,
        tool_executor,
        telemetry,
        permissions: security.permissions,
        skills: security.skills,
        runs: Arc::new(RwLock::new(boot_runs)),
        runs_store,
        project_registry,
        project_rbac,
        project_locks: Arc::new(crate::project_locks::ProjectLockRegistry::new()),
    });
    axum::Router::new()
        .route("/api/vibe/run", axum::routing::post(create_run))
        .route("/api/vibe/run/:run_id", axum::routing::get(get_run))
        .route(
            "/api/vibe/run/:run_id/retry",
            axum::routing::post(super::retry::retry_run),
        )
        .route(
            "/api/vibe/run/:run_id/cancel",
            axum::routing::post(cancel_run),
        )
        .route("/api/vibe/runs", axum::routing::get(list_runs))
        .route("/api/vibe/tools", axum::routing::get(list_tools))
        .route(
            "/api/vibe/tools/:use_case",
            axum::routing::get(list_tools_for_use_case),
        )
        // #4337 — authenticated MCP surface for the live Vibe command registry.
        .route(
            "/api/vibe/mcp",
            axum::routing::get(super::mcp::vibe_mcp_info).post(super::mcp::vibe_mcp_rpc),
        )
        .route("/api/vibe/metrics", axum::routing::get(get_global_metrics))
        .route(
            "/api/vibe/metrics/:run_id",
            axum::routing::get(get_run_metrics),
        )
        .route(
            "/api/vibe/events/:run_id",
            axum::routing::get(get_run_events),
        )
        .route(
            "/api/vibe/run/:run_id/grounding",
            axum::routing::get(crate::grounding::get_run_grounding),
        )
        .route(
            "/api/vibe/run/:run_id/execute",
            axum::routing::post(execute_run),
        )
        // #1290 — direct single-tool execution: the UI/REST callers invoke
        // `publish/project` etc. without spinning up a run. RBAC route rules
        // open POST /api/vibe/tools/** to authenticated users; deploy-grade
        // tools enforce roles + metering inside their handlers. The tool
        // name is a QUERY param (`?name=publish/project`) because axum's
        // matchit params never match `/`, and every vibe tool name contains
        // one (e.g. `publish/project`, `git/log`).
        .route(
            "/api/vibe/tools/call",
            axum::routing::post(execute_tool_direct),
        )
        .route(
            "/api/vibe/graph/:use_case",
            axum::routing::get(crate::knowledge_graph::get_knowledge_graph),
        )
        .route(
            "/api/vibe/graph/run/:run_id",
            axum::routing::get(crate::knowledge_graph::get_run_graph),
        )
        .route(
            "/api/vibe/projects/:project_id/conversation",
            axum::routing::get(export_project_conversation),
        )
        .route(
            "/api/vibe/capabilities",
            axum::routing::get(list_capabilities),
        )
        .route(
            "/api/vibe/capabilities/:use_case",
            axum::routing::get(list_capabilities_for_use_case),
        )
        .route(
            "/api/vibe/pipeline/:use_case",
            axum::routing::get(get_pipeline),
        )
        // #1288 — enterprise site lifecycle on the proxy container.
        .route(
            "/api/vibe/projects/:project_id/site",
            axum::routing::delete(unpublish_project_site),
        )
        .route(
            "/api/vibe/projects/:project_id/site/rollback",
            axum::routing::post(rollback_project_site),
        )
        // #1290 — promote the current DEV release to PROD; `?env=development`
        // rolls the DEV site back instead.
        .route(
            "/api/vibe/projects/:project_id/site/promote",
            axum::routing::post(promote_project_site),
        )
        .layer(axum::Extension(api))
}

#[derive(Debug, Deserialize)]
pub(crate) struct DirectToolRequest {
    #[serde(flatten)]
    pub(crate) arguments: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DirectToolParams {
    pub(crate) name: String,
}

/// #1290 — POST /api/vibe/tools/call?name=publish/project — execute a single
/// registered vibe tool directly (no run). The payload body is passed to the
/// tool as its arguments. Tools flagged `requires_approval` are refused here:
/// the direct path has no approval surface — callers go through the run flow
/// instead.
pub(crate) async fn execute_tool_direct(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<DirectToolParams>,
    Json(body): Json<DirectToolRequest>,
) -> Response {
    let tool_name = params.name;
    // SECURITY (GHSA-hw47-fqcr-xc6x): the direct path has no project run,
    // approval surface or VM boundary. Host-executing tools must go through
    // the caller-authorized project VM instead; refusing them here closes the
    // `POST /api/vibe/tools/call?name=shell/run` RCE path before any process
    // is spawned.
    if matches!(tool_name.as_str(), "shell/run" | "test/run") {
        warn!("Vibe direct tool '{tool_name}' refused: host execution requires a project VM run");
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "success": false,
                "tool": tool_name,
                "result": serde_json::Value::Null,
                "error": "this tool executes commands and is only available through an authorized project run",
                "latency_ms": 0,
                "requires_approval": false,
                "failure_kind": "refused"
            })),
        )
            .into_response();
    }
    // Audit line: only a short prefix of the user id goes to the log; the
    // full id remains on the call record (on_behalf_of_user) for tracing.
    botlog::safe_info!(
        "Vibe direct tool call '{tool_name}' by user {}",
        user.user_id.as_simple()
    );
    // Honor the global permission mode exactly like the agent loop: in
    // Bypass mode destructive/deploy tools run without the approval gate;
    // otherwise they are refused here (no approval surface on this path).
    let mode = api.permissions.mode().await;
    let needs_approval = api.permissions.requires_approval(false, &tool_name, mode);
    if needs_approval && !matches!(mode, crate::permissions::PermissionMode::Bypass) {
        warn!("Vibe direct tool '{tool_name}' refused: interactive approval required");
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "success": false,
                "tool": tool_name,
                "result": serde_json::Value::Null,
                "error": "tool requires interactive approval; it is not available through this direct tool path",
                "latency_ms": 0,
                "requires_approval": true,
                "failure_kind": "refused"
            })),
        )
            .into_response();
    }
    let mut arguments = body.arguments;
    // #1280/#1291/#2751 — deploy/domain tools are RBAC-gated downstream; the
    // tool runs server-side without a session, so stamp the CALLING user's id
    // into the arguments exactly like the agent loop does (never silently
    // privileged: a client-supplied `on_behalf_of_user` is overwritten here).
    crate::tool_executor::stamp_acting_user(&tool_name, &mut arguments, user.user_id);
    let mut call =
        crate::types::VibeToolCall::new(Uuid::nil(), tool_name.clone(), arguments, needs_approval);
    if matches!(mode, crate::permissions::PermissionMode::Bypass) {
        call.approved = true;
    }
    let started = std::time::Instant::now();
    let result = api
        .tool_executor
        .execute(
            &mut call,
            crate::types::VibeUseCase::SoftwareDevelopment,
            api.state.as_ref(),
        )
        .await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(()) => match call.result.as_ref() {
            Some(recorded) if recorded.success => Json(serde_json::json!({
                "success": true,
                "tool": tool_name,
                "result": recorded.data,
                "latency_ms": recorded.latency_ms,
            }))
            .into_response(),
            recorded => {
                let failure_kind = if recorded.is_some() {
                    "handler_failed"
                } else {
                    "missing_result"
                };
                let error = call
                    .recorded_failure()
                    .unwrap_or_else(|| format!("tool '{tool_name}' failed without a result"));
                let latency_ms = recorded
                    .map(|r| r.latency_ms)
                    .unwrap_or(elapsed_ms);
                warn!("Vibe direct tool '{tool_name}' failed: {error}");
                (
                    axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({
                        "success": false,
                        "tool": tool_name,
                        "result": recorded.map(|r| r.data.clone()),
                        "error": error,
                        "latency_ms": latency_ms,
                        "requires_approval": call.requires_approval,
                        "failure_kind": failure_kind,
                    })),
                )
                    .into_response()
            }
        },
        Err(e) => {
            warn!("Vibe direct tool '{tool_name}' failed: {e}");
            let failure_kind = dispatch_failure_kind(&e);
            let status = match failure_kind {
                "unknown_tool" => axum::http::StatusCode::NOT_FOUND,
                "invalid_arguments" => axum::http::StatusCode::BAD_REQUEST,
                _ => axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            };
            let latency_ms = call
                .result
                .as_ref()
                .map(|recorded| recorded.latency_ms)
                .unwrap_or(elapsed_ms);
            let result_payload = call
                .result
                .as_ref()
                .map(|recorded| recorded.data.clone())
                .unwrap_or(serde_json::Value::Null);
            (
                status,
                Json(serde_json::json!({
                    "success": false,
                    "tool": tool_name,
                    "result": result_payload,
                    "error": e,
                    "latency_ms": latency_ms,
                    "requires_approval": call.requires_approval,
                    "failure_kind": failure_kind,
                })),
            )
                .into_response()
        }
    }
}

pub(crate) fn run_to_response(run: &VibeRun) -> GetRunResponse {
    let executed: Vec<&crate::types::VibeToolCall> = run.executed_tool_calls().collect();
    let last_call = executed.last().copied();
    let failed_tool_call_count = executed
        .iter()
        .filter(|call| call.executed_failure())
        .count();
    let skipped_tool_call_count =
        run.skipped_tool_calls.len() + run.tool_calls.iter().filter(|call| call.skipped).count();
    let retried_tool_call_count = executed
        .iter()
        .filter(|call| call.retry_count() > 0)
        .count();
    let last_tool_success = last_call.and_then(|call| call.result.as_ref().map(|r| r.success));
    let last_tool_error = last_call.and_then(|call| call.recorded_failure());
    let last_result_summary = last_call.and_then(|call| {
        let result = call.result.as_ref()?;
        if result.success {
            let text = if result.data.is_null() {
                "no data returned".to_string()
            } else {
                result.data.to_string()
            };
            Some(truncate_chars(&text, 240).to_string())
        } else {
            None
        }
    });
    let last_useful_check = last_call.and_then(|call| {
        let result = call.result.as_ref()?;
        if result.success {
            let text = if result.data.is_null() {
                "no data returned".to_string()
            } else {
                result.data.to_string()
            };
            Some(format!(
                "{}: {}",
                call.tool_name,
                truncate_chars(&text, 160)
            ))
        } else {
            let reason = call
                .recorded_failure()
                .unwrap_or_else(|| "reported failure".to_string());
            Some(format!(
                "{}: {}",
                call.tool_name,
                truncate_chars(&reason, 160)
            ))
        }
    });
    let terminal = run.state.is_terminal();
    let current_operation = if terminal {
        None
    } else {
        run.current_operation.clone()
    };
    let waiting_condition = if terminal {
        None
    } else {
        run.waiting_condition.clone().or_else(|| {
            (run.state == VibeRunState::Running
                && !executed.is_empty()
                && current_operation.is_none())
            .then(|| "Waiting for model response".to_string())
        })
    };
    GetRunResponse {
        run_id: run.run_id,
        bot_id: run.bot_id,
        session_id: run.session_id,
        state: run.state.to_string(),
        use_case: run.use_case.to_string(),
        intent: run.intent.clone(),
        tool_call_count: executed.len(),
        last_tool_name: last_call.map(|call| call.tool_name.clone()),
        last_tool_success,
        last_tool_error,
        last_result_summary,
        last_useful_check,
        failed_tool_call_count,
        skipped_tool_call_count,
        retried_tool_call_count,
        model_call_count: 0,
        token_usage: 0,
        current_operation,
        waiting_condition,
        created_at: run.created_at.to_rfc3339(),
        updated_at: run.updated_at.to_rfc3339(),
        completed_at: run.completed_at.map(|t| t.to_rfc3339()),
        error: run.error.clone(),
        skipped_tool_calls: run.skipped_tool_calls.clone(),
        budget_cents: run.config.budget_cents,
        lang: run.config.lang.clone(),
        model: run.config.model.clone(),
        max_tool_calls: run.config.max_tool_calls,
        auto_approve: run.config.auto_approve,
        project_id: run.config.project_id.clone(),
        project_name: run.config.project_name.clone(),
        pipeline_mode: run.config.pipeline_mode.clone(),
    }
}

/// #1190 — conversation export: every run for a project plus its tool-event
/// timeline, as one JSON document (chat/WhatsApp can attach it to a reply).
pub(crate) async fn export_project_conversation(
    Extension(api): Extension<Arc<VibeApiInner>>,
    axum::extract::Path(project_id): axum::extract::Path<Uuid>,
) -> impl IntoResponse {
    let want = project_id.to_string();
    let (live, persisted) = {
        let runs = api.runs.read().await;
        (runs.clone(), api.runs_store.list_runs(200))
    };
    let mut merged: Vec<VibeRun> = persisted;
    for run in live.into_values() {
        if let Some(existing) = merged.iter_mut().find(|r| r.run_id == run.run_id) {
            *existing = run;
        } else {
            merged.push(run);
        }
    }
    merged.sort_by_key(|r| r.created_at);

    let mut conversation: Vec<serde_json::Value> = Vec::new();
    for run in merged {
        if run.config.project_id.as_deref() != Some(&want) {
            continue;
        }
        let events = api.telemetry.get_events_for_run(run.run_id, 200).await;
        let run_json = match serde_json::to_value(&run) {
            Ok(v) => v,
            Err(e) => {
                log::error!("Vibe conversation export: serialize run: {e}");
                continue;
            }
        };
        let events_json = match serde_json::to_value(&events) {
            Ok(v) => v,
            Err(e) => {
                log::error!("Vibe conversation export: serialize events: {e}");
                serde_json::Value::Array(Vec::new())
            }
        };
        conversation.push(serde_json::json!({
            "run": run_json,
            "events": events_json,
        }));
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "success": true,
            "project_id": project_id,
            "conversation": conversation,
        })),
    )
}

pub(crate) async fn list_tools(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Query(query): Query<ScopedToolsQuery>,
) -> impl IntoResponse {
    let tools = api
        .tool_executor
        .list_tools_scoped(api.state.db_pool(), query.project_id.as_deref())
        .await;
    Json(ListToolsResponse { tools })
}

pub(crate) async fn list_capabilities(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Query(query): Query<ScopedToolsQuery>,
) -> impl IntoResponse {
    let tools = api
        .tool_executor
        .list_tools_scoped(api.state.db_pool(), query.project_id.as_deref())
        .await;
    let capabilities = crate::capability_registry::build_capabilities(&tools);
    Json(CapabilitiesResponse {
        success: true,
        capabilities,
        error: None,
    })
}
