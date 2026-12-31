use super::*;

/// Resolve the effective role for `user` on a resource. Order: explicit user
/// grant (owner first), then a domain grant matching the user's email domain.
/// Returns None when the user has no access.
pub(crate) fn effective_role(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    resource_type: &str,
    resource_id: &str,
) -> Option<String> {
    let uid = collab_user_id(user);
    let uname = collab_user_name(user);

    #[derive(QueryableByName)]
    struct RoleRow {
        #[diesel(sql_type = Text)]
        pub(crate) role: String,
    }

    let rows = match diesel::sql_query(
        "SELECT role FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2 \
           AND lower(btrim(grantee_type)) = 'user' \
           AND (lower(btrim(grantee_id)) = lower(btrim($3)) \
                OR lower(btrim(grantee_id)) = lower(btrim($4)) \
                OR lower(btrim(grantee_id)) IN ( \
                    SELECT lower(btrim(u.email)) FROM users u \
                    WHERE u.id::text = $5 AND COALESCE(u.is_active, true) = true \
                    UNION \
                    SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                    WHERE uea.user_id::text = $5 AND COALESCE(uea.is_active, true) = true \
                )) \
         ORDER BY CASE lower(btrim(role)) WHEN 'owner' THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind::<Text, _>(resource_type)
    .bind::<Text, _>(resource_id)
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(&uname)
    .bind::<Text, _>(user.user_id.to_string())
    .load::<RoleRow>(conn)
    {
        Ok(r) => r,
        Err(e) => {
            warn!("permission lookup failed: {e}");
            return None;
        }
    };
    if let Some(r) = rows.into_iter().next() {
        return Some(r.role.trim().to_ascii_lowercase());
    }

    if let Some(ref email) = user.email {
        if let Some(domain) = email.split('@').nth(1) {
            let bare = domain.to_string();
            let at = format!("@{domain}");
            let rows = match diesel::sql_query(
                "SELECT role FROM resource_permissions \
                 WHERE resource_type = $1 AND resource_id = $2 \
                   AND lower(btrim(grantee_type)) = 'domain' \
                   AND (lower(btrim(grantee_id)) = lower(btrim($3)) \
                        OR lower(btrim(grantee_id)) = lower(btrim($4))) \
                 ORDER BY CASE lower(btrim(role)) WHEN 'owner' THEN 0 ELSE 1 END LIMIT 1",
            )
            .bind::<Text, _>(resource_type)
            .bind::<Text, _>(resource_id)
            .bind::<Text, _>(&bare)
            .bind::<Text, _>(&at)
            .load::<RoleRow>(conn)
            {
                Ok(r) => r,
                Err(e) => {
                    warn!("domain permission lookup failed: {e}");
                    return None;
                }
            };
            if let Some(r) = rows.into_iter().next() {
                return Some(r.role.trim().to_ascii_lowercase());
            }
        }
    }
    None
}

/// Pure ownership predicate over a role resolved from `resource_permissions`.
/// `None` means the caller has no grant at all (a foreign resource), which is
/// never ownership. The role comes from `effective_role`, which derives the
/// caller identity from *verified* JWT claims (user id / email / email domain),
/// never from a request parameter (#2768).
pub(crate) fn is_owner_role(role: Option<&str>) -> bool {
    role == Some("owner")
}

/// Pure access predicate over a role resolved from `resource_permissions`.
/// Any explicit grant — viewer, commenter, editor or owner — is legitimate
/// collaboration; `None` (foreign resource) is denied. The admin/super-admin
/// bypass is applied in [`has_collab_access`], where the verified
/// `AuthenticatedUser` claims are available (#2768).
pub(crate) fn grants_collab_access(role: Option<&str>) -> bool {
    matches!(role, Some("viewer" | "commenter" | "editor" | "owner"))
}

/// A comment or reaction write needs at least the commenter capability. An
/// explicit low grant wins over the admin shortcut: a caller who was given
/// `viewer` on this resource must not write comments on it (#3059). With no
/// grant at all the admin/super-admin bypass still applies, so administrators
/// can moderate resources that were never shared explicitly.
pub(crate) fn has_comment_access(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    match effective_role(conn, user, resource_type, resource_id).as_deref() {
        Some("viewer") => false,
        Some("commenter" | "editor" | "owner") => true,
        _ => user.is_admin() || user.is_super_admin(),
    }
}

/// A task reporter or assignee may collaborate on that task without a
/// separate `resource_permissions` row. The task relationship is honored
/// only when the authenticated user, verified request org and verified branch
/// all match an active task membership; this never grants global task access.
pub(crate) fn has_task_actor_access(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    headers: &HeaderMap,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    if resource_type != "task" || user.user_id.is_nil() {
        return false;
    }
    let Some(org_id) = botsecurity_core::tenant::org_from_request(headers)
        .filter(|id| user.organization_id == Some(*id))
    else {
        return false;
    };
    let Some(branch_id) = botsecurity_core::tenant::branch_from_request(headers, conn) else {
        return false;
    };
    let Ok(task_id) = uuid::Uuid::parse_str(resource_id) else {
        return false;
    };

    #[derive(QueryableByName)]
    struct TaskAccessRow {
        #[diesel(sql_type = SqlUuid)]
        org_id: uuid::Uuid,
        #[diesel(sql_type = SqlUuid)]
        branch_id: uuid::Uuid,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        reporter_id: Option<uuid::Uuid>,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        assignee_id: Option<uuid::Uuid>,
    }

    let task = diesel::sql_query(
        "SELECT b.org_id, t.branch_id, t.reporter_id, t.assignee_id \
         FROM tasks t \
         JOIN branches b ON b.id = t.branch_id AND b.is_active IS TRUE \
         JOIN users u ON u.id = $4 AND u.is_active IS TRUE \
         JOIN user_organizations membership ON membership.user_id = u.id \
           AND membership.org_id = b.org_id \
         WHERE t.id = $1 AND t.branch_id = $2 AND b.org_id = $3",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(user.user_id)
    .get_result::<TaskAccessRow>(conn)
    .optional()
    .ok()
    .flatten();

    task.is_some_and(|task| {
        task_actor_scope_matches(
            user.user_id,
            org_id,
            branch_id,
            task.org_id,
            task.branch_id,
            task.reporter_id,
            task.assignee_id,
        )
    })
}

/// Task comments keep explicit resource grants, and add the task's own
/// reporter/assignee relationship. Unlike the generic collaboration ACL this
/// deliberately has no global admin bypass for task resources.
pub(crate) fn has_task_collab_access(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    headers: &HeaderMap,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    resource_type == "task"
        && (grants_collab_access(effective_role(conn, user, resource_type, resource_id).as_deref())
            || has_task_actor_access(conn, user, headers, resource_type, resource_id))
}

/// Task comment writes honor commenter-or-higher grants and the same
/// branch-scoped reporter/assignee relationship. An explicit viewer grant
/// continues to deny writing.
pub(crate) fn has_task_comment_access(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    headers: &HeaderMap,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    if resource_type != "task" {
        return false;
    }
    match effective_role(conn, user, resource_type, resource_id).as_deref() {
        Some("viewer") => false,
        Some("commenter" | "editor" | "owner") => true,
        _ => has_task_actor_access(conn, user, headers, resource_type, resource_id),
    }
}

fn task_actor_scope_matches(
    actor_id: uuid::Uuid,
    request_org_id: uuid::Uuid,
    request_branch_id: uuid::Uuid,
    task_org_id: uuid::Uuid,
    task_branch_id: uuid::Uuid,
    reporter_id: Option<uuid::Uuid>,
    assignee_id: Option<uuid::Uuid>,
) -> bool {
    !actor_id.is_nil()
        && request_org_id == task_org_id
        && request_branch_id == task_branch_id
        && (reporter_id == Some(actor_id) || assignee_id == Some(actor_id))
}

/// Gate every collab REST handler on the caller's relationship to the target
/// resource. Scope is derived from verified claims only: the `AuthenticatedUser`
/// extracted by the auth middleware (admin flags, user id, email, domain). The
/// resource type/id come from the request but are only used as a lookup key into
/// `resource_permissions`. Fail closed: no grant and no admin claim → deny.
pub(crate) fn has_collab_access(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    user.is_admin()
        || user.is_super_admin()
        || grants_collab_access(effective_role(conn, user, resource_type, resource_id).as_deref())
}

pub(crate) fn is_owner(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    is_owner_role(effective_role(conn, user, resource_type, resource_id).as_deref())
}

/// Bootstrap ownership: if a resource has no owner grant yet, make the current
/// user its owner. Returns true if the user is (now) the owner. This lets the
/// first collaborator to share a resource claim ownership without any client
/// input.
pub(crate) fn ensure_owner(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    if is_owner(conn, user, resource_type, resource_id) {
        return true;
    }
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        pub(crate) count: i64,
    }
    let owned = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2 \
           AND lower(btrim(grantee_type)) = 'user' \
           AND lower(btrim(role)) = 'owner'",
    )
    .bind::<Text, _>(resource_type)
    .bind::<Text, _>(resource_id)
    .load::<CountRow>(conn)
    .ok()
    .and_then(|mut r| r.pop())
    .map(|r| r.count)
    .unwrap_or(0);
    if owned > 0 {
        return false;
    }
    let uid = collab_user_id(user);
    let res = diesel::sql_query(
        "INSERT INTO resource_permissions \
         (resource_type, resource_id, grantee_type, grantee_id, role) \
         VALUES ($1, $2, 'user', $3, 'owner') ON CONFLICT DO NOTHING",
    )
    .bind::<Text, _>(resource_type)
    .bind::<Text, _>(resource_id)
    .bind::<Text, _>(&uid)
    .execute(conn);
    match res {
        Ok(_) => true,
        Err(e) => {
            warn!("owner bootstrap failed: {e}");
            false
        }
    }
}

#[cfg(test)]
mod task_access_tests {
    use super::task_actor_scope_matches;
    use uuid::Uuid;

    #[test]
    fn task_reporter_and_assignee_require_matching_org_and_branch() {
        let user = Uuid::new_v4();
        let other = Uuid::new_v4();
        let org = Uuid::new_v4();
        let branch = Uuid::new_v4();
        assert!(task_actor_scope_matches(user, org, branch, org, branch, Some(user), None));
        assert!(task_actor_scope_matches(user, org, branch, org, branch, None, Some(user)));
        assert!(!task_actor_scope_matches(user, org, branch, org, branch, Some(other), None));
        assert!(!task_actor_scope_matches(user, Uuid::new_v4(), branch, org, branch, Some(user), None));
        assert!(!task_actor_scope_matches(user, org, Uuid::new_v4(), org, branch, None, Some(user)));
        assert!(!task_actor_scope_matches(Uuid::nil(), org, branch, org, branch, None, Some(Uuid::nil())));
    }
}
