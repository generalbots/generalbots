use super::*;
use axum::middleware::from_fn_with_state;

pub fn configure_scim_routes() -> Router<Arc<AppState>> {
    let verifier = Arc::new(ScimTokenVerifier::from_env());
    // The proxy only forwards `/api/*` to the botserver; SCIM therefore has to
    // live under `/api/scim/v2` to be reachable from the IdP. The bare
    // `/scim/v2` mount is kept for in-network callers that already use it.
    let api_scim = scim_resource_routes()
        .layer(from_fn_with_state(verifier.clone(), scim_auth_middleware));
    let legacy_scim =
        scim_resource_routes().layer(from_fn_with_state(verifier, scim_auth_middleware));
    let scim = Router::new()
        .nest("/api/scim/v2", api_scim)
        .nest("/scim/v2", legacy_scim);
    // #3154 — the directory admin surface (lifecycle, offboarding, policy,
    // status) shares this mount point because both halves need `AppState`: SCIM
    // for its dedicated bearer tokens, admin for the directory client. It is
    // merged *after* the SCIM layer, so `/api/directory/**` is not asked for a
    // SCIM token and keeps its own Admin/SuperAdmin gate from the RBAC
    // middleware (`routes_admin.rs`).
    scim.merge(crate::admin_routes::configure())
}

