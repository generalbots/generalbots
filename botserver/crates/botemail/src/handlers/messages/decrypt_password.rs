use super::*;

pub(crate) fn decrypt_password(encrypted: &str) -> Result<String, String> {
    crate::secret_box::open(encrypted)
}

#[cfg(feature = "mail")]
pub(crate) fn parse_from_field(from: &str) -> (String, String) {
    if let Some(start) = from.find('<') {
        if let Some(end) = from.find('>') {
            let name = from[..start].trim().trim_matches('"').to_string();
            let email = from[start + 1..end].to_string();
            return (name, email);
        }
    }
    (String::new(), from.to_string())
}
#[cfg(feature = "mail")]
pub(crate) fn format_email_time(date_str: &str) -> String {
    if date_str.is_empty() {
        return "Unknown".to_string();
    }
    date_str
        .split_whitespace()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ")
}
/// Decodes a mail body, logging the parse error before falling back to an
/// empty body so a decoding failure is visible in the server log (#2543).
#[cfg(feature = "mail")]
pub(crate) fn body_or_empty(
    body: std::result::Result<String, mailparse::MailParseError>,
) -> String {
    body.unwrap_or_else(|e| {
        log::warn!("Failed to decode mail body: {e}");
        String::new()
    })
}

pub async fn save_draft(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SaveDraftRequest>,
) -> Result<Json<SaveDraftResponse>, EmailError> {
    let account_uuid = Uuid::parse_str(&request.account_id)
        .map_err(|_| EmailError("Invalid account ID".to_string()))?;

    let Ok(user_id) = extract_user_from_session(&headers) else {
        return Err(EmailError("Authentication required".to_string()));
    };

    // The composer posts `body_html`; older callers post `body`. Accept both
    // and keep one canonical body so Save Draft never answers 422 for the
    // field name the UI actually sends.
    let body = request.body_combined();
    let subject = request.subject.unwrap_or_default();
    let to = request.to;
    let cc = request.cc;
    let bcc = request.bcc;
    let attachments = request
        .attachments
        .unwrap_or_else(|| serde_json::json!([]));
    // A draft that is saved again updates its own row. Generating a new id on
    // every Ctrl+S filled the Drafts folder with identical copies.
    let requested_id = match request.draft_id.as_deref() {
        Some(raw) => Some(
            Uuid::parse_str(raw).map_err(|_| EmailError("Invalid draft ID".to_string()))?,
        ),
        None => None,
    };
    let draft_id = requested_id.unwrap_or_else(Uuid::new_v4);

    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();
    tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

        if requested_id.is_some() {
            let affected = diesel::sql_query(
                "UPDATE email_drafts SET \
                 to_address = $2, cc_address = $3, bcc_address = $4, subject = $5, \
                 body = $6, attachments = $7, updated_at = NOW() \
                 WHERE id = $1 AND user_id = $8 AND account_id = $9",
            )
            .bind::<diesel::sql_types::Uuid, _>(draft_id)
            .bind::<diesel::sql_types::Text, _>(&to)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(cc.as_deref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(bcc.as_deref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(subject.as_str()))
            .bind::<diesel::sql_types::Text, _>(&body)
            .bind::<diesel::sql_types::Jsonb, _>(&attachments)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Uuid, _>(account_uuid)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to update draft: {e}"))?;

            if affected == 0 {
                return Err("Draft not found or access denied".to_string());
            }
            return Ok::<_, String>(());
        }

        let (branch_id, _) = crate::models::workspace_ids(&mut db_conn, &default_bot)?;
        diesel::sql_query(
            "INSERT INTO email_drafts \
             (id, user_id, account_id, to_address, cc_address, bcc_address, subject, body, attachments, branch_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind::<diesel::sql_types::Uuid, _>(draft_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Uuid, _>(account_uuid)
        .bind::<diesel::sql_types::Text, _>(&to)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(cc.as_deref())
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(bcc.as_deref())
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(subject.as_str()))
        .bind::<diesel::sql_types::Text, _>(&body)
        .bind::<diesel::sql_types::Jsonb, _>(&attachments)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .execute(&mut db_conn)
        .map_err(|e| format!("Failed to save draft: {e}"))?;

        Ok::<_, String>(())
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    Ok(Json(SaveDraftResponse {
        success: true,
        draft_id: Some(draft_id.to_string()),
        message: "Draft saved successfully".to_string(),
    }))
}
