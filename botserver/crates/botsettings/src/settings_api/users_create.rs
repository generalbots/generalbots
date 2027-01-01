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
    let scope = botsecurity_core::tenant::org_from_request(&headers);
    let org_id = match resolve_org_for_user_create(&mut conn, caller_id, scope) {
        Ok(org) => org,
        Err(diesel::result::Error::NotFound) => {
            return (
                StatusCode::FORBIDDEN,
                Html("Organization membership required".to_string()),
            );
        }
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Database unavailable".to_string()),
            )
        }
    };

    let inserted: Result<usize, botbilling::entitlements::EntitlementError> = match org_id {
        Some(org_id) => botbilling::entitlements::with_org_entitlement(
            &mut conn,
            org_id,
            None,
            botbilling::entitlements::EntitlementResource::Users,
            |tx| {
                Ok(insert_user_row(
                    tx,
                    user_id,
                    &username,
                    &email,
                    &hash,
                    is_admin,
                    Some(org_id),
                )?)
            },
        ),
        None => {
            // No organization exists yet (first-run bootstrap): there is no
            // tenant plan to charge for this initial user row.
            insert_user_row(&mut conn, user_id, &username, &email, &hash, is_admin, None)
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
                E::PlanIdentity(_) | E::Conflict(_) => {
                    (StatusCode::CONFLICT, Html(html_escape(&error.to_string())))
                }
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
    current: Option<uuid::Uuid>,
) -> diesel::QueryResult<Option<uuid::Uuid>> {
    use diesel::sql_types::{Nullable, Uuid as SqlUuid};
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = Nullable<SqlUuid>)]
        org_id: Option<uuid::Uuid>,
    }
    // Only the initial installation can create a user without a membership.
    // A stale session must not silently spend a different organization's seat.
    diesel::sql_query(
        "SELECT m.org_id FROM user_organizations m
         JOIN organizations o ON o.org_id = m.org_id
         WHERE m.user_id = $1 AND m.org_id = $2 AND m.org_id <> '00000000-0000-0000-0000-000000000000'::uuid
         UNION ALL SELECT NULL::uuid WHERE NOT EXISTS
             (SELECT 1 FROM organizations WHERE org_id <> '00000000-0000-0000-0000-000000000000'::uuid)
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(caller_id)
    .bind::<Nullable<SqlUuid>, _>(current)
    .get_result::<OrgRow>(conn)
    .map(|row| row.org_id)
}

fn insert_user_row(
    conn: &mut diesel::PgConnection,
    user_id: uuid::Uuid,
    username: &str,
    email: &str,
    password_hash: &str,
    is_admin: bool,
    org_id: Option<uuid::Uuid>,
) -> Result<usize, diesel::result::Error> {
    let inserted = diesel::sql_query(
        "INSERT INTO users (id, username, email, password_hash, is_active, is_admin, created_at, updated_at)
         VALUES ($1, $2, $3, $4, true, $5, NOW(), NOW()) ON CONFLICT (email) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(username)
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Text, _>(password_hash)
    .bind::<diesel::sql_types::Bool, _>(is_admin)
    .execute(conn)?;

    // The create-user form's role controls the platform users.is_admin flag.
    // Organization membership remains an ordinary default `user`, matching
    // the Settings group user-creation path. Keep both writes in the caller's
    // entitlement transaction so quota accounting cannot observe a user row
    // without its membership (or a membership without its user).
    if inserted == 1 {
        if let Some(org_id) = org_id {
            diesel::sql_query(
                "INSERT INTO user_organizations (user_id, org_id, role, is_default, joined_at)
                 VALUES ($1, $2, 'user', TRUE, NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .execute(conn)?;
        }
    }
    Ok(inserted)
}

#[cfg(test)]
#[test]
#[ignore = "requires SETTINGS_TEST_DATABASE_URL with Settings tables"]
fn user_creation_accounts_for_membership_and_rolls_back_on_failure() {
    use diesel::{connection::SimpleConnection, Connection, PgConnection};
    use uuid::Uuid;
    let mut db =
        PgConnection::establish(&std::env::var("SETTINGS_TEST_DATABASE_URL").unwrap()).unwrap();
    db.batch_execute(
        "SET search_path TO pg_temp;
        CREATE TEMP TABLE users (LIKE public.users INCLUDING ALL);
        CREATE TEMP TABLE user_organizations (LIKE public.user_organizations INCLUDING ALL);
        CREATE TEMP TABLE organizations (org_id uuid PRIMARY KEY);",
    )
    .unwrap();
    let user = Uuid::new_v4();
    let org = Uuid::new_v4();
    assert_eq!(
        resolve_org_for_user_create(&mut db, user, None).unwrap(),
        None
    );
    diesel::sql_query("INSERT INTO organizations VALUES ($1)")
        .bind::<diesel::sql_types::Uuid, _>(org)
        .execute(&mut db)
        .unwrap();
    assert!(resolve_org_for_user_create(&mut db, user, Some(org)).is_err());
    let create = |conn: &mut PgConnection| {
        conn.transaction::<_, diesel::result::Error, _>(|tx| {
            insert_user_row(
                tx,
                user,
                "local-test",
                "test@example.invalid",
                "disabled",
                false,
                Some(org),
            )
        })
    };
    db.batch_execute("ALTER TABLE user_organizations ADD CONSTRAINT rejected CHECK(false)")
        .unwrap();
    assert!(create(&mut db).is_err());
    db.batch_execute("ALTER TABLE user_organizations DROP CONSTRAINT rejected")
        .unwrap();
    assert_eq!(create(&mut db).unwrap(), 1);
    assert_eq!(
        resolve_org_for_user_create(&mut db, user, Some(org)).unwrap(),
        Some(org)
    );
    assert!(resolve_org_for_user_create(&mut db, user, Some(Uuid::new_v4())).is_err());
    assert_eq!(create(&mut db).unwrap(), 0);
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
