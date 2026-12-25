//! Colleague credentials, isolated sessions and participant seeding (#4244).

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

use super::catalog::CatalogTemplate;
use super::workday_model::{
    generate_password, hash_password, role_title, token_hash, verify_password,
    CREDENTIAL_TTL_SECS, SESSION_TTL_SECS,
};
use super::workday_store_rows::{
    event_exists_for_idempotency, insert_event, participant_email, pool_err,
    ParticipantRow, ParticipantSecretRow, Pool, RunRow, PARTICIPANT_COLUMNS, RUN_COLUMNS,
};
use super::workday_store_runs::{list_participants, participant_secret_by_id};

#[derive(QueryableByName)]
struct UserRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(Debug)]
pub(crate) struct CredentialIssue {
    pub password: String,
    pub participant: ParticipantRow,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug)]
pub(crate) enum CredentialFailure {
    NotFound,
    Replayed,
    Storage(String),
}

impl From<String> for CredentialFailure {
    fn from(value: String) -> Self {
        Self::Storage(value)
    }
}

impl From<diesel::result::Error> for CredentialFailure {
    fn from(value: diesel::result::Error) -> Self {
        Self::Storage(format!("sample workday credential transaction failed: {value}"))
    }
}

pub(crate) fn issue_credential(
    pool: &Pool,
    run_id: Uuid,
    participant_id: Uuid,
    idempotency_key: Option<&str>,
) -> Result<CredentialIssue, CredentialFailure> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let password = generate_password();
    let hash = hash_password(&password)?;
    let now = Utc::now();
    let expires_at = now + Duration::seconds(CREDENTIAL_TTL_SECS);
    conn.transaction::<CredentialIssue, CredentialFailure, _>(move |tx| {
        if let Some(key) = idempotency_key {
            if event_exists_for_idempotency(tx, run_id, key)? {
                return Err(CredentialFailure::Replayed);
            }
        }
        let participant = sql_query(format!(
            "UPDATE sample_workday_participants SET password_hash = $3, \
             credential_version = credential_version + 1, credential_issued_at = $4, \
             credential_expires_at = $5, credential_revealed_at = NULL, active = TRUE, \
             revoked_at = NULL, updated_at = NOW() \
             WHERE run_id = $1 AND id = $2 RETURNING {PARTICIPANT_COLUMNS}"
        ))
        .bind::<SqlUuid, _>(run_id)
        .bind::<SqlUuid, _>(participant_id)
        .bind::<Text, _>(&hash)
        .bind::<Timestamptz, _>(now)
        .bind::<Timestamptz, _>(expires_at.clone())
        .get_result::<ParticipantRow>(tx)
        .optional()
        .map_err(|error| pool_err(error))?
        .ok_or(CredentialFailure::NotFound)?;
        sql_query(
            "UPDATE sample_workday_sessions SET revoked_at = NOW() \
             WHERE participant_id = $1 AND revoked_at IS NULL",
        )
        .bind::<SqlUuid, _>(participant_id)
        .execute(tx)
        .map_err(|error| pool_err(error))?;
        let event_payload = json!({
            "participant_id": participant_id,
            "role": participant.role,
            "credential_version": participant.credential_version,
            "expires_at": expires_at.to_rfc3339()
        });
        if let Err(error) = insert_event(
            tx,
            run_id,
            0,
            "credential.issued",
            &["settings".to_string()],
            None,
            None,
            idempotency_key,
            &event_payload,
        ) {
            if let Some(key) = idempotency_key {
                if event_exists_for_idempotency(tx, run_id, key).unwrap_or(false) {
                    return Err(CredentialFailure::Replayed);
                }
            }
            return Err(CredentialFailure::Storage(error));
        }
        Ok(CredentialIssue {
            password,
            participant,
            expires_at,
        })
    })
}

pub(crate) fn revoke_participant(
    pool: &Pool,
    run_id: Uuid,
    participant_id: Uuid,
) -> Result<bool, String> {
    let Some(secret) = participant_secret_by_id(pool, run_id, participant_id)? else {
        return Ok(false);
    };
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let updated = sql_query(
        "UPDATE sample_workday_participants SET active = FALSE, revoked_at = NOW(), \
         credential_expires_at = NOW(), updated_at = NOW() \
         WHERE run_id = $1 AND id = $2",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<SqlUuid, _>(participant_id)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_sessions SET revoked_at = NOW() \
         WHERE participant_id = $1 AND revoked_at IS NULL",
    )
    .bind::<SqlUuid, _>(participant_id)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    insert_event(
        &mut conn,
        run_id,
        0,
        "credential.revoked",
        &["settings".to_string()],
        None,
        None,
        None,
        &json!({"participant_id": participant_id, "role": secret.role}),
    )?;
    Ok(updated > 0)
}

