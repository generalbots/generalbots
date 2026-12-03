use super::*;
use axum::http::HeaderMap;

pub(super) async fn list_apps(
    State(state): State<Arc<WebaState>>,
    Query(query): Query<ListQuery>,
) -> Json<Vec<WebApp>> {
    let apps = state.apps.read().await;
    let mut result: Vec<WebApp> = apps.values().cloned().collect();

    if let Some(status) = query.status {
        result.retain(|app| {
            matches!(
                (&app.status, status.as_str()),
                (WebAppStatus::Draft, "draft")
                    | (WebAppStatus::Published, "published")
                    | (WebAppStatus::Archived, "archived")
            )
        });
    }

    result.sort_by_key(|a| std::cmp::Reverse(a.updated_at));

    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(50);
    let result: Vec<WebApp> = result.into_iter().skip(offset).take(limit).collect();

    Json(result)
}

pub(super) async fn create_app(
    State(state): State<Arc<WebaState>>,
    headers: HeaderMap,
    Json(req): Json<CreateAppRequest>,
) -> Json<WebApp> {
    let now = chrono::Utc::now();
    let id = Uuid::new_v4();
    // #3078 — the site row records the tenant that created it. Every capture
    // and campaign attribution is then scoped by this branch; a process-wide
    // "default bot" branch is only the fallback for a credential that carries
    // no tenant (desktop-local / opaque token without a binding).
    let owner = crate::weba_scope::requester_owner(&headers);
    let owner = crate::weba_scope::resolve_site_owner(
        owner.branch_id,
        owner.org_id,
        Uuid::nil(),
        Uuid::nil(),
        state.branch_id,
    );
    let org_id = if owner.org_id.is_nil() {
        crate::weba_scope::owner_org_from_db(owner.branch_id).unwrap_or_else(Uuid::nil)
    } else {
        owner.org_id
    };
    // The caller's slug wins when it survives `slugify`; otherwise the name is
    // the address, and a name with no usable characters still gets a stable
    // public URL (#3078).
    let requested = req
        .slug
        .as_deref()
        .map(slugify)
        .filter(|slug| !slug.is_empty())
        .unwrap_or_else(|| slugify(&req.name));
    let base = if requested.is_empty() {
        format!(
            "site-{}",
            id.to_string().chars().take(8).collect::<String>()
        )
    } else {
        requested.chars().take(60).collect()
    };
    // Two sites may never own the same public URL: the published snapshot is
    // looked up by slug, so a duplicate would make one hotsite unreachable.
    let slug = {
        let apps = state.apps.read().await;
        unique_slug(apps.values().map(|app| app.slug.as_str()), &base)
    };

    let app = WebApp {
        id,
        name: req.name,
        slug: slug.clone(),
        description: req.description,
        template: req.template.unwrap_or_else(WebAppTemplate::default),
        status: WebAppStatus::Draft,
        config: WebAppConfig::default(),
        branch_id: owner.branch_id,
        org_id,
        created_at: now,
        updated_at: now,
    };

    // A site without a page publishes an empty snapshot and `/render/{slug}`
    // answers "Page not found" (#3078). Seed the lead form that the campaign
    // link and the CRM capture path expect.
    let page = index_page(app.id, &slug, app.name.as_str());
    let name = app.name.clone();
    state.apps.write().await.insert(id, app.clone());
    state.pages.write().await.insert(page.id, page);
    state.persist().await;
    log::info!(
        "WEBA site {slug} created with seeded index page ({name}) for branch {} org {}",
        owner.branch_id,
        org_id
    );

    Json(app)
}

/// First free slug at or after `base`, so a second site with the same name is
/// still reachable (`promo`, `promo-2`, …).
fn unique_slug<'a>(taken: impl Iterator<Item = &'a str>, base: &str) -> String {
    let taken: Vec<&str> = taken.collect();
    if !taken.contains(&base) {
        return base.to_string();
    }
    for suffix in 2..1000 {
        let candidate = format!("{base}-{suffix}");
        if !taken.contains(&candidate.as_str()) {
            return candidate;
        }
    }
    format!("{base}-{}", Uuid::new_v4().simple())
}

