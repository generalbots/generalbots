use super::*;
use axum::http::HeaderMap;

/// True only when `app_id` exists and the caller's tenant owns it (#3629).
///
/// Page CRUD carries an app id, no session scope of its own, so every page
/// handler resolves the parent site's owner first. A foreign site answers the
/// same `404` as a missing one.
async fn site_is_manageable(
    state: &WebaState,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    app_id: Uuid,
) -> bool {
    state
        .apps
        .read()
        .await
        .get(&app_id)
        .is_some_and(|app| may_manage_site(headers, user, app))
}

pub(super) async fn list_pages(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(app_id): Path<Uuid>,
) -> Result<Json<Vec<WebAppPage>>, StatusCode> {
    if !site_is_manageable(&state, &headers, &user, app_id).await {
        return Err(StatusCode::NOT_FOUND);
    }
    let pages = state.pages.read().await;
    let result: Vec<WebAppPage> = pages
        .values()
        .filter(|p| p.app_id == app_id)
        .cloned()
        .collect();
    Ok(Json(result))
}

pub(super) async fn create_page(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(app_id): Path<Uuid>,
    Json(req): Json<CreatePageRequest>,
) -> Result<Json<WebAppPage>, StatusCode> {
    if !site_is_manageable(&state, &headers, &user, app_id).await {
        return Err(StatusCode::NOT_FOUND);
    }

    let now = chrono::Utc::now();
    let id = Uuid::new_v4();

    let page = WebAppPage {
        id,
        app_id,
        path: req.path,
        title: req.title,
        content: req.content,
        layout: req.layout,
        is_index: req.is_index,
        created_at: now,
        updated_at: now,
    };

    state.pages.write().await.insert(id, page.clone());
    state.persist().await;

    Ok(Json(page))
}

pub(super) async fn get_page(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path((app_id, page_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<WebAppPage>, StatusCode> {
    if !site_is_manageable(&state, &headers, &user, app_id).await {
        return Err(StatusCode::NOT_FOUND);
    }
    state
        .pages
        .read()
        .await
        .get(&page_id)
        .filter(|p| p.app_id == app_id)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn update_page(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path((app_id, page_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<CreatePageRequest>,
) -> Result<Json<WebAppPage>, StatusCode> {
    if !site_is_manageable(&state, &headers, &user, app_id).await {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut pages = state.pages.write().await;
    let page = pages
        .get_mut(&page_id)
        .filter(|p| p.app_id == app_id)
        .ok_or(StatusCode::NOT_FOUND)?;

    page.path = req.path;
    page.title = req.title;
    page.content = req.content;
    page.layout = req.layout;
    page.is_index = req.is_index;
    page.updated_at = chrono::Utc::now();
    let result = page.clone();
    drop(pages);
    state.persist().await;

    Ok(Json(result))
}

pub(super) async fn delete_page(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path((app_id, page_id)): Path<(Uuid, Uuid)>,
) -> StatusCode {
    if !site_is_manageable(&state, &headers, &user, app_id).await {
        return StatusCode::NOT_FOUND;
    }
    let mut pages = state.pages.write().await;
    let exists = pages
        .get(&page_id)
        .is_some_and(|page| page.app_id == app_id);
    if exists {
        pages.remove(&page_id);
    }
    drop(pages);
    if exists {
        state.persist().await;
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}
