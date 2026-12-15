use chrono::DateTime;
use diesel::pg::PgConnection;
use diesel::result::QueryResult;
use diesel::sql_types::{Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};

use super::statement_history::{
    localized_error, statement_account, statement_history, StatementPeriod, StoredHistory,
    NO_ACCOUNT, NO_HISTORY,
};
use super::*;

pub(super) fn default_statement_format() -> String {
    "txt".to_string()
}

#[derive(diesel::QueryableByName)]
struct StatementRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    period: String,
    #[diesel(sql_type = Text)]
    account_label: String,
    #[diesel(sql_type = Numeric)]
    opening: Decimal,
    #[diesel(sql_type = Numeric)]
    closing: Decimal,
    #[diesel(sql_type = Timestamptz)]
    generated_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    account_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    currency: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    period_start: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    period_end: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    source_reference: Option<String>,
}

const SELECT_STATEMENT: &str = "SELECT s.id, s.period, s.account_label, s.opening, s.closing,
    s.generated_at, h.account_id, h.currency, h.period_start, h.period_end, h.source_reference
    FROM banking_statements s
    LEFT JOIN banking_statement_sources src ON src.statement_id = s.id
    LEFT JOIN banking_statement_history h ON h.id = src.history_id AND h.branch_id = s.branch_id";

impl From<StatementRow> for Statement {
    fn from(row: StatementRow) -> Self {
        let kind = if row.account_id.is_some() {
            StatementKind::Reconciled
        } else {
            StatementKind::LegacySnapshot
        };
        Self {
            id: row.id,
            period: row.period,
            account_label: row.account_label,
            opening: decimal_to_string(row.opening),
            closing: decimal_to_string(row.closing),
            generated_at: row.generated_at,
            format: default_statement_format(),
            kind,
            account_id: row.account_id,
            currency: row.currency,
            period_start: row.period_start,
            period_end: row.period_end,
            source_reference: row.source_reference,
        }
    }
}

impl StatementKind {
    fn translation_key(self) -> &'static str {
        match self {
            Self::Reconciled => "banking-statement-reconciled",
            Self::LegacySnapshot => "banking-statement-legacy-snapshot",
        }
    }
}

pub(super) fn load_statement(conn: &mut PgConnection, branch: Uuid, id: Uuid) -> QueryResult<Option<Statement>> {
    diesel::sql_query(format!("{SELECT_STATEMENT} WHERE s.branch_id = $1 AND s.id = $2"))
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(id)
        .get_result::<StatementRow>(conn)
        .optional()
        .map(|row| row.map(Statement::from))
}

pub async fn download_statement(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<(HeaderMap, String), (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    crate::storage::ensure_schema_sync()?;
    let mut conn = db::pool()?.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}"))
    })?;
    let statement = load_statement(&mut conn, branch, id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| localized_error(
            &headers,
            (StatusCode::NOT_FOUND, "banking-statement-not-found"),
        ))?;

    let locale = botcore::i18n::locale_from_headers(&headers);
    let body = statement_text(&statement, |key| botcore::i18n::translate(&locale, key, &[]));
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    if let Ok(disposition) = axum::http::HeaderValue::from_str(&format!(
        "attachment; filename=\"statement-{id}.txt\""
    )) {
        headers.insert(axum::http::header::CONTENT_DISPOSITION, disposition);
    }
    Ok((headers, body))
}

