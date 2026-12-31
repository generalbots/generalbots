//! Bind the existing synchronous Goals context callback to one verified
//! HTTP request. The dashboard and publications must use the same workspace.
use super::*;
use axum::{extract::Request, middleware::Next, response::Response};

tokio::task_local! {
    static WORKSPACE: (Uuid, Uuid);
}

async fn resolve(
    State(pool): State<Arc<DbPool>>,
    user: AuthenticatedUser,
    request: Request,
    next: Next,
) -> Result<Response, GrowthPlanError> {
    let (org, branch, _) = growth_plan::scope::workspace(&pool, request.headers().clone(), &user).await?;
    Ok(WORKSPACE.scope((org, branch), next.run(request)).await)
}

pub fn scoped_goals_router(pool: Arc<DbPool>) -> Router {
    let current: GetBotContextFn = Arc::new(|| WORKSPACE.with(|scope| *scope));
    configure_goals_routes()
        .with_state((Arc::clone(&pool), current))
        .layer(axum::middleware::from_fn_with_state(pool, resolve))
}