pub(super) async fn get_app(
    State(state): State<Arc<WebaState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<WebApp>, StatusCode> {
    state
        .apps
        .read()
        .await
        .get(&id)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn update_app(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAppRequest>,
) -> Result<Json<WebApp>, StatusCode> {
    // Flipping an app to `published` through the update endpoint must not be a
    // way around the publish gate (#2124).
    if req
        .status
        .as_ref()
        .is_some_and(|status| matches!(status, WebAppStatus::Published))
    {
        authorize_publisher(&user)?;
    }

    let mut apps = state.apps.write().await;
    let app = apps.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;

    if let Some(name) = req.name {
        app.name.clone_from(&name);
        app.slug = slugify(&name);
    }
    if let Some(description) = req.description {
        app.description = Some(description);
    }
    if let Some(status) = req.status {
        app.status = status;
    }
    if let Some(config) = req.config {
        app.config = config;
    }
    app.updated_at = chrono::Utc::now();
    let result = app.clone();
    drop(apps);
    state.persist().await;

    Ok(Json(result))
}

pub(super) async fn delete_app(
    State(state): State<Arc<WebaState>>,
    Path(id): Path<Uuid>,
) -> StatusCode {
    // Submissions and clicks belong to the site, not to the store: deleting the
    // page must delete its captures too (#3078).
    if state.forget_site(id).await {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

/// Captured form submissions for a site, newest first. This is how the site
/// owner (u2 in the CRM-D16 UAT) verifies that a public submit became a lead.
pub(super) async fn list_submissions(
    State(state): State<Arc<WebaState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let apps = state.apps.read().await;
    let app = apps.get(&id).cloned().ok_or(StatusCode::NOT_FOUND)?;
    drop(apps);
    let submissions = state.submissions.read().await;
    let mut matched: Vec<&crate::persistence::FormSubmission> = submissions
        .iter()
        .filter(|item| item.site_id == id || item.slug == app.slug)
        .collect();
    matched.sort_by_key(|item| std::cmp::Reverse(item.updated_at));
    Ok(Json(serde_json::json!({
        "site": app.slug,
        "count": matched.len(),
        "submissions": matched,
    })))
}

pub(super) async fn list_pages(
    State(state): State<Arc<WebaState>>,
    Path(app_id): Path<Uuid>,
) -> Json<Vec<WebAppPage>> {
    let pages = state.pages.read().await;
    let result: Vec<WebAppPage> = pages
        .values()
        .filter(|p| p.app_id == app_id)
        .cloned()
        .collect();
    Json(result)
}

pub(super) async fn create_page(
    State(state): State<Arc<WebaState>>,
    Path(app_id): Path<Uuid>,
    Json(req): Json<CreatePageRequest>,
) -> Result<Json<WebAppPage>, StatusCode> {
    let apps = state.apps.read().await;
    if !apps.contains_key(&app_id) {
        return Err(StatusCode::NOT_FOUND);
    }
    drop(apps);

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
    Path((app_id, page_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<WebAppPage>, StatusCode> {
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
    Path((app_id, page_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<CreatePageRequest>,
) -> Result<Json<WebAppPage>, StatusCode> {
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
    Path((app_id, page_id)): Path<(Uuid, Uuid)>,
) -> StatusCode {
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

pub(super) async fn publish_app(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<WebApp>, StatusCode> {
    authorize_publisher(&user)?;
    // A site created before #3078 has no page: publishing it produced a live
    // snapshot with nothing to render. Seed the index form first (idempotent).
    ensure_index_page(&state, id).await?;
    claim_legacy_site(&state, id, &headers).await;
    state.publish(id).await.ok_or(StatusCode::NOT_FOUND)?;
    let app = state
        .apps
        .read()
        .await
        .get(&id)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(app))
}

/// Claims a site created before the owner column existed into the publisher's
/// tenant (#3078).
///
/// Such a site has no owner at all, so its captures fell back to the store
/// branch. The publisher is an authenticated tenant member acting on the site,
/// and the claim is written before [`WebaState::publish`] freezes the snapshot,
/// so the published site and every later capture carry the same branch.
async fn claim_legacy_site(state: &Arc<WebaState>, app_id: Uuid, headers: &HeaderMap) {
    let Some(branch) = crate::weba_scope::requester_branch(headers) else {
        return;
    };
    if branch.is_nil() {
        return;
    }
    let mut claimed = false;
    {
        let mut apps = state.apps.write().await;
        if let Some(app) = apps.get_mut(&app_id) {
            if app.branch_id.is_nil() {
                app.branch_id = branch;
                if app.org_id.is_nil() {
                    app.org_id =
                        crate::weba_scope::owner_org_from_db(branch).unwrap_or_else(Uuid::nil);
                }
                claimed = true;
            }
        }
    }
    if claimed {
        log::info!("WEBA legacy site {app_id} claimed by branch {branch}");
    }
}

/// Adds the seeded index page when the site has none, so every published site
/// has the page (and the form) its campaign link points at.
async fn ensure_index_page(state: &Arc<WebaState>, app_id: Uuid) -> Result<(), StatusCode> {
    let app = state
        .apps
        .read()
        .await
        .get(&app_id)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)?;
    let has_index = state
        .pages
        .read()
        .await
        .values()
        .any(|page| page.app_id == app_id && page.is_index);
    if has_index {
        return Ok(());
    }
    let page = index_page(app_id, &app.slug, app.name.as_str());
    state.pages.write().await.insert(page.id, page);
    state.persist().await;
    Ok(())
}

pub(super) async fn unpublish_app(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    authorize_publisher(&user)?;
    if state.unpublish(id).await {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_first_slug_and_numbers_the_next() {
        let taken = ["promo".to_string(), "promo-2".to_string()];
        let free = unique_slug(taken.iter().map(String::as_str), "promo");
        assert_eq!(free, "promo-3");
    }

    #[test]
    fn an_unused_slug_is_returned_as_is() {
        let taken = ["other".to_string()];
        let free = unique_slug(taken.iter().map(String::as_str), "promo");
        assert_eq!(free, "promo");
    }
}
