//! Private Mail drafts. Bind both the account and the active branch on every operation.
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState};
use crate::schema::{email_drafts as drafts, user_email_accounts as accounts};

#[derive(Deserialize)]
pub struct DraftRequest {
    account_id: Uuid,
    to: String,
    cc: Option<String>,
    bcc: Option<String>,
    subject: Option<String>,
    body_html: Option<String>,
    body_text: Option<String>,
    draft_id: Option<Uuid>,
    attachments: Option<Vec<Value>>,
    updated_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
pub struct DraftQuery {
    account_id: Uuid,
    draft_id: Option<Uuid>,
}

#[derive(Serialize, Queryable)]
pub struct DraftResponse {
    id: Uuid,
    updated_at: DateTime<Utc>,
}

type ResultJson<T> = Result<Json<T>, StatusCode>;

async fn with_account<T, F>(
    state: Arc<AppState>,
    headers: HeaderMap,
    account: Uuid,
    operation: F,
) -> ResultJson<T>
where
    T: Send + 'static,
    F: FnOnce(&mut PgConnection, Uuid, Uuid) -> Result<T, StatusCode> + Send + 'static,
{
    let user = extract_user_from_session(&headers).map_err(|_| StatusCode::UNAUTHORIZED)?;
    if user.is_nil() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    tokio::task::spawn_blocking(move || {
        let mut db = state
            .pool
            .get()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        // Marketing contacts do not establish membership in a mail tenant.
        let branch = botsecurity_core::scope::branch_from_claim(&headers)
            .or_else(|| {
                let email = botsecurity_core::scope::email_from_session(&headers)
                    .or_else(|| botsecurity_core::scope::email_from_jwt(&headers))?;
                botsecurity_core::tenant::branch_from_user_binding(&mut db, &email)
            })
            .filter(|id| !id.is_nil())
            .ok_or(StatusCode::FORBIDDEN)?;
        accounts::table
            .filter(accounts::id.eq(account))
            .filter(accounts::user_id.eq(user))
            .filter(accounts::is_active.eq(true))
            .select(accounts::id)
            .first::<Uuid>(&mut db)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;
        operation(&mut db, user, branch).map(Json)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

pub async fn read_drafts(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(req): Query<DraftQuery>,
) -> ResultJson<Value> {
    with_account(state, headers, req.account_id, move |db, user, branch| {
        let owned = drafts::table
            .filter(drafts::user_id.eq(user))
            .filter(drafts::account_id.eq(req.account_id))
            .filter(drafts::branch_id.eq(branch));
        if let Some(id) = req.draft_id {
            let (to, cc, bcc, subject, body, attachments, updated_at) = owned
                .filter(drafts::id.eq(id))
                .select((
                    drafts::to_address,
                    drafts::cc_address,
                    drafts::bcc_address,
                    drafts::subject,
                    drafts::body,
                    drafts::attachments,
                    drafts::updated_at,
                ))
                .first::<(
                    String,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Value,
                    DateTime<Utc>,
                )>(db)
                .optional()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .ok_or(StatusCode::NOT_FOUND)?;
            return Ok(
                json!({"id": id, "to": to, "cc": cc, "bcc": bcc, "subject": subject,
                "body_html": body, "attachments": attachments, "updated_at": updated_at}),
            );
        }
        let list = owned
            .select((
                drafts::id,
                drafts::subject,
                drafts::to_address,
                drafts::updated_at,
            ))
            .order(drafts::updated_at.desc())
            .load::<(Uuid, Option<String>, String, DateTime<Utc>)>(db)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(Value::Array(list.into_iter().map(|(id, subject, to, updated_at)| {
            json!({"id": id, "subject": subject, "to": to, "updated_at": updated_at})
        }).collect()))
    })
    .await
}

pub async fn upsert_draft(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<DraftRequest>,
) -> ResultJson<DraftResponse> {
    with_account(state, headers, req.account_id, move |db, user, branch| {
        // Store one canonical rich body. Appending plain text duplicates it on reopen.
        let body = req.body_html.or(req.body_text).unwrap_or_default();
        let attachments = req.attachments.map(Value::Array);
        let changes = (
            drafts::to_address.eq(req.to),
            drafts::cc_address.eq(req.cc),
            drafts::bcc_address.eq(req.bcc),
            drafts::subject.eq(req.subject),
            drafts::body.eq(body),
        );
        let result = if let Some(id) = req.draft_id {
            let mut update = diesel::update(
                drafts::table
                    .filter(drafts::id.eq(id))
                    .filter(drafts::user_id.eq(user))
                    .filter(drafts::account_id.eq(req.account_id))
                    .filter(drafts::branch_id.eq(branch)),
            )
            .set((
                changes,
                attachments.map(|a| drafts::attachments.eq(a)),
                drafts::updated_at.eq(Utc::now()),
            ))
            .into_boxed::<diesel::pg::Pg>();
            if let Some(version) = req.updated_at {
                update = update.filter(drafts::updated_at.eq(version));
            }
            update
                .returning((drafts::id, drafts::updated_at))
                .get_result::<DraftResponse>(db)
        } else {
            diesel::insert_into(drafts::table)
                .values((
                    drafts::id.eq(Uuid::new_v4()),
                    drafts::user_id.eq(user),
                    drafts::account_id.eq(req.account_id),
                    drafts::branch_id.eq(branch),
                    drafts::attachments.eq(attachments.unwrap_or_else(|| json!([]))),
                    changes,
                ))
                .returning((drafts::id, drafts::updated_at))
                .get_result::<DraftResponse>(db)
        };
        result.map_err(|e| match e {
            diesel::result::Error::NotFound => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_draft_request_defaults() {
        let req: DraftRequest = serde_json::from_value(json!({
            "account_id": Uuid::new_v4(), "to": ""
        }))
        .expect("partial draft");
        assert!(req.cc.is_none());
        assert!(req.draft_id.is_none());
    }

    #[test]
    fn test_body_combined_html_only() {
        let req: DraftRequest = serde_json::from_value(json!({
            "account_id": Uuid::new_v4(), "to": "", "body_html": "<p>Hello</p>",
            "body_text": "Hello"
        }))
        .expect("rich draft");
        assert_eq!(
            req.body_html.or(req.body_text).as_deref(),
            Some("<p>Hello</p>")
        );
    }
}
