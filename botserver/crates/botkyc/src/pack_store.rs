//! Storage side of the contact KYC pack: branch-scoped readers and the two
//! writes the request performs (the identity profile and the handed-over
//! document). Kept apart from `pack.rs` so both files stay small.

use axum::http::StatusCode;
use diesel::prelude::*;
use uuid::Uuid;

use crate::db;

/// One identity document attached to the customer.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DocumentView {
    pub id: Uuid,
    pub document_type: String,
    pub document_number: String,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Drive object key of the attached image, when the reviewer attached one.
    #[serde(default)]
    pub image_url: Option<String>,
}

/// Documents listed per contact.
pub(crate) const CONTACT_DOCUMENT_LIMIT: i64 = 100;

#[derive(diesel::QueryableByName)]
pub(crate) struct ContactRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    first_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    company: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    email: Option<String>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct ProfileRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(crate) legal_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(crate) tax_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    pub(crate) risk_score: Option<i32>,
}

#[derive(diesel::QueryableByName)]
struct DocumentRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    document_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    document_number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    verification_status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    front_image_url: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct BotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

pub(crate) fn internal(error: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

/// Contact of the caller's branch, or a 404 that reveals nothing.
pub(crate) fn load_contact(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Uuid,
) -> Result<ContactRow, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT first_name, last_name, company, email FROM xrm_contacts \
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<ContactRow>(conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Contact {contact_id} not found")))
}

pub(crate) fn contact_name(contact: &ContactRow) -> String {
    let person = [contact.first_name.as_deref(), contact.last_name.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    for candidate in [person.as_str(), contact.company.as_deref().unwrap_or(""), contact.email.as_deref().unwrap_or("")] {
        if !candidate.trim().is_empty() {
            return candidate.trim().to_string();
        }
    }
    "Unnamed contact".to_string()
}

pub(crate) fn mask_tax_id(tax_id: Option<&str>) -> Option<String> {
    let tax_id = tax_id.map(str::trim).filter(|value| !value.is_empty())?;
    let tail: String = tax_id
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Some(format!("***{tail}"))
}

pub(crate) fn load_profile(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Uuid,
) -> Result<Option<ProfileRow>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, legal_name, tax_id, risk_score FROM identity_profiles \
         WHERE branch_id = $1 AND person_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .get_result::<ProfileRow>(conn)
    .optional()
    .map_err(db::map_diesel_err)
}

pub(crate) fn load_documents(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Uuid,
) -> Result<Vec<DocumentView>, (StatusCode, String)> {
    let rows: Vec<DocumentRow> = diesel::sql_query(
        "SELECT d.id, d.document_type, d.document_number, d.verification_status, d.created_at, \
                d.front_image_url \
         FROM identity_documents d \
         JOIN identity_profiles p ON p.id = d.profile_id AND p.branch_id = d.branch_id \
         WHERE d.branch_id = $1 AND p.person_id = $2 \
         ORDER BY d.created_at DESC LIMIT $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::BigInt, _>(CONTACT_DOCUMENT_LIMIT)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    Ok(rows
        .into_iter()
        .map(|row| DocumentView {
            id: row.id,
            document_type: row.document_type,
            document_number: row.document_number,
            status: row.verification_status,
            created_at: row.created_at,
            image_url: row.front_image_url,
        })
        .collect())
}

pub(crate) fn ensure_profile(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Uuid,
    legal_name: &str,
) -> Result<ProfileRow, (StatusCode, String)> {
    if let Some(profile) = load_profile(conn, branch, contact_id)? {
        return Ok(profile);
    }
    let bot: BotRow = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<BotRow>(conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(|| {
        (
            StatusCode::CONFLICT,
            "no active bot in this workspace: cannot open a KYC case".to_string(),
        )
    })?;
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO identity_profiles \
         (id, bot_id, person_id, branch_id, legal_name, tax_id, kyc_status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, '', 'pending', NOW(), NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(bot.id)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(legal_name)
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(ProfileRow {
        id,
        legal_name: Some(legal_name.to_string()),
        tax_id: Some(String::new()),
        risk_score: None,
    })
}

/// Validates a Drive object key handed over with the request (#3080).
///
/// The key is only a reference the panel opens through `/api/files/*`; it must
/// stay a relative bot-scope key. Absolute paths and traversal segments,
/// backslashes and control characters are refused instead of stored.
pub(crate) fn validate_document_path(path: &str) -> Result<String, (StatusCode, String)> {
    let trimmed = path.trim();
    let invalid = trimmed.is_empty()
        || trimmed.len() > 300
        || trimmed.starts_with('/')
        || trimmed
            .split('/')
            .any(|segment| segment == "." || segment == "..")
        || trimmed.contains('\\')
        || trimmed.chars().any(char::is_control);
    if invalid {
        return Err((
            StatusCode::BAD_REQUEST,
            "document_path must be a relative drive key".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod document_path_tests {
    use super::validate_document_path;
    use axum::http::StatusCode;

    #[test]
    fn document_keys_allow_double_dots_inside_a_filename() {
        assert_eq!(
            validate_document_path("proofs/passport..scan.png"),
            Ok("proofs/passport..scan.png".to_string())
        );
    }

    #[test]
    fn document_keys_reject_current_and_parent_path_segments() {
        for path in ["./proof.png", "proofs/../proof.png", ".."] {
            let error = validate_document_path(path).expect_err("path segment must be refused");
            assert_eq!(error.0, StatusCode::BAD_REQUEST);
        }
    }
}

/// Registers a document handed over with the request as a pending identity
/// document, so the pack lists it and the score moves from `no_documents` to
/// `documents_pending_verification`.
///
/// When the reviewer attached an image first, `document_path` is the Drive key
/// of that upload and is stored in `front_image_url` (the column the identity
/// schema already offers). The reference and the binary stay linked without a
/// new table.
pub(crate) fn register_document(
    conn: &mut PgConnection,
    branch: Uuid,
    profile_id: Uuid,
    document: &str,
    document_path: Option<&str>,
) -> Result<(), (StatusCode, String)> {
    let number: String = document.trim().chars().take(100).collect();
    if number.is_empty() {
        return Ok(());
    }
    let image_url = match document_path.map(str::trim).filter(|path| !path.is_empty()) {
        Some(path) => Some(validate_document_path(path)?),
        None => None,
    };
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let existing: CountRow = diesel::sql_query(
        "SELECT count(*) AS n FROM identity_documents \
         WHERE branch_id = $1 AND profile_id = $2 AND document_number = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(profile_id)
    .bind::<diesel::sql_types::Text, _>(&number)
    .get_result(&mut *conn)
    .map_err(db::map_diesel_err)?;
    if existing.n > 0 {
        // A repeated request keeps one row; a newly attached image fills the
        // gap of a reference registered before the upload existed.
        if let Some(image_url) = image_url {
            diesel::sql_query(
                "UPDATE identity_documents SET front_image_url = $1 \
                 WHERE branch_id = $2 AND profile_id = $3 AND document_number = $4 \
                   AND front_image_url IS NULL",
            )
            .bind::<diesel::sql_types::Text, _>(image_url)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Uuid, _>(profile_id)
            .bind::<diesel::sql_types::Text, _>(&number)
            .execute(&mut *conn)
            .map_err(db::map_diesel_err)?;
        }
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO identity_documents \
         (id, bot_id, profile_id, branch_id, document_type, document_number, \
          front_image_url, verification_status, created_at) \
         SELECT $1, b.id, $2, $3, 'other', $4, $5, 'pending', NOW() \
         FROM bots b WHERE b.branch_id = $3 AND b.is_active = true \
         ORDER BY b.is_default_for_branch DESC, b.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(profile_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&number)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(image_url)
    .execute(&mut *conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}

