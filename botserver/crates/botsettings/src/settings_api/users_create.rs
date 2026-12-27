use super::*;

pub async fn users_create(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Form(form): axum::extract::Form<UserCreateForm>,
) -> impl IntoResponse {
    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Database unavailable".to_string()),
            )
        }
    };
    let caller_id = match resolve_user_id(&state, &headers) {
        Ok(id) => id,
        Err(e) => return e,
    };
    if !is_admin_user(&state, caller_id) {
        return (
            StatusCode::FORBIDDEN,
            Html("Admin role required".to_string()),
        );
    }

    let username = form.username.unwrap_or_else(String::new);
    let email = form.email.unwrap_or_else(String::new);
    let password = form.password.unwrap_or_else(String::new);
    if username.trim().is_empty() || email.trim().is_empty() || password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            Html(
                "Username, email and a password of at least 8 characters are required".to_string(),
            ),
        );
    }

    let hash = match hash_password(&password) {
        Ok(h) => h,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Failed to hash password".to_string()),
            )
        }
    };
    let is_admin = form.role.as_deref() == Some("admin");
    let user_id = uuid::Uuid::new_v4();
    let org_id = resolve_org_for_user_create(&mut conn, caller_id);

    let inserted: Result<usize, botbilling::entitlements::EntitlementError> = match org_id {
        Some(org_id) => botbilling::entitlements::with_org_entitlement(
            &mut conn,
            org_id,
            None,
            botbilling::entitlements::EntitlementResource::Users,
            |tx| Ok(insert_user_row(tx, user_id, &username, &email, &hash, is_admin)?),
        ),
        None => {
            // No organization exists yet (first-run bootstrap): there is no
            // tenant plan to charge for this initial user row.
            insert_user_row(&mut conn, user_id, &username, &email, &hash, is_admin)
                .map_err(botbilling::entitlements::EntitlementError::from)
        }
    };

    match inserted {
        Ok(1) => (
            StatusCode::OK,
            Html(format!(
                "User <strong>{}</strong> created",
                html_escape(&username)
            )),
        ),
        Ok(_) => (
            StatusCode::CONFLICT,
            Html("A user with this email already exists".to_string()),
        ),
        Err(error) => {
            use botbilling::entitlements::EntitlementError as E;
            match &error {
                E::LimitExceeded(_) => (
                    StatusCode::PAYMENT_REQUIRED,
                    Html(html_escape(&error.to_string())),
                ),
                E::PlanIdentity(_) | E::Conflict(_) => (
                    StatusCode::CONFLICT,
                    Html(html_escape(&error.to_string())),
                ),
                E::Database(_) => {
                    log::error!("users_create insert failed: {error}");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Html("Failed to create user".to_string()),
                    )
                }
            }
        }
    }
}

fn resolve_org_for_user_create(
    conn: &mut diesel::PgConnection,
    caller_id: uuid::Uuid,
) -> Option<uuid::Uuid> {
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: uuid::Uuid,
    }
    let from_caller = diesel::sql_query(
        "SELECT org_id FROM user_organizations WHERE user_id = $1 \
         ORDER BY COALESCE(is_default, false) DESC, joined_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller_id)
    .get_result::<OrgRow>(conn)
    .ok()
    .map(|row| row.org_id)
    .filter(|id| !id.is_nil());
    from_caller.or_else(|| {
        diesel::sql_query(
            "SELECT org_id FROM organizations \
             WHERE org_id <> '00000000-0000-0000-0000-000000000000'::uuid \
             ORDER BY (slug = 'default') DESC, created_at ASC LIMIT 1",
        )
        .get_result::<OrgRow>(conn)
        .ok()
        .map(|row| row.org_id)
    })
}

fn insert_user_row(
    conn: &mut diesel::PgConnection,
    user_id: uuid::Uuid,
    username: &str,
    email: &str,
    password_hash: &str,
    is_admin: bool,
) -> Result<usize, diesel::result::Error> {
    diesel::sql_query(
        "INSERT INTO users (id, username, email, password_hash, is_active, is_admin, created_at, updated_at)
         VALUES ($1, $2, $3, $4, true, $5, NOW(), NOW()) ON CONFLICT (email) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(username)
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Text, _>(password_hash)
    .bind::<diesel::sql_types::Bool, _>(is_admin)
    .execute(conn)
}
pub fn hash_password(password: &str) -> anyhow::Result<String> {
    use argon2::password_hash::{rand_core::OsRng, SaltString};
    use argon2::{Argon2, PasswordHasher};

    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    Ok(argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("Password hashing failed: {e}"))?
        .to_string())
}
pub fn random_key(len: usize) -> String {
    use rand::Rng;
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::rng();
    (0..len)
        .map(|_| CHARS[rng.random_range(0..CHARS.len())] as char)
        .collect()
}
