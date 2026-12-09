use super::*;

pub(super) async fn delete_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    ScimCaller(caller): ScimCaller,
) -> Result<StatusCode, (StatusCode, Json<ScimError>)> {
    let user_id = parse_scim_user_id(&user_id)
        .map_err(|detail| scim_error(StatusCode::BAD_REQUEST, &detail, 400))?;
    botlog::safe_info!(
        "SCIM DELETE /Users/{} org={} branch={}", user_id, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    auth_service.http_delete(
        format!("{}/v2/users/{}", auth_service.api_url(), user_id),
    ).await.map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: format!("Failed to delete user: {}", e),
            status: 400,
        }))
    })?;

    Ok(StatusCode::NO_CONTENT)
}
pub(super) async fn list_groups(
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
        "SCIM GET /Groups startIndex={} count={} org={} branch={}",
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

    let data = match auth_service.http_get(
        format!("{}/metadata/organization?limit={}&offset={}", auth_service.api_url(), count, start_index - 1),
    ).await {
        Ok(v) => v,
        Err(e) => {
            log::warn!("SCIM list_groups: metadata fetch failed: {:?}", e);
            serde_json::Value::Null
        }
    };

    let metadata = data.as_array().cloned().unwrap_or_else(Vec::new);
    let groups: Vec<serde_json::Value> = metadata.iter()
        .filter_map(|item| {
            let key = item.get("key")?.as_str()?;
            if !key.starts_with("group_") { return None; }
            let value_str = item.get("value")?.as_str()?;
            let value: serde_json::Value = serde_json::from_str(value_str).ok()?;
            let display_name = value.get("name")?.as_str()?.to_string();
            let member_ids: Vec<String> = value.get("members")
                .and_then(|m| m.as_array())
                .map(|arr| arr.iter().filter_map(|m| m.as_str().map(String::from)).collect())
                .unwrap_or_else(Vec::new);

            let members: Vec<ScimMember> = member_ids.iter().map(|id| {
                ScimMember {
                    value: id.clone(),
                    reference: Some(format!("/Users/{}", id)),
                    display: None,
                    member_type: Some("User".to_string()),
                }
            }).collect();

            let scim_group = ScimGroup {
                schemas: vec!["urn:ietf:params:scim:schemas:core:2.0:Group".to_string()],
                id: Some(key.to_string()),
                external_id: None,
                display_name,
                members,
                meta: Some(ScimMeta {
                    resource_type: "Group".to_string(),
                    created: value.get("created_at").and_then(|v| v.as_str()).map(String::from),
                    last_modified: None,
                    location: Some(format!("/Groups/{}", key)),
                    version: None,
                }),
            };
            serde_json::to_value(scim_group).ok()
        })
        .collect();

    let total = groups.len() as u32;

    Ok(Json(ScimListResponse {
        schemas: vec!["urn:ietf:params:scim:api:messages:2.0:ListResponse".to_string()],
        total_results: total,
        start_index,
        items_per_page: count,
        resources: groups,
    }))
}
pub(super) async fn get_group(
    State(state): State<Arc<AppState>>,
    Path(group_id): Path<String>,
    ScimCaller(caller): ScimCaller,
) -> Result<Json<ScimGroup>, (StatusCode, Json<ScimError>)> {
    let group_key = validate_scim_group_key(&group_id)
        .map_err(|detail| scim_error(StatusCode::BAD_REQUEST, &detail, 400))?;
    botlog::safe_info!(
        "SCIM GET /Groups/{} org={} branch={}", group_key, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let metadata = auth_service.http_get(
        format!("{}/metadata/organization/{}", auth_service.api_url(), percent_encode_path_segment(&group_key)),
    ).await.map_err(|e| {
        (StatusCode::NOT_FOUND, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: Some("invalidValue".to_string()),
            detail: format!("Group not found: {}", e),
            status: 404,
        }))
    })?;

    let value_str = metadata.get("value").and_then(|v| v.as_str()).unwrap_or("{}");
    let value: serde_json::Value = match serde_json::from_str(value_str) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("SCIM get_group: invalid metadata value JSON: {:?}", e);
            serde_json::Value::Null
        }
    };

    let member_ids: Vec<String> = value.get("members")
        .and_then(|m| m.as_array())
        .map(|arr| arr.iter().filter_map(|m| m.as_str().map(String::from)).collect())
        .unwrap_or_else(Vec::new);

    let members: Vec<ScimMember> = member_ids.iter().map(|id| {
        ScimMember {
            value: id.clone(),
            reference: Some(format!("/Users/{}", id)),
            display: None,
            member_type: Some("User".to_string()),
        }
    }).collect();

    Ok(Json(ScimGroup::from_metadata(&group_id, &value, members)))
}
pub(super) async fn create_group(
    State(state): State<Arc<AppState>>,
    ScimCaller(caller): ScimCaller,
    Json(scim_group): Json<ScimGroup>,
) -> Result<(StatusCode, Json<ScimGroup>), (StatusCode, Json<ScimError>)> {
    botlog::safe_info!(
        "SCIM POST /Groups - creating: {} org={} branch={}",
        scim_group.display_name, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let member_ids: Vec<String> = scim_group.members.iter().map(|m| m.value.clone()).collect();
    // #2848: the id/name in the request body is attacker-controlled. Generate the
    // Zitadel metadata key server-side so `group_admins` can never be overwritten.
    let metadata_key = format!("group_{}", uuid::Uuid::new_v4());
    let metadata_value = serde_json::json!({
        "name": scim_group.display_name,
        "members": member_ids,
        "created_at": chrono::Utc::now().to_rfc3339()
    }).to_string();

    let body = serde_json::json!({
        "key": metadata_key,
        "value": metadata_value
    });

    auth_service.http_post(
        format!("{}/metadata/organization", auth_service.api_url()),
        body,
    ).await.map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: format!("Failed to create group: {}", e),
            status: 400,
        }))
    })?;

    drop(auth_service);
    // #3154 — a group the deployment's map knows about must reach the RBAC
    // tables the login reads; an unmapped group writes nothing at all.
    sync_group_to_rbac(&state, &metadata_key, &scim_group.display_name, &member_ids);

    let mut created = scim_group;
    created.id = Some(metadata_key.clone());
    created.meta = Some(ScimMeta {
        resource_type: "Group".to_string(),
        created: Some(chrono::Utc::now().to_rfc3339()),
        last_modified: Some(chrono::Utc::now().to_rfc3339()),
        location: Some(format!("/Groups/{}", metadata_key)),
        version: None,
    });

    Ok((StatusCode::CREATED, Json(created)))
}
pub(super) async fn update_group(
    State(state): State<Arc<AppState>>,
    Path(group_id): Path<String>,
    ScimCaller(caller): ScimCaller,
    Json(scim_group): Json<ScimGroup>,
) -> Result<Json<ScimGroup>, (StatusCode, Json<ScimError>)> {
    let group_key = validate_scim_group_key(&group_id)
        .map_err(|detail| scim_error(StatusCode::BAD_REQUEST, &detail, 400))?;
    botlog::safe_info!(
        "SCIM PUT /Groups/{} org={} branch={}", group_key, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    let member_ids: Vec<String> = scim_group.members.iter().map(|m| m.value.clone()).collect();
    let metadata_value = serde_json::json!({
        "name": scim_group.display_name,
        "members": member_ids,
        "updated_at": chrono::Utc::now().to_rfc3339()
    }).to_string();

    let body = serde_json::json!({
        "value": metadata_value
    });

    auth_service.http_put(
        format!("{}/metadata/organization/{}", auth_service.api_url(), percent_encode_path_segment(&group_key)),
        body,
    ).await.map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: format!("Failed to update group: {}", e),
            status: 400,
        }))
    })?;

    drop(auth_service);
    // #3154 — re-apply the mapping so a renamed group (or a changed member
    // list) is reflected in `rbac_groups` / `rbac_user_groups` immediately.
    sync_group_to_rbac(&state, &group_key, &scim_group.display_name, &member_ids);

    let mut updated = scim_group;
    updated.id = Some(group_key);
    Ok(Json(updated))
}
pub(super) async fn replace_group(
    State(state): State<Arc<AppState>>,
    Path(group_id): Path<String>,
    ScimCaller(caller): ScimCaller,
    Json(scim_group): Json<ScimGroup>,
) -> Result<Json<ScimGroup>, (StatusCode, Json<ScimError>)> {
    update_group(State(state), Path(group_id), ScimCaller(caller), Json(scim_group)).await
}
pub(super) async fn delete_group(
    State(state): State<Arc<AppState>>,
    Path(group_id): Path<String>,
    ScimCaller(caller): ScimCaller,
) -> Result<StatusCode, (StatusCode, Json<ScimError>)> {
    let group_key = validate_scim_group_key(&group_id)
        .map_err(|detail| scim_error(StatusCode::BAD_REQUEST, &detail, 400))?;
    botlog::safe_info!(
        "SCIM DELETE /Groups/{} org={} branch={}", group_key, caller.org_id, caller.branch_id
    );

    let auth_service = state.auth_service.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: "No auth service".to_string(),
            status: 500,
        }))
    })?.lock().await;

    // #3154 — learn the group's display name before the metadata row is gone,
    // so its RBAC memberships can be revoked (matching by the metadata key would
    // revoke nothing: the map is keyed by name).
    let group_name = auth_service
        .http_get(format!(
            "{}/metadata/organization/{}",
            auth_service.api_url(),
            percent_encode_path_segment(&group_key)
        ))
        .await
        .ok()
        .and_then(|metadata| metadata.get("value").and_then(|v| v.as_str()).map(str::to_string))
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| value.get("name").and_then(|n| n.as_str()).map(str::to_string));

    auth_service.http_delete(
        format!("{}/metadata/organization/{}", auth_service.api_url(), percent_encode_path_segment(&group_key)),
    ).await.map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(ScimError {
            schemas: vec!["urn:ietf:params:scim:api:messages:2.0:Error".to_string()],
            scim_type: None,
            detail: format!("Failed to delete group: {}", e),
            status: 400,
        }))
    })?;

    drop(auth_service);
    if let Some(name) = group_name {
        revoke_group_in_rbac(&state, &name);
    }

    Ok(StatusCode::NO_CONTENT)
}

