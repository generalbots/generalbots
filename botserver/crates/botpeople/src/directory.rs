//! #3118 — filter-aware People directory query.
//!
//! One SQL statement and one bind list serve the grid
//! (`GET /api/people/directory`) and both export shapes
//! (`GET /api/people/export[.csv|.zip]`), so what the user filters on screen is
//! exactly what the download contains.
//!
//! The suite People app renders the XRM contact table
//! (`botui/ui/suite/people/modules/people-state/01_state_helpers.js` sets
//! `API_BASE = "/api/xrm/contacts"`), therefore the directory reads
//! `xrm_contacts`. Exporting the HR `people` table from this app would hand the
//! administrator a file that contradicts the rows the grid shows.

use super::*;
use diesel::pg::Pg;
use diesel::query_builder::{BoxedSqlQuery, SqlQuery};
use diesel::sql_types::{Array, Nullable, Text, Timestamptz, Uuid as SqlUuid, Varchar};

/// Filters accepted by the directory list and both export shapes.
///
/// `limit`/`offset` only apply to the grid; the export always streams every
/// matching row.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct DirectoryFilter {
    /// Matches first name, last name, email, company or job title.
    pub search: Option<String>,
    pub email: Option<String>,
    pub company: Option<String>,
    pub title: Option<String>,
    /// Comma separated; a row matches when it carries every listed tag.
    pub tags: Option<String>,
    pub source: Option<String>,
    pub status: Option<String>,
    /// A–Z or `#`, the letter strip above the list.
    pub letter: Option<String>,
    /// `csv` (default) or `zip`; only the export route reads it.
    pub format: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// The filter values exactly as they are bound into the statement.
#[derive(Debug, Default, Clone)]
pub(crate) struct BoundFilters {
    pub search: Option<String>,
    pub email: Option<String>,
    pub company: Option<String>,
    pub title: Option<String>,
    pub tags: Option<Vec<Option<String>>>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub letter: Option<String>,
}

impl DirectoryFilter {
    /// Trims every value, drops the empty ones and turns free text into an
    /// `ILIKE` pattern so a blank form never filters rows out.
    pub(crate) fn bound(&self) -> BoundFilters {
        BoundFilters {
            search: self.search.as_deref().and_then(like_pattern),
            email: self.email.as_deref().and_then(like_pattern),
            company: self.company.as_deref().and_then(like_pattern),
            title: self.title.as_deref().and_then(like_pattern),
            tags: self.tags.as_deref().and_then(tag_list),
            source: self.source.as_deref().and_then(trimmed),
            status: self.status.as_deref().and_then(trimmed),
            letter: self.letter.as_deref().and_then(letter_of),
        }
    }
}

fn trimmed(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// `%term%` with the `LIKE` metacharacters escaped, so a search for `50%`
/// does not match every row.
pub(crate) fn like_pattern(value: &str) -> Option<String> {
    let value = trimmed(value)?;
    let escaped = value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    Some(format!("%{escaped}%"))
}

fn tag_list(value: &str) -> Option<Vec<Option<String>>> {
    let tags: Vec<Option<String>> = value
        .split(',')
        .filter_map(|tag| trimmed(tag))
        .map(Some)
        .collect();
    if tags.is_empty() {
        None
    } else {
        Some(tags)
    }
}

fn letter_of(value: &str) -> Option<String> {
    let letter = trimmed(value)?;
    let first = letter.chars().next()?;
    Some(first.to_uppercase().to_string())
}

/// A directory row: every exportable column of `xrm_contacts`, with the
/// authentication hash deliberately absent from the projection.
#[derive(Debug, Clone, QueryableByName, Serialize)]
pub(crate) struct DirectoryContact {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub first_name: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub last_name: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub email: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub phone: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub mobile: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub company: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub job_title: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub source: Option<String>,
    #[diesel(sql_type = Varchar)]
    pub status: String,
    #[diesel(sql_type = Nullable<Array<Nullable<Text>>>)]
    pub tags: Option<Vec<Option<String>>>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub owner_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Varchar>)]
    #[serde(skip_serializing)]
    pub address_line1: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    #[serde(skip_serializing)]
    pub address_line2: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub city: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub state: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    #[serde(skip_serializing)]
    pub postal_code: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub country: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    #[serde(skip_serializing)]
    pub notes: Option<String>,
    #[diesel(sql_type = Nullable<diesel::sql_types::Jsonb>)]
    #[serde(skip_serializing)]
    pub custom_fields: Option<serde_json::Value>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