#[derive(Debug, Clone)]
pub(crate) struct SampleSession {
    pub(crate) run_id: Uuid,
    pub(crate) participant_id: Uuid,
    pub(crate) role: String,
    pub(crate) user_id: Uuid,
    pub(crate) display_name: String,
    pub(crate) email: String,
}

#[derive(Debug)]
pub(crate) enum SignInFailure {
    Invalid,
    Expired,
    Inactive,
    Storage(String),
}

impl From<String> for SignInFailure {
    fn from(value: String) -> Self {
        Self::Storage(value)
    }
}

pub(crate) fn sign_in_participant(
    pool: &Pool,
    email: &str,
    password: &str,
) -> Result<(SampleSession, String), SignInFailure> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let candidate = sql_query(
        "SELECT p.id, p.run_id, p.user_id, p.role, p.email, p.display_name, p.password_hash, \
         p.credential_version, p.credential_expires_at, p.active, p.revoked_at \
         FROM sample_workday_participants p \
         JOIN sample_workday_runs r ON r.id = p.run_id \
         WHERE lower(p.email) = lower($1) LIMIT 1",
    )
    .bind::<Text, _>(email)
    .get_result::<ParticipantSecretRow>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))?
    .ok_or(SignInFailure::Invalid)?;
    let run = sql_query(format!(
        "SELECT {RUN_COLUMNS} FROM sample_workday_runs WHERE id = $1 LIMIT 1"
    ))
    .bind::<SqlUuid, _>(candidate.run_id)
    .get_result::<RunRow>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))?
    .ok_or(SignInFailure::Invalid)?;
    if !verify_password(password, &candidate.password_hash) {
        return Err(SignInFailure::Invalid);
    }
    if !candidate.active
        || candidate.revoked_at.is_some()
        || run.status != "active"
        || candidate.credential_expires_at.is_some_and(|expires| expires <= Utc::now())
    {
        return Err(SignInFailure::Expired);
    }
    let token = format!("gbs_{}_{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let expires_at = Utc::now() + Duration::seconds(SESSION_TTL_SECS);
    sql_query(
        "INSERT INTO sample_workday_sessions (token_hash, run_id, participant_id, expires_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind::<Text, _>(token_hash(&token))
    .bind::<SqlUuid, _>(candidate.run_id)
    .bind::<SqlUuid, _>(candidate.id)
    .bind::<Timestamptz, _>(expires_at)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok((
        SampleSession {
            run_id: candidate.run_id,
            participant_id: candidate.id,
            role: candidate.role,
            user_id: candidate.user_id,
            display_name: candidate.display_name,
            email: candidate.email,
        },
        token,
    ))
}

pub(crate) fn resolve_sample_session(
    pool: &Pool,
    token: &str,
) -> Result<Option<SampleSession>, String> {
    if !token.starts_with("gbs_") {
        return Ok(None);
    }
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = SqlUuid)]
        run_id: Uuid,
        #[diesel(sql_type = SqlUuid)]
        participant_id: Uuid,
        #[diesel(sql_type = SqlUuid)]
        user_id: Uuid,
        #[diesel(sql_type = Text)]
        role: String,
        #[diesel(sql_type = Text)]
        display_name: String,
        #[diesel(sql_type = Text)]
        email: String,
    }
    let row = sql_query(
        "SELECT p.run_id, p.id AS participant_id, p.user_id, p.role, p.display_name, p.email \
         FROM sample_workday_sessions s \
         JOIN sample_workday_participants p ON p.id = s.participant_id \
         JOIN sample_workday_runs r ON r.id = s.run_id \
         WHERE s.token_hash = $1 AND s.revoked_at IS NULL AND s.expires_at > NOW() \
           AND p.active = TRUE AND p.revoked_at IS NULL AND r.status = 'active' \
         LIMIT 1",
    )
    .bind::<Text, _>(token_hash(token))
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))?;
    Ok(row.map(|row| SampleSession {
        run_id: row.run_id,
        participant_id: row.participant_id,
        role: row.role,
        user_id: row.user_id,
        display_name: row.display_name,
        email: row.email,
    }))
}

