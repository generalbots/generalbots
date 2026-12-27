use super::*;
use axum::extract::Extension;
use botsecurity::auth::AuthenticatedUser;

pub async fn group_detail(
    State(state): State<Arc<DirectoryApiState>>,
    Path(id): Path<uuid::Uuid>,
) -> Html<String> {
    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => return Html(String::new()),
    };

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct GroupRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        display_name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        description: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_active: bool,
    }

    let group: Option<GroupRow> = match diesel::sql_query(
        "SELECT name, display_name, description, is_active FROM rbac_groups WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result(&mut conn)
    {
        Ok(g) => Some(g),
        Err(e) => { log::debug!("group lookup failed: {e}"); None }
    };

    match group {
        Some(g) => Html(format!(
            r##"<div class="detail-section">
    <div class="detail-label">Group Name</div>
    <div class="detail-value">{display_name}</div>
</div>
<div class="detail-section">
    <div class="detail-label">Slug</div>
    <div class="detail-value">@{name}</div>
</div>
<div class="detail-section">
    <div class="detail-label">Description</div>
    <div class="detail-value">{desc}</div>
</div>
<div class="detail-section">
    <div class="detail-label">Status</div>
    <div class="detail-value">{status}</div>
</div>"##,
            display_name = html_escape(&g.display_name),
            name = html_escape(&g.name),
            desc = html_escape(g.description.as_deref().unwrap_or("—")),
            status = if g.is_active { "Active" } else { "Inactive" },
        )),
        None => Html(r#"<p class="text-muted">Group not found</p>"#.to_string()),
    }
}
pub async fn create_user(
    headers: axum::http::HeaderMap,
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<Arc<DirectoryApiState>>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let username = form.get("username").cloned().unwrap_or_else(String::new);
    let email = form.get("email").cloned().unwrap_or_else(String::new);
    let password = form.get("password").cloned().unwrap_or_else(String::new);
    let role = form.get("role").cloned().unwrap_or_else(|| "user".to_string());
    let status = form.get("status").cloned().unwrap_or_else(|| "active".to_string());

    let username = username.trim().to_string();
    let email = email.trim().to_string();
    if username.is_empty() || email.is_empty() || password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            Html("Username, email and a password of at least 8 characters are required".to_string()),
        );
    }

    // Resolve authorization before making any external identity changes.
    let org = {
        let Some(mut conn) = get_conn(&state) else {
            return (StatusCode::SERVICE_UNAVAILABLE, Html("Directory unavailable".to_string()));
        };
        let org = match crate::ui_api::workspace::organization(&mut conn, &actor) {
            Ok(id) => id,
            Err((status, message)) => return (status, Html(message)),
        };
        // Preflight before any external identity change so a denied plan never
        // leaves an orphaned directory account.
        if let Err(error) = botbilling::entitlements::with_org_entitlement(
            &mut conn,
            org,
            None,
            botbilling::entitlements::EntitlementResource::Users,
            |_tx| Ok(()),
        ) {
            let (status, message) = entitlement_error_response(&error);
            return (status, Html(message));
        }
        org
    };
    // #3154 — provision the identity-provider user first. The local row used to
    // be written on its own, which produced a "created" account that Zitadel
    // had never heard of and a login that always answered "Invalid email or
    // password". A failed provider call now fails the request instead of
    // leaving the two directories out of sync.
    let auth_service = match state.auth_service.clone() {
        Some(service) => service,
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Html("The directory client is not configured".to_string()),
            );
        }
    };
    let zitadel_id = {
        let auth = auth_service.lock().await;
        match crate::client::lifecycle::create_human_user(
            &*auth,
            &email,
            &username,
            &username,
            &username,
            Some(&password),
        )
        .await
        {
            Ok(id) => id,
            Err(e) => {
                log::error!("People create: Zitadel user creation failed: {e}");
                return (
                    StatusCode::BAD_GATEWAY,
                    Html(format!("The directory refused the user: {e}")),
                );
            }
        }
    };

    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Database unavailable".to_string()),
            );
        }
    };

    let password_hash = match hash_password(&password) {
        Ok(h) => h,
        Err(e) => {
            log::error!("Password hashing failed: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Failed to hash password".to_string()),
            );
        }
    };

    // The canonical id the login/role resolver derives from the Zitadel id, so
    // group memberships (and a later deactivate) find this row.
    let user_id = botsecurity::botsecurity_core::canonical_identity::canonical_user_id(&zitadel_id)
        .unwrap_or_else(uuid::Uuid::new_v4);
    let is_admin = role == "admin";
    let is_active = status != "inactive";

    let result = botbilling::entitlements::with_org_entitlement(
        &mut conn,
        org,
        None,
        botbilling::entitlements::EntitlementResource::Users,
        |tx| {
            diesel::sql_query(
                "WITH created AS (
                   INSERT INTO users (id, username, email, password_hash, is_active, is_admin, created_at, updated_at)
                   VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW()) RETURNING id
                 )
                 INSERT INTO user_organizations (user_id, org_id, role, is_default, joined_at)
                 SELECT id, $7, 'user', TRUE, NOW() FROM created",
            )
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Text, _>(&username)
            .bind::<diesel::sql_types::Text, _>(&email)
            .bind::<diesel::sql_types::Text, _>(&password_hash)
            .bind::<diesel::sql_types::Bool, _>(is_active)
            .bind::<diesel::sql_types::Bool, _>(is_admin)
            .bind::<diesel::sql_types::Uuid, _>(org)
            .execute(tx)?;
            Ok(())
        },
    );

    match result {
        Ok(()) => {
            if headers.get("prefer").is_some_and(|h| h == "return=minimal") {
                return (StatusCode::NO_CONTENT, Html(String::new()));
            }
            (
                StatusCode::OK,
                Html(load_users_rows(
                    &state,
                    &SearchQuery { q: None, role: None, status: None, page: None },
                )),
            )
        }
        Err(error) => {
            if matches!(&error, botbilling::entitlements::EntitlementError::Database(_)) {
                log::error!("Failed to create user: {error}");
            }
            let (status, message) = entitlement_error_response(&error);
            (status, Html(message))
        }
    }
}