pub(super) fn statement_text(statement: &Statement, t: impl Fn(&str) -> String) -> String {
    let amount = |value: &str| match &statement.currency {
        Some(currency) => format!("{value} {currency}"),
        None => value.to_owned(),
    };
    let mut rows = vec![
        t("banking-statement-title"),
        format!("{}: {}", t("banking-statement-type"), t(statement.kind.translation_key())),
        format!("{}: {}", t("banking-statement-account"), statement.account_label.replace(['\r', '\n'], " ")),
        format!("{}: {}", t("banking-statement-period"), statement.period),
        format!("{}: {}", t("banking-statement-opening"), amount(&statement.opening)),
        format!("{}: {}", t("banking-statement-closing"), amount(&statement.closing)),
        format!("{}: {}", t("banking-statement-generated"), statement.generated_at.to_rfc3339()),
    ];
    if let (Some(start), Some(end), Some(reference)) = (
        statement.period_start, statement.period_end, &statement.source_reference,
    ) {
        rows.push(format!("{}: {}", t("banking-statement-start"), start.to_rfc3339()));
        rows.push(format!("{}: {}", t("banking-statement-end"), end.to_rfc3339()));
        rows.push(format!("{}: {reference}", t("banking-statement-source")));
    }
    rows.push(String::new());
    rows.join("\n")
}

pub async fn list_statements(headers: HeaderMap) -> Result<Json<Vec<Statement>>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    crate::storage::ensure_schema_sync()?;
    let mut conn = db::pool()?.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}"))
    })?;
    let rows = diesel::sql_query(format!(
        "{SELECT_STATEMENT} WHERE s.branch_id = $1 ORDER BY s.generated_at DESC, s.id LIMIT 500"
    ))
    .bind::<SqlUuid, _>(branch)
    .load::<StatementRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    ok(rows.into_iter().map(Statement::from).collect())
}

pub async fn create_statement(
    headers: HeaderMap,
    Json(req): Json<NewStatement>,
) -> Result<Json<Statement>, (StatusCode, String)> {
    let month = StatementPeriod::closed(&req.period, Utc::now())
        .map_err(|error| localized_error(&headers, error))?;
    if !matches!(req.format.trim().to_ascii_lowercase().as_str(), "txt" | "text") {
        return Err(localized_error(
            &headers,
            (StatusCode::UNPROCESSABLE_ENTITY, "banking-statement-format-text"),
        ));
    }
    let branch = resolve_branch(&headers)?;
    crate::storage::ensure_schema_sync()?;
    let mut conn = db::pool()?.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}"))
    })?;
    create_from_history(&mut conn, branch, &req, &month)
        .map_err(|error| match error {
            CreateError::AccountMissing => localized_error(&headers, NO_ACCOUNT),
            CreateError::HistoryMissing => localized_error(&headers, NO_HISTORY),
            CreateError::Storage(error) => db::map_diesel_err(error),
        })
        .and_then(ok)
}

#[derive(Debug)]
pub(super) enum CreateError {
    AccountMissing,
    HistoryMissing,
    Storage(diesel::result::Error),
}

impl From<diesel::result::Error> for CreateError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Storage(error)
    }
}

pub(super) fn create_from_history(
    conn: &mut PgConnection,
    branch: Uuid,
    request: &NewStatement,
    month: &StatementPeriod,
) -> Result<Statement, CreateError> {
    conn.transaction(|conn| {
        let account = statement_account(conn, branch, request.account_id)?
            .ok_or(CreateError::AccountMissing)?;
        let history = statement_history(conn, branch, request.account_id, month)?
            .ok_or(CreateError::HistoryMissing)?;
        let statement = insert_statement(conn, branch, &account.label(), &request.period, &history)?;
        Ok(statement)
    })
}
fn insert_statement(
    conn: &mut PgConnection,
    branch: Uuid,
    account_label: &str,
    period: &str,
    history: &StoredHistory,
) -> QueryResult<Statement> {
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO banking_statements
           (id, branch_id, account_label, period, opening, closing, format)
         VALUES ($1, $2, $3, $4, $5, $6, 'txt')",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(account_label)
    .bind::<Text, _>(period)
    .bind::<Numeric, _>(history.opening)
    .bind::<Numeric, _>(history.closing)
    .execute(conn)?;
    diesel::sql_query(
        "INSERT INTO banking_statement_sources (statement_id, history_id) VALUES ($1, $2)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(history.id)
    .execute(conn)?;
    load_statement(conn, branch, id)?.ok_or(diesel::result::Error::NotFound)
}