/// Projection shared by the grid and both exports (never `pass_hash`).
const CONTACT_COLUMNS: &str = "id, first_name, last_name, email, phone, mobile, company, \
     job_title, source, status, tags, owner_id, address_line1, address_line2, city, state, \
     postal_code, country, notes, custom_fields, created_at, updated_at";

/// The only WHERE clause the directory uses. Values arrive as binds; no user
/// input is ever interpolated into SQL.
const WHERE_SQL: &str = "branch_id = $1 \
     AND ($2::text IS NULL OR first_name ILIKE $2 OR last_name ILIKE $2 OR email ILIKE $2 \
          OR company ILIKE $2 OR job_title ILIKE $2 OR concat_ws(' ', first_name, last_name) ILIKE $2) \
     AND ($3::text IS NULL OR email ILIKE $3) \
     AND ($4::text IS NULL OR company ILIKE $4) \
     AND ($5::text IS NULL OR job_title ILIKE $5) \
     AND ($6::text[] IS NULL OR NOT EXISTS ( \
           SELECT 1 FROM unnest($6::text[]) AS want \
           WHERE NOT EXISTS ( \
               SELECT 1 FROM unnest(xrm_contacts.tags) AS have \
               WHERE have IS NOT NULL AND lower(have) = lower(want)))) \
     AND ($7::text IS NULL OR source = $7) \
     AND ($8::text IS NULL OR status = $8) \
     AND ($9::text IS NULL OR upper(left(coalesce(nullif(last_name, ''), \
          nullif(first_name, ''), '#'), 1)) = upper($9))";

const ORDER_SQL: &str = "ORDER BY last_name ASC NULLS LAST, first_name ASC NULLS LAST, id ASC";

pub(crate) fn count_sql() -> String {
    format!("SELECT count(*) AS total FROM xrm_contacts WHERE {WHERE_SQL}")
}

pub(crate) fn page_sql() -> String {
    format!(
        "SELECT {CONTACT_COLUMNS} FROM xrm_contacts WHERE {WHERE_SQL} {ORDER_SQL} \
         LIMIT $10 OFFSET $11"
    )
}

/// `total` arrives as `BigInt`; keep the type in one place for the count query.
#[derive(Debug, QueryableByName)]
pub(crate) struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub total: i64,
}

/// Binds `$1`..`$9` — the same order the WHERE clause declares.
fn bind_filters<'f>(
    mut query: BoxedSqlQuery<'f, Pg, SqlQuery>,
    branch_id: Uuid,
    filter: &BoundFilters,
) -> BoxedSqlQuery<'f, Pg, SqlQuery> {
    query = query.bind::<SqlUuid, _>(branch_id);
    query = query.bind::<Nullable<Text>, _>(filter.search.clone());
    query = query.bind::<Nullable<Text>, _>(filter.email.clone());
    query = query.bind::<Nullable<Text>, _>(filter.company.clone());
    query = query.bind::<Nullable<Text>, _>(filter.title.clone());
    query = query.bind::<Nullable<Array<Nullable<Text>>>, _>(filter.tags.clone());
    query = query.bind::<Nullable<Text>, _>(filter.source.clone());
    query = query.bind::<Nullable<Text>, _>(filter.status.clone());
    query = query.bind::<Nullable<Text>, _>(filter.letter.clone());
    query
}

pub(crate) fn count_rows(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    filter: &BoundFilters,
) -> QueryResult<i64> {
    let query = bind_filters(
        diesel::sql_query(count_sql()).into_boxed::<Pg>(),
        branch_id,
        filter,
    );
    Ok(query.get_result::<CountRow>(conn)?.total)
}

pub(crate) fn page_rows(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    filter: &BoundFilters,
    limit: i64,
    offset: i64,
) -> QueryResult<Vec<DirectoryContact>> {
    let query = bind_filters(
        diesel::sql_query(page_sql()).into_boxed::<Pg>(),
        branch_id,
        filter,
    )
    .bind::<diesel::sql_types::BigInt, _>(limit)
    .bind::<diesel::sql_types::BigInt, _>(offset);
    query.load::<DirectoryContact>(conn)
}

/// `GET /api/people/directory` — the grid's source of truth.
pub async fn list_directory(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(query): Query<DirectoryFilter>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;

    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;
    // The grid is a page, the export is the whole directory: this limit never
    // applies to a download.
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let bound = query.bound();

    let total = count_rows(&mut conn, branch_id, &bound)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let rows = page_rows(&mut conn, branch_id, &bound, limit, offset)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(([("X-Total-Count", total.to_string())], Json(rows)).into_response())
}

#[cfg(test)]
#[path = "directory_tests.rs"]
mod directory_tests;