/// #3154 — mirrors one SCIM group into the RBAC tables the login reads.
///
/// An unmapped group is logged and skipped: no `rbac_groups` row, no membership,
/// so an IdP group the deployment never mapped cannot grant a role (criterion 4).
fn sync_group_to_rbac(
    state: &Arc<AppState>,
    metadata_key: &str,
    group_name: &str,
    member_ids: &[String],
) {
    let map = crate::rbac_mapping::GroupRoleMap::deployment_map(&state.conn);
    if !map.is_mapped(group_name) {
        botlog::safe_info!(
            "SCIM group {} ({}) is not mapped to a GB role; no RBAC row written",
            group_name,
            metadata_key
        );
        return;
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("SCIM group {group_name}: RBAC mirror skipped, pool: {error}");
            return;
        }
    };
    match crate::scim::group_rbac::apply_group(&mut conn, &map, group_name, member_ids) {
        Ok(outcome) => botlog::safe_info!(
            "SCIM group {} mirrored to RBAC: mapped={} role={:?} linked={} unresolved={}",
            group_name,
            outcome.mapped,
            outcome.role,
            outcome.members_linked,
            outcome.members_unresolved
        ),
        Err(error) => log::error!("SCIM group {group_name}: RBAC mirror failed: {error}"),
    }
}

/// #3154 — drops the memberships of a group the directory deleted.
fn revoke_group_in_rbac(state: &Arc<AppState>, group_name: &str) {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("SCIM group {group_name}: RBAC revoke skipped, pool: {error}");
            return;
        }
    };
    match crate::scim::group_rbac::revoke_group(&mut conn, group_name) {
        Ok(rows) => botlog::safe_info!(
            "SCIM group {} deleted from the directory; RBAC memberships removed: {}",
            group_name,
            rows
        ),
        Err(error) => log::error!("SCIM group {group_name}: RBAC revoke failed: {error}"),
    }
}
