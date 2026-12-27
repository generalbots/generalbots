//! `projects_api::workspace_files` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use botsecurity_core::request_id::RequestId;

/// Map a workspace I/O failure onto an unambiguous HTTP status and stable code.
pub(crate) fn classify_workspace_error(error: &str) -> (StatusCode, &'static str) {
    let lower = error.to_ascii_lowercase();
    if lower.contains("escapes")
        || lower.contains("absolute")
        || lower.contains("nul byte")
        || lower.contains("symlink")
        || lower.contains("network paths")
    {
        (StatusCode::BAD_REQUEST, "invalid_path")
    } else if lower.contains("no such file") || lower.contains("not found") {
        (StatusCode::NOT_FOUND, "file_not_found")
    } else if lower.contains("exceeds") {
        (StatusCode::PAYLOAD_TOO_LARGE, "file_too_large")
    } else if lower.contains("is a directory") {
        (StatusCode::BAD_REQUEST, "path_is_directory")
    } else {
        (StatusCode::INTERNAL_SERVER_ERROR, "workspace_io_failed")
    }
}

pub(crate) fn ws_error(
    status: StatusCode,
    code: &str,
    project_id: Option<Uuid>,
    key: Option<String>,
    msg: String,
    request_id: Option<&str>,
) -> (StatusCode, Json<WorkspaceFilesResponse>) {
    log::error!(
        "Vibe workspace files API error request_id={request_id:?} code={code}: {msg}"
    );
    let safe = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
        .sanitize_message(&msg);
    (
        status,
        Json(WorkspaceFilesResponse {
            success: false,
            project_id,
            workspace: key,
            files: None,
            path: None,
            content: None,
            bytes: None,
            revision: None,
            error: Some(safe),
            code: Some(code.to_string()),
            request_id: request_id.map(|id| id.to_string()),
        }),
    )
}

pub(crate) fn ws_forbidden(msg: String) -> (StatusCode, Json<WorkspaceFilesResponse>) {
    log::warn!("Vibe workspace files API forbidden: {msg}");
    (
        StatusCode::FORBIDDEN,
        Json(WorkspaceFilesResponse {
            success: false,
            project_id: None,
            workspace: None,
            files: None,
            path: None,
            content: None,
            bytes: None,
            revision: None,
            error: Some(msg),
            code: Some("forbidden".to_string()),
            request_id: None,
        }),
    )
}

pub(crate) async fn list_project_files(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request_id): Extension<RequestId>,
    Path(id): Path<Uuid>,
) -> (StatusCode, Json<WorkspaceFilesResponse>) {
    let rid = request_id.id.as_str();
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Viewer) {
        return ws_forbidden(e);
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return ws_error(
                StatusCode::NOT_FOUND,
                "project_not_found",
                Some(id),
                None,
                format!("project {id} not found"),
                Some(rid),
            )
        }
        Err(e) => {
            return ws_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "workspace_unavailable",
                Some(id),
                None,
                e,
                Some(rid),
            )
        }
    };
    let key = workspace_key(&project);
    match harness::list_rel(&key, "", 0) {
        Ok(mut files) => {
            files.sort();
            let mut resp = ws_ok(id, key);
            resp.files = Some(files);
            resp.request_id = Some(request_id.id.clone());
            (StatusCode::OK, Json(resp))
        }
        Err(e) => {
            let (status, code) = classify_workspace_error(&e);
            ws_error(status, code, Some(id), Some(key), e, Some(rid))
        }
    }
}

