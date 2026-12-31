//! Vibe, project, goals, analytics, sheet and canvas router merges.

use axum::Router;
use botcore::shared::state::AppState;
use std::sync::Arc;

pub(super) async fn merge_workspace(app_state: &Arc<AppState>, sub_router: &mut Router<()>) {
    #[cfg(feature = "vibe")]
    {
        *sub_router = sub_router
            .clone()
            .merge(crate::vibe::configure_vibe_routes(app_state).await);
    }

    #[cfg(feature = "project")]
    {
        let project_service = Arc::new(crate::project::ProjectService::with_pool(
            app_state.conn.clone(),
        ));
        project_service.load_from_db().await;
        let project_router = crate::project::configure(project_service.clone());
        *sub_router = sub_router
            .clone()
            .merge(project_router.with_state(project_service.clone()));
        *sub_router = sub_router.clone().merge(
            crate::project::planning::configure_planning_routes()
                .with_state(project_service.clone()),
        );
        *sub_router = sub_router.clone().merge(
            crate::project::project_ui::configure_project_ui_routes().with_state(project_service),
        );
    }

    #[cfg(all(feature = "analytics", feature = "goals"))]
    {
        let goals_pool = Arc::new(app_state.conn.clone());

        // Resolve the verified request before dispatch. The synchronous Goals
        // handlers snapshot this pair before moving database work to a worker.
        let goals_bot_context: crate::analytics::GetBotContextFn =
            Arc::new(|| GOALS_TENANT.with(|tenant| *tenant));
        let goals_default_bot: crate::analytics::GetDefaultBotFn =
            Arc::new(|_c: &mut diesel::PgConnection| uuid::Uuid::nil());
        // #3216 — sheet and api_command metric sources read Drive and run a
        // catalogued command. The goals crate owns the selector/numeric/timeout
        // contract; this process is the only place that can supply the
        // resources, so the provider is installed once here.
        crate::analytics::goals::install_live_sources(app_state, goals_pool.clone());
        // The global auth middleware classifies an invalid bearer token as
        // anonymous and still inserts an extension, so the shared extractor
        // alone let anonymous callers read and mutate goals (a forged JWT was
        // one way in). Require a real authenticated user on both surfaces.
        let require_auth = axum::middleware::from_fn(
            crate::security::botsecurity_auth::auth_api::middleware::require_auth_middleware,
        );
        *sub_router = sub_router.clone().merge(
            crate::analytics::goals::configure_goals_routes()
                .with_state((goals_pool.clone(), goals_bot_context))
                .layer(axum::middleware::from_fn_with_state(
                    Arc::clone(app_state),
                    scope_goals_request,
                ))
                .layer(require_auth.clone()),
        );
        // #3213 — the alert rows (#3217) had no chat consumer: deliver each
        // crossing to the owner's conversation through the same run bus every
        // chat turn uses, keeping the in_app row as the record.
        crate::analytics::goals_alert_chat::spawn(Arc::clone(app_state));
        *sub_router = sub_router.clone().merge(
            crate::analytics::goals_ui::configure_goals_ui_routes()
                .with_state((goals_pool, goals_default_bot))
                .layer(require_auth),
        );
    }

    #[cfg(feature = "analytics")]
    {
        let reports_default_bot: crate::analytics::GetDefaultBotFn =
            Arc::new(|_c: &mut diesel::PgConnection| uuid::Uuid::nil());
        let reports_state = Arc::new(crate::analytics::reports::ReportsState {
            pool: Arc::new(app_state.conn.clone()),
            default_bot: Arc::new(reports_default_bot),
        });
        *sub_router = sub_router
            .clone()
            .merge(crate::analytics::reports::configure_reports_routes().with_state(reports_state));
    }

    #[cfg(feature = "sheet")]
    {
        let sheet_drive = app_state.drive.as_ref().map(|d| {
            Arc::new(crate::sheet::drive_adapter::DriveOpsAdapter(d.clone()))
                as Arc<dyn crate::sheet::state::DriveOps>
        });
        let mut sheet_state = crate::sheet::state::SheetState::new(sheet_drive.clone());
        // Wire xlsx save-back hook: every sheet save also writes back
        // to the original .xlsx in Drive (if loaded from one).
        if let Some(ref drive) = sheet_drive {
            sheet_state.on_save = Some(crate::sheet::storage::create_save_back_hook(drive.clone()));
        }
        let sheet_state = Arc::new(sheet_state);
        // Give the session store a state handle so idle-evicted dirty
        // sessions can persist before dropping.
        sheet_state.sessions.set_state_handle(sheet_state.clone());
        botsheet::handlers::report_schedules::spawn_report_scheduler(sheet_state.clone());
        *sub_router = sub_router.clone().merge(
            crate::sheet::routes::configure_sheet_routes()
                .layer(axum::middleware::from_fn(
                    crate::sheet::user_middleware::sheet_user_middleware,
                ))
                .with_state(sheet_state),
        );
    }

    #[cfg(feature = "canvas")]
    {
        *sub_router = sub_router
            .clone()
            .merge(crate::main_module::routes::feature_routers::make_canvas_router(app_state));
    }
}

#[cfg(all(feature = "analytics", feature = "goals"))]
tokio::task_local! {
    static GOALS_TENANT: (uuid::Uuid, uuid::Uuid);
}

/// A shared router must never carry the default bot's tenant across sessions.
#[cfg(all(feature = "analytics", feature = "goals"))]
async fn scope_goals_request(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, axum::http::StatusCode> {
    use axum::http::StatusCode;
    use botsecurity_core::tenant;
    use diesel::prelude::*;

    let session_org = request.extensions().get::<botanalytics::AuthenticatedUser>()
        .and_then(|user| user.organization_id);
    let headers = request.headers().clone();
    let scope = tokio::task::spawn_blocking(move || {
        #[derive(diesel::QueryableByName)]
        struct Owner {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: uuid::Uuid,
        }
        let mut conn = state.conn.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let branch = tenant::branch_from_request(&headers, &mut conn)
            .filter(|id| !id.is_nil())
            .ok_or(StatusCode::FORBIDDEN)?;
        let owner = diesel::sql_query(
            "SELECT org_id FROM branches WHERE id = $1 AND is_active = true",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<Owner>(&mut conn)
        .optional()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .ok_or(StatusCode::FORBIDDEN)?;
        if owner.org_id.is_nil()
            || session_org.is_some_and(|org| org != owner.org_id)
            || tenant::org_from_request(&headers).is_some_and(|org| org != owner.org_id)
        {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok((owner.org_id, branch))
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;
    Ok(GOALS_TENANT.scope(scope, next.run(request)).await)
}