pub(crate) fn seed_participants(
    pool: &Pool,
    run_id: Uuid,
    template: &CatalogTemplate,
    rotate: bool,
) -> Result<Vec<ParticipantRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    for member in &template.staff {
        let role = member.role.trim().to_ascii_lowercase();
        let email = participant_email(run_id, &role);
        let password = generate_password();
        let hash = hash_password(&password)?;
        let user_id = Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("sample-workday-user:{run_id}:{role}").as_bytes(),
        );
        let participant_id = Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("sample-workday-participant:{run_id}:{role}").as_bytes(),
        );
        let existing: Option<Uuid> = sql_query(
            "SELECT id FROM sample_workday_participants WHERE run_id = $1 AND role = $2 LIMIT 1",
        )
        .bind::<SqlUuid, _>(run_id)
        .bind::<Text, _>(&role)
        .get_result::<UserRow>(&mut conn)
        .optional()
        .map_err(|error| pool_err(error))?
        .map(|row| row.id);
        if existing.is_some() {
            if rotate {
                sql_query(
                    "UPDATE sample_workday_participants SET user_id = $3, alias = $4, email = $5, \
                     display_name = $6, job_title = $7, password_hash = $8, \
                     credential_version = credential_version + 1, credential_issued_at = NOW(), \
                     credential_expires_at = NOW() + ($9::double precision * INTERVAL '1 second'), active = TRUE, \
                     revoked_at = NULL, updated_at = NOW() WHERE run_id = $1 AND role = $2",
                )
                .bind::<SqlUuid, _>(run_id)
                .bind::<Text, _>(&role)
                .bind::<SqlUuid, _>(user_id)
                .bind::<Text, _>(&member.alias)
                .bind::<Text, _>(&email)
                .bind::<Text, _>(&member.name)
                .bind::<Text, _>(role_title(&role))
                .bind::<Text, _>(&hash)
                .bind::<BigInt, _>(CREDENTIAL_TTL_SECS)
                .execute(&mut conn)
                .map_err(|error| pool_err(error))?;
            } else {
                sql_query(
                    "UPDATE sample_workday_participants SET user_id = $3, alias = $4, email = $5, \
                     display_name = $6, job_title = $7, active = TRUE, revoked_at = NULL, \
                     credential_issued_at = COALESCE(credential_issued_at, NOW()), \
                     credential_expires_at = COALESCE(credential_expires_at, NOW() + ($8::double precision * INTERVAL '1 second')), \
                     updated_at = NOW() WHERE run_id = $1 AND role = $2",
                )
                .bind::<SqlUuid, _>(run_id)
                .bind::<Text, _>(&role)
                .bind::<SqlUuid, _>(user_id)
                .bind::<Text, _>(&member.alias)
                .bind::<Text, _>(&email)
                .bind::<Text, _>(&member.name)
                .bind::<Text, _>(role_title(&role))
                .bind::<BigInt, _>(CREDENTIAL_TTL_SECS)
                .execute(&mut conn)
                .map_err(|error| pool_err(error))?;
            }
        } else {
            sql_query(
                "INSERT INTO sample_workday_participants \
                 (id, run_id, user_id, role, alias, email, display_name, job_title, password_hash, \
                  credential_version, credential_issued_at, credential_expires_at, active, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1, NOW(), \
                         NOW() + ($10::double precision * INTERVAL '1 second'), TRUE, NOW(), NOW())",
            )
            .bind::<SqlUuid, _>(participant_id)
            .bind::<SqlUuid, _>(run_id)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(&role)
            .bind::<Text, _>(&member.alias)
            .bind::<Text, _>(&email)
            .bind::<Text, _>(&member.name)
            .bind::<Text, _>(role_title(&role))
            .bind::<Text, _>(&hash)
            .bind::<BigInt, _>(CREDENTIAL_TTL_SECS)
            .execute(&mut conn)
            .map_err(|error| pool_err(error))?;
        }
    }
    drop(conn);
    list_participants(pool, run_id)
}