pub(crate) async fn read_project_file(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request_id): Extension<RequestId>,
    Path(id): Path<Uuid>,
    Query(query): Query<WorkspaceFileQuery>,
) -> (StatusCode, Json<WorkspaceFilesResponse>) {
    let rid = request_id.id.as_str();
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Viewer) {
        return ws_forbidden(e);
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            let mut resp = ws_error(
                StatusCode::NOT_FOUND,
                "project_not_found",
                Some(id),
                None,
                format!("project {id} not found"),
                Some(rid),
            );
            resp.1 .0.path = Some(query.path.clone());
            return resp;
        }
        Err(e) => {
            let mut resp = ws_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "workspace_unavailable",
                Some(id),
                None,
                e,
                Some(rid),
            );
            resp.1 .0.path = Some(query.path.clone());
            return resp;
        }
    };
    let key = workspace_key(&project);
    match harness::read_rel_file(&key, &query.path, 4 * 1024 * 1024) {
        Ok(bytes) => {
            let content = String::from_utf8_lossy(&bytes).into_owned();
            let mut resp = ws_ok(id, key);
            resp.path = Some(query.path.clone());
            resp.content = Some(content);
            resp.bytes = Some(bytes.len());
            resp.revision = Some(harness::content_revision(&bytes));
            resp.request_id = Some(request_id.id.clone());
            (StatusCode::OK, Json(resp))
        }
        Err(e) => {
            let (status, code) = classify_workspace_error(&e);
            let mut resp = ws_error(status, code, Some(id), Some(key), e, Some(rid));
            resp.1 .0.path = Some(query.path.clone());
            resp
        }
    }
}

pub(crate) async fn export_project(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> (StatusCode, Json<ExportResponse>) {
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Viewer) {
        return (
            StatusCode::FORBIDDEN,
            Json(ExportResponse {
                success: false,
                project_id: Some(id),
                name: None,
                files: None,
                error: Some(e),
            }),
        );
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(ExportResponse {
                    success: false,
                    project_id: Some(id),
                    name: None,
                    files: None,
                    error: Some(format!("project {id} not found")),
                }),
            );
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ExportResponse {
                    success: false,
                    project_id: Some(id),
                    name: None,
                    files: None,
                    error: Some(e),
                }),
            );
        }
    };
    let key = workspace_key(&project);
    let paths = match harness::list_rel(&key, "", 0) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::OK,
                Json(ExportResponse {
                    success: false,
                    project_id: Some(id),
                    name: Some(project.name.clone()),
                    files: None,
                    error: Some(e),
                }),
            );
        }
    };
    let mut files: Vec<ExportFile> = Vec::new();
    for path in paths {
        if let Ok(bytes) = harness::read_rel_file(&key, &path, 4 * 1024 * 1024) {
            use base64::Engine as _;
            files.push(ExportFile {
                path,
                bytes: bytes.len(),
                content_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
            });
        }
    }
    (
        StatusCode::OK,
        Json(ExportResponse {
            success: true,
            project_id: Some(id),
            name: Some(project.name.clone()),
            files: Some(files),
            error: None,
        }),
    )
}

pub(crate) async fn create_project_pr(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<CreatePrRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Developer) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "success": false, "error": e })),
        );
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "success": false, "error": "project not found" })),
            );
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "success": false, "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botvibe::projects_api::workspace_files", None)}),
                ),
            );
        }
    };
    let result = crate::gitflow::create_pull_request(
        &project.name,
        &req.title,
        &req.head,
        &req.base,
        &req.body,
    )
    .await;
    if result.success {
        (
            StatusCode::OK,
            Json(serde_json::json!({ "success": true, "data": result.data })),
        )
    } else {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": result.error })),
        )
    }
}

// ── #1271: run the project app as a real process in the dev VM ────────────
// Run pushes the workspace files into the dev container, starts node (or a
// generated static server) as a systemd service, exposes it through a host
// proxy device and returns the URL. The app process is then visible in the
// project terminal's `ps` — previously the browser streamed workspace files
// with nothing actually running on the VM.
#[derive(Debug, Deserialize)]
pub struct RunProjectQuery {
    /// Host port for the proxy device; stable per project when omitted.
    pub port: Option<u16>,
}

/// Pure allowlist guard for host ports Vibe may expose (#2651). The dev-VM
/// proxy range is the only host port namespace Vibe owns.
pub(crate) fn is_valid_dev_port(port: u16) -> bool {
    (DEV_VM_PORT_MIN..DEV_VM_PORT_MAX).contains(&port)
}

/// A caller-supplied port is honoured only when it is both allowlisted AND
/// the deterministic port derived from the requesting project's identity.
/// Host ports are a shared namespace: a Viewer of project A must not be able
/// to bind the port owned by project B/another tenant (#2651).
pub(crate) fn is_owned_dev_port(requested: u16, owned: u16) -> bool {
    is_valid_dev_port(requested) && requested == owned
}

#[cfg(test)]
mod dev_port_tests {
    use super::{is_owned_dev_port, is_valid_dev_port};