fn entitlement_error_response(
    error: &botbilling::entitlements::EntitlementError,
) -> (StatusCode, String) {
    use botbilling::entitlements::EntitlementError as E;
    match error {
        E::LimitExceeded(_) => (StatusCode::PAYMENT_REQUIRED, error.to_string()),
        E::PlanIdentity(_) | E::Conflict(_) => (StatusCode::CONFLICT, error.to_string()),
        E::Database(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create user".to_string(),
        ),
    }
}
pub async fn update_user(
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<Arc<DirectoryApiState>>,
    Path(id): Path<uuid::Uuid>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let username = form.get("username").cloned().unwrap_or_else(String::new);
    let email = form.get("email").cloned().unwrap_or_else(String::new);
    let role = form.get("role").cloned().unwrap_or_else(|| "user".to_string());
    let status = form.get("status").cloned().unwrap_or_else(|| "active".to_string());

    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Database unavailable".to_string()),
            );
        }
    };

    let is_admin = role == "admin";
    let is_active = status != "inactive";

    if let Err((status, message)) = crate::ui_api::workspace::check_user(&mut conn, &actor, id) {
        return (status, Html(message));
    }
    // #1943 — `users.email` is UNIQUE: skip the write when another row already
    // owns the address instead of emitting a raw `users_email_key` violation.
    let result = diesel::sql_query(
        "UPDATE users SET username = $1, email = $2, is_admin = $3, is_active = $4, updated_at = NOW() \
         WHERE id = $5 AND NOT EXISTS ( \
           SELECT 1 FROM users other \
           WHERE other.id <> $5 AND lower(other.email) = lower($2))",
    )
    .bind::<diesel::sql_types::Text, _>(&username)
    .bind::<diesel::sql_types::Text, _>(&email)
    .bind::<diesel::sql_types::Bool, _>(is_admin)
    .bind::<diesel::sql_types::Bool, _>(is_active)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .execute(&mut conn);

    match result {
        Ok(0) => {
            log::warn!(
                "User {} not updated: {} is already in use or the user no longer exists",
                id,
                email
            );
            (
                StatusCode::CONFLICT,
                Html("Email already in use by another user".to_string()),
            )
        }
        Ok(_) => (
            StatusCode::OK,
            Html(load_users_rows(
                &state,
                &SearchQuery { q: None, role: None, status: None, page: None },
            )),
        ),
        Err(e) => {
            log::error!("Failed to update user {}: {}", id, e);
            (StatusCode::INTERNAL_SERVER_ERROR, Html("Failed to update user".to_string()))
        }
    }
}
pub(super) fn hash_password(password: &str) -> anyhow::Result<String> {
    use argon2::password_hash::{rand_core::OsRng, SaltString};
    use argon2::{Argon2, PasswordHasher};

    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("Password hashing failed: {}", e))?
        .to_string();
    Ok(hash)
}
pub(super) fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