fn scim_resource_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/Users", get(list_users).post(create_user))
        .route("/Users/:user_id", get(get_user).put(update_user).delete(delete_user))
        .route("/Users/:user_id/replace", post(replace_user))
        .route("/Groups", get(list_groups).post(create_group))
        .route("/Groups/:group_id", get(get_group).put(update_group).delete(delete_group))
        .route("/Groups/:group_id/replace", post(replace_group))
        .route("/Me", get(get_me))
        .route("/ServiceProviderConfig", get(service_provider_config))
        .route("/ResourceTypes", get(resource_types))
        .route("/Schemas", get(schemas))
}
pub(super) async fn service_provider_config() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ServiceProviderConfig"],
        "patch": { "supported": true },
        "bulk": { "supported": false, "maxOperations": 0, "maxPayloadSize": 0 },
        "filter": { "supported": true, "maxResults": 100 },
        "changePassword": { "supported": false },
        "sort": { "supported": false },
        "etag": { "supported": false },
        "authenticationSchemes": [{
            "type": "oauthbearertoken",
            "name": "OAuth Bearer Token",
            "description": "Authentication scheme using the OAuth Bearer Token Standard",
            "specUri": "https://www.rfc-editor.org/info/rfc6750",
            "primary": true
        }]
    }))
}
pub(super) async fn resource_types() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ResourceType"],
        "resources": [{
            "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ResourceType"],
            "id": "User",
            "name": "User",
            "endpoint": "/Users",
            "description": "User account",
            "schema": "urn:ietf:params:scim:schemas:core:2.0:User"
        }, {
            "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ResourceType"],
            "id": "Group",
            "name": "Group",
            "endpoint": "/Groups",
            "description": "Group of users",
            "schema": "urn:ietf:params:scim:schemas:core:2.0:Group"
        }]
    }))
}
pub(super) async fn schemas() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:Schema"],
        "resources": [{
            "id": "urn:ietf:params:scim:schemas:core:2.0:User",
            "name": "User",
            "description": "Core User Schema",
            "attributes": [{
                "name": "userName",
                "type": "string",
                "required": true,
                "multiValued": false,
                "description": "Unique identifier for the User"
            }]
        }, {
            "id": "urn:ietf:params:scim:schemas:core:2.0:Group",
            "name": "Group",
            "description": "Core Group Schema",
            "attributes": [{
                "name": "displayName",
                "type": "string",
                "required": true,
                "multiValued": false,
                "description": "A human-readable name for the Group"
            }]
        }]
    }))
}
pub(super) async fn get_me(
    State(_state): State<Arc<AppState>>,
) -> Result<Json<ScimUser>, (StatusCode, Json<ScimError>)> {
    Err((StatusCode::NOT_IMPLEMENTED, Json(ScimError {
        schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
        scim_type: None,
        detail: "GET /Me not supported - use specific user ID".to_string(),
        status: 501,
    })))
}
pub(super) async fn list_users(
    State(state): State<Arc<AppState>>,
    Query(params): Query<HashMap<String, String>>,
    ScimCaller(caller): ScimCaller,
) -> Result<Json<ScimListResponse>, (StatusCode, Json<ScimError>)> {
    let start_index = params.get("startIndex")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);
    let count = params.get("count")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20);

    botlog::safe_info!(
        "SCIM GET /Users startIndex={} count={} org={} branch={}",
        start_index, count, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let filter = params.get("filter").map(|s| s.as_str());
    let users = match filter {
        Some(f) if f.starts_with("userName eq ") => {
            let query = f.trim_start_matches("userName eq ").trim_matches('"');
            match auth_service.search_users(query).await {
                Ok(v) => v,
                Err(e) => {
                    log::warn!("SCIM list_users: user search failed: {:?}", e);
                    Vec::new()
                }
            }
        }
        _ => {
            match auth_service.list_users(count as i64, (start_index - 1) as i64).await {
                Ok(data) => data
                    .as_array()
                    .cloned()
                    .unwrap_or_else(Vec::new),
                Err(_) => vec![],
            }
        }
    };

    let total = users.len() as u32;
    let resources: Vec<serde_json::Value> = users.iter()
        .map(|u| match serde_json::to_value(ScimUser::from_zitadel_user(u, vec![])) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("SCIM list_users: SCIM user serialization failed: {:?}", e);
                serde_json::Value::Null
            }
        })
        .collect();

    Ok(Json(ScimListResponse {
        schemas: vec!["urn:ietf:params:scim:api:messages:2.0:ListResponse".to_string()],
        total_results: total,
        start_index,
        items_per_page: count,
        resources,
    }))
}
pub(super) async fn get_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    ScimCaller(caller): ScimCaller,
) -> Result<Json<ScimUser>, (StatusCode, Json<ScimError>)> {
    let user_id = parse_scim_user_id(&user_id)
        .map_err(|detail| scim_error(StatusCode::BAD_REQUEST, &detail, 400))?;
    let user_key = user_id.to_string();
    botlog::safe_info!(
        "SCIM GET /Users/{} org={} branch={}", user_id, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let user_data = auth_service.get_user(&user_key).await.map_err(|e| {
        (StatusCode::NOT_FOUND, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: Some("invalidValue".to_string()),
            detail: format!("User not found: {}", e),
            status: 404,
        }))
    })?;

    let memberships = match auth_service.get_user_memberships(&user_key, 0, 100).await {
        Ok(v) => v,
        Err(e) => {
            log::warn!("SCIM get_user: memberships fetch failed: {:?}", e);
            serde_json::Value::Null
        }
    };
    let groups: Vec<ScimGroupRef> = memberships.get("result")
        .and_then(|r| r.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    m.get("organizationId").and_then(|v| v.as_str()).map(|org_id| {
                        ScimGroupRef {
                            value: org_id.to_string(),
                            reference: Some(format!("/Groups/{}", org_id)),
                            display: None,
                        }
                    })
                })
                .collect()
        })
        .unwrap_or_else(Vec::new);

    Ok(Json(ScimUser::from_zitadel_user(&user_data, groups)))
}
pub(super) async fn create_user(
    State(state): State<Arc<AppState>>,
    ScimCaller(caller): ScimCaller,
    Json(scim_user): Json<ScimUser>,
) -> Result<(StatusCode, Json<ScimUser>), (StatusCode, Json<ScimError>)> {
    botlog::safe_info!(
        "SCIM POST /Users - creating: {} org={} branch={}",
        scim_user.user_name, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let body = scim_user.to_zitadel_json();
    let result = auth_service.http_post(
        format!("{}/v2/users/human", auth_service.api_url()),
        body,
    ).await.map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: format!("Failed to create user: {}", e),
            status: 400,
        }))
    })?;
    if let Some(refusal) = crate::client::lifecycle::refusal_text("create user", &result) {
        return Err(scim_error(StatusCode::BAD_REQUEST, &refusal, 400));
    }

    let new_id = result.get("userId")
        .or_else(|| result.get("id"))
        .and_then(|v| v.as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            scim_error(
                StatusCode::BAD_GATEWAY,
                "the directory created no user id",
                502,
            )
        })?;

    let mut created = scim_user.clone();
    created.id = Some(new_id.clone());
    created.meta = Some(ScimMeta {
        resource_type: "User".to_string(),
        created: Some(chrono::Utc::now().to_rfc3339()),
        last_modified: Some(chrono::Utc::now().to_rfc3339()),
        location: Some(format!("/Users/{}", new_id)),
        version: None,
    });

    Ok((StatusCode::CREATED, Json(created)))
}
pub(super) async fn update_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    ScimCaller(caller): ScimCaller,
    Json(scim_user): Json<ScimUser>,
) -> Result<Json<ScimUser>, (StatusCode, Json<ScimError>)> {
    let user_id = parse_scim_user_id(&user_id)
        .map_err(|detail| scim_error(StatusCode::BAD_REQUEST, &detail, 400))?;
    botlog::safe_info!(
        "SCIM PUT /Users/{} org={} branch={}", user_id, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let body = scim_user.to_zitadel_json();
    let result = auth_service.http_put(
        format!("{}/v2/users/human/{}", auth_service.api_url(), user_id),
        body,
    ).await.map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: format!("Failed to update user: {}", e),
            status: 400,
        }))
    })?;
    if let Some(refusal) = crate::client::lifecycle::refusal_text("update user", &result) {
        return Err(scim_error(StatusCode::BAD_REQUEST, &refusal, 400));
    }

    let mut updated = scim_user;
    updated.id = Some(user_id.to_string());
    Ok(Json(updated))
}
pub(super) async fn replace_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    ScimCaller(caller): ScimCaller,
    Json(scim_user): Json<ScimUser>,
) -> Result<Json<ScimUser>, (StatusCode, Json<ScimError>)> {
    update_user(State(state), Path(user_id), ScimCaller(caller), Json(scim_user)).await
}