    #[test]
    fn only_allocated_dev_ports_are_accepted() {
        assert!(is_valid_dev_port(31000));
        assert!(is_valid_dev_port(31999));
        // Exclusive upper bound plus privileged/reserved/out-of-range ports.
        for hostile in [0, 1, 22, 80, 443, 1024, 32000, u16::MAX] {
            assert!(
                !is_valid_dev_port(hostile),
                "hostile port {hostile} accepted"
            );
        }
    }

    #[test]
    fn only_the_projects_own_port_is_accepted() {
        let owned = 31007;
        assert!(is_owned_dev_port(owned, owned));
        // In-range but assigned to a different project/tenant.
        assert!(!is_owned_dev_port(31008, owned));
        // A bad owned value must never become bindable, even on an exact match.
        for hostile in [0, 22, 80, 32000, u16::MAX] {
            assert!(
                !is_owned_dev_port(hostile, hostile),
                "hostile port {hostile} accepted"
            );
        }
    }
}

pub(crate) async fn run_project_app(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(lifecycle): Extension<Arc<VmLifecycle>>,
    Extension(metering): Extension<Arc<VMetering>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<RunProjectQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = rbac.require_role(user.user_id, project_id, ProjectRole::Viewer) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "success": false, "error": e })),
        );
    }
    // #2651 — a project viewer must not be able to bind an arbitrary host
    // port (including privileged ones) through the Incus proxy device.
    if let Some(port) = query.port {
        if !is_valid_dev_port(port) {
            log::warn!("Vibe Run rejected out-of-range host port {port}");
            return super::workspace_run_tier::run_failure_response(
                StatusCode::BAD_REQUEST,
                "provision",
                "invalid dev-vm port".to_string(),
            );
        }
    }
    let project = match registry.get(project_id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "success": false, "error": "project not found" })),
            );
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "success": false, "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botvibe::projects_api::workspace_files", None)}),
                ),
            );
        }
    };
    let files =
        match super::workspace_run_tier::collect_workspace_locked(&project).await {
            Ok(f) => f,
            Err(e) => {
                return super::workspace_run_tier::run_failure_response(
                    StatusCode::BAD_REQUEST,
                    "workspace",
                    e,
                )
            }
        };
    // #1271 — a project with an empty workspace must still serve an app when
    // Run is clicked (automatic project creation skips the explicit seeding in
    // `create_project`). Seed the starter (or calculator) template on the fly
    // so the Browser never opens against a blank "No web app yet" VM.
    // #3927 — only a workspace Vibe owns gets a starter: an imported or cloned
    // checkout whose clone failed/is unfinished must go back to its remote,
    // never receive generated files that then block the retry.
    // #4516 — git-backed websites deploy committed HEAD, so an empty/dirty
    // worktree must never receive a generated starter before the proxy deploy.
    if files.is_empty() && crate::scaffold::vibe_owns_workspace(&project.source_control)
        && !crate::deploy_source::is_git_backed(&project.source_control)
    {
        let key = workspace_key(&project);
        // #1312 — same LLM-first scaffold as project creation so an
        // automatically created project also starts from AI-generated code.
        // #1445 G3 — re-seed from the REAL stored intent (the creation
        // description rides in the project payload); `None` here used to
        // yield a generic brief that diverged from the user's prompt.
        let stored_intent = project
            .payload
            .get("description")
            .and_then(|d| d.as_str())
            .map(str::trim)
            .filter(|d| !d.is_empty());
        if let Err(e) = crate::scaffold::scaffold_project_workspace(
            &key,
            &project.name,
            &project.project_type,
            project.framework.as_deref(),
            stored_intent,
        )
        .await
        {
            log::warn!(
                "Vibe run {}: seed empty workspace failed: {e}",
                project.name
            );
            return super::workspace_run_tier::run_failure_response(
                StatusCode::BAD_REQUEST,
                "workspace",
                format!("Could not prepare the project workspace: {e}"),
            );
        } else {
            log::info!(
                "Vibe run {}: seeded empty workspace before run",
                project.name
            );
        }
    }
    // #1371 — website projects NEVER provision a dev VM: they are static
    // HTMX/HTML pages served from the proxy container's shared websites dir
    // (same path as Deploy). Run stages the workspace into the project's two
    // proxy sites — the test twin `{slug}-test.{domain}` and, when the
    // request is approval-gated for production, the public `{slug}.{domain}`
    // — and returns the site URL directly. Only VM-backed kinds (`bot`,
    // `apps`) reach the `create_project_vm` path below.
    if project.project_type == "website" {
        return run_website_via_proxy(&registry, &project).await;
    }
    let files =
        match super::workspace_run_tier::collect_workspace_locked(&project).await {
            Ok(f) => f,
            Err(e) => {
                return super::workspace_run_tier::run_failure_response(
                    StatusCode::BAD_REQUEST,
                    "workspace",
                    e,
                )
            }
        };
    let branch_id = resolve_org_branch(&registry, project.org_id).unwrap_or(project.branch_id);
    // #1504 — bot projects have their own two-env Run: recompile the
    // `{bot}-test` twin from the workspace (via the git-monitor hook) and
    // tell the UI to open the Chat window on the TEST tab. No dev VM.
    if project.project_type == "bot" {
        return match botcoresecrets::hooks::call_bot_project_ops("run-test", project_id) {
            Ok(()) => (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "bot_env": "test",
                    "bot": format!("{}-test", crate::bootstrap::bot_slug(&project.name)),
                    "project": project.name,
                })),
            ),
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "success": false, "error": e })),
            ),
        };
    }
    // #2651 — the host port namespace is shared by every Vibe project.
    // Fail closed: derive the only port this project may own and reject a
    // caller-supplied port that belongs to another project/tenant even when
    // it is inside the allowlisted range.
    let owned_port = project_run_port(&project);
    let port = match query.port {
        Some(requested) if is_owned_dev_port(requested, owned_port) => requested,
        Some(requested) => {
            log::warn!(
                "Vibe Run {}: rejected host port {requested} not owned by this project",
                project.name
            );
            return super::workspace_run_tier::run_failure_response(
                StatusCode::BAD_REQUEST,
                "provision",
                "invalid dev-vm port".to_string(),
            );
        }
        None => owned_port,
    };
    // Fail closed: a misconfigured derived port must never reach the proxy.
    if !is_valid_dev_port(port) {
        log::error!(
            "Vibe Run {}: derived host port {port} is outside the dev range",
            project.name
        );
        return super::workspace_run_tier::run_failure_response(
            StatusCode::BAD_REQUEST,
            "provision",
            "invalid dev-vm port".to_string(),
        );
    }
    let vm = match super::workspace_run_tier::prepare_run_vm(
        &project, branch_id, user.user_id, &rbac, &metering, &lifecycle,
    ) {
        Ok(vm) => vm,
        Err(response) => return response,
    };
    // #1386 — the dev VM always gets the project's `_dev` database: dev Run
    // traffic can never read or write the production database.
    let database_url = match crate::project_db::ensure_project_database(
        registry.pool(),
        project.branch_id,
        &project.name,
        "test",
    ) {
        Ok(url) => Some(url),
        Err(e) => {
            log::error!(
                "Vibe Run {}: prepare project database failed: {e}",
                project.name
            );
            return super::workspace_run_tier::run_failure_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "provision",
                "Could not prepare the project's development data store.".to_string(),
            );
        }
    };
    let run_config = crate::vm_incus::run_config_for_project(&project);
    match lifecycle.run_prepared_dev_app_phased(
        &vm,
        &files,
        port,
        database_url.as_deref(),
        &run_config,
    ) {
        Ok(success) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                // Same-origin route so the embedded Browser iframe can load
                // the dev VM through botserver (the generic /api/browser/proxy
                // rejects private hosts, and iframes cannot set headers).
                "url": format!("/api/vibe/projects/{project_id}/vm-preview?port={port}"),
                "host_url": success.url,
                "revision": success.revision.clone(),
                "serving_revision": success.revision,
                "vm_id": vm.id,
                "container": vm.container_name,
                "tier": vm.tier,
                "port": port,
                "project": project.name,
            })),
        ),
        Err(failure) => {
            super::workspace_run_tier::run_failure_response_with_revisions(
                StatusCode::BAD_REQUEST,
                failure.phase,
                failure.reason,
                failure.serving_revision.as_deref(),
                failure.attempted_revision.as_deref(),
            )
        }
    }
}
