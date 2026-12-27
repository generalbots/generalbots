use super::*;
use axum::extract::Extension;
use axum::response::IntoResponse;
use botsecurity_auth::auth_api::AuthenticatedUser;

/// Where a page sits in the workspace tree: its parent and its ordinal among
/// that parent's children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePlacement {
    pub parent_id: Option<Uuid>,
    pub position: i32,
}

impl PagePlacement {
    fn from_page(page: &DbWorkspacePage) -> Self {
        Self {
            parent_id: page.parent_id,
            position: page.position,
        }
    }
}

/// Payload for `PUT /api/ui/pages/:page_id/move`.
///
/// `expected` is the placement the caller rendered. It guards the move against
/// a concurrent tree change without involving `updated_at`, so a block autosave
/// saving the same page never turns into a false conflict (#3550).
#[derive(Debug, Clone, Deserialize)]
pub struct MovePagePayload {
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub position: Option<i32>,
    #[serde(default)]
    pub expected: Option<PagePlacement>,
}

/// One row update produced by a move. Only placement columns are written:
/// `content`, `properties` and `updated_at` stay exactly as the editor left
/// them, which is what keeps unsaved/parallel block edits safe (#3550).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementUpdate {
    pub page_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub position: i32,
}

/// Direct children of `parent_id`, ordered by `position` (then creation time
/// and id so equal positions stay deterministic), optionally excluding the page
/// being moved.
pub fn sibling_ids(
    rows: &[DbWorkspacePage],
    parent_id: Option<Uuid>,
    exclude: Option<Uuid>,
) -> Vec<Uuid> {
    let mut siblings: Vec<&DbWorkspacePage> = rows
        .iter()
        .filter(|row| row.parent_id == parent_id && Some(row.id) != exclude)
        .collect();
    siblings.sort_by_key(|row| (row.position, row.created_at, row.id));
    siblings.into_iter().map(|row| row.id).collect()
}

/// Inserts `moving` into `sibling_ids` at `index`.
///
/// `index` is measured in the list the caller rendered, which still contains
/// `moving` when the drop stays under the same parent. Removing the page first
/// shifts every later slot left by one, so an index past the page's current slot
/// is decremented. A missing index appends and an out-of-range index clamps to
/// the end, matching drag-to-empty behaviour.
pub fn order_after_move(sibling_ids: &[Uuid], moving: Uuid, index: Option<usize>) -> Vec<Uuid> {
    let current_index = sibling_ids.iter().position(|id| *id == moving);
    let mut ids: Vec<Uuid> = sibling_ids
        .iter()
        .copied()
        .filter(|id| *id != moving)
        .collect();
    let requested = match (index, current_index) {
        (Some(index), Some(current)) if index > current => index - 1,
        (Some(index), _) => index,
        (None, _) => ids.len(),
    };
    let requested = requested.min(ids.len());
    ids.insert(requested, moving);
    ids
}

/// A caller that rendered the tree may only move the page if the tree row still
/// sits where the caller saw it. `None` means the caller opted out of the guard.
pub fn placement_is_stale(expected: Option<PagePlacement>, current: PagePlacement) -> bool {
    expected.is_some_and(|expected| expected != current)
}

pub fn placement_updates(order: &[Uuid], parent_id: Option<Uuid>) -> Vec<PlacementUpdate> {
    order
        .iter()
        .enumerate()
        .map(|(index, page_id)| PlacementUpdate {
            page_id: *page_id,
            parent_id,
            position: index as i32,
        })
        .collect()
}

fn json_response(status: StatusCode, body: serde_json::Value) -> axum::response::Response {
    (status, Json(body)).into_response()
}

fn conflict(reason: &str, current: PagePlacement) -> axum::response::Response {
    json_response(
        StatusCode::CONFLICT,
        serde_json::json!({ "error": "conflict", "reason": reason, "current": current }),
    )
}

fn cycle(reason: &str, current: PagePlacement) -> axum::response::Response {
    json_response(
        StatusCode::BAD_REQUEST,
        serde_json::json!({ "error": "cycle", "reason": reason, "current": current }),
    )
}

/// `PUT /api/ui/pages/:page_id/move`
///
/// Moves/reorders a page inside the current workspace. The response carries the
/// new placement plus an `undo` placement, so the shell can reverse the move
/// with the same endpoint. A stale `expected`, a parent that disappeared or a
/// page that moved underneath the caller returns `409` with the current
/// placement instead of silently overwriting another user's change.
pub(crate) async fn workspace_page_move(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(page_id): Path<Uuid>,
    Json(req): Json<MovePagePayload>,
) -> axum::response::Response {
    let Some(page) = current_workspace_page(&state, page_id) else {
        return json_response(
            StatusCode::NOT_FOUND,
            serde_json::json!({ "error": "not_found" }),
        );
    };
    let current = PagePlacement::from_page(&page);

    if placement_is_stale(req.expected, current) {
        return conflict("stale", current);
    }

    let Ok(mut conn) = state.pool.get() else {
        return json_response(
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({ "error": "database_unavailable" }),
        );
    };
    if let Err(error) = require_page_permission(
        &mut conn,
        &page,
        actor_id(&user),
        PagePermissionType::Edit,
    ) {
        return error.into_response();
    }

    let rows: Vec<DbWorkspacePage> = match aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(page.workspace_id))
        .order((
            aiworkspace_pages::position.asc(),
            aiworkspace_pages::created_at.asc(),
        ))
        .load(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("failed to load the workspace tree for page {page_id}: {e}");
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                serde_json::json!({ "error": "move_failed" }),
            );
        }
    };

    let parents = parent_index(&rows);
    if let Err(error) = can_move_page_in_tree(page_id, req.parent_id, &parents) {
        return match error {
            PageMoveError::ParentMissing => conflict("parent_missing", current),
            PageMoveError::SelfParent => cycle("self", current),
            PageMoveError::IntoDescendant => cycle("descendant", current),
        };
    }

    let old_siblings = sibling_ids(&rows, page.parent_id, Some(page_id));
    let destination_siblings = sibling_ids(&rows, req.parent_id, None);
    let requested_index = req.position.map(|position| position.max(0) as usize);
    let target_order = order_after_move(&destination_siblings, page_id, requested_index);
    let target_position = target_order
        .iter()
        .position(|id| *id == page_id)
        .unwrap_or(0) as i32;

    if req.parent_id == page.parent_id && target_order == destination_siblings {
        return Json(serde_json::json!({
            "ok": true,
            "moved": current,
            "undo": serde_json::Value::Null,
        }))
        .into_response();
    }

    let mut updates = Vec::new();
    if req.parent_id != page.parent_id {
        updates.extend(placement_updates(&old_siblings, page.parent_id));
    }
    updates.extend(placement_updates(&target_order, req.parent_id));

    let write_result = conn.transaction::<(), diesel::result::Error, _>(|conn| {
        for update in &updates {
            diesel::update(
                aiworkspace_pages::table.filter(aiworkspace_pages::id.eq(update.page_id)),
            )
            .set((
                aiworkspace_pages::parent_id.eq(update.parent_id),
                aiworkspace_pages::position.eq(update.position),
            ))
            .execute(conn)?;
        }
        Ok(())
    });

    if let Err(e) = write_result {
        log::warn!("failed to move workspace page {page_id}: {e}");
        return json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({ "error": "move_failed" }),
        );
    }

    Json(serde_json::json!({
        "ok": true,
        "moved": PagePlacement { parent_id: req.parent_id, position: target_position },
        "undo": current,
    }))
    .into_response()
}
