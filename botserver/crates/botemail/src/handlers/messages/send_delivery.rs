//! Outbound delivery helpers for `/api/email/send` (#3075/#3163/#3484).
//!
//! Kept out of `send_email.rs` so the handler stays inside the 450-line limit.

use super::*;

/// Domain used to mint the `Message-ID` of an outbound message (#3075).
pub(super) fn mail_domain(from_email: &str) -> String {
    from_email
        .rsplit_once('@')
        .map(|(_, domain)| domain.trim().to_string())
        .filter(|domain| !domain.is_empty())
        .unwrap_or_else(|| "generalbots.local".to_string())
}

/// SMTP submission is occasionally transient (the mail server restarts or
/// rate-limits a burst). Retrying a bounded number of times keeps a single
/// hiccup from becoming an HTTP 500 the user has to notice and retype.
///
/// #3163 — the outcome is a classified failure, not a string: a `5xx` refusal is
/// final (retrying it hammers a server that already said no) while a `4xx`, a
/// refused connection or a timeout is what the spool waits out.
pub(super) async fn deliver_with_retry(
    mailer: &SmtpTransport,
    email: &Message,
) -> Result<(), crate::delivery::DeliveryFailure> {
    use crate::delivery::DeliveryFailure;

    let mut last = DeliveryFailure::Transient("the SMTP relay did not answer".to_string());
    for attempt in 0..3 {
        match mailer.send(email) {
            Ok(_) => return Ok(()),
            Err(error) => {
                last = DeliveryFailure::classify_lettre(&error);
                log::warn!(
                    "SMTP attempt {} failed ({}): {}",
                    attempt + 1,
                    if last.is_permanent() {
                        "permanent"
                    } else {
                        "transient"
                    },
                    last.reason()
                );
                if last.is_permanent() {
                    return Err(last);
                }
                if attempt < 2 {
                    // Stalwart closes the submission socket when a burst trips
                    // its rate limit (10 senders/60 s); a sub-second retry just
                    // burns the next slot, so back off past the window instead.
                    let delay_ms = if attempt == 0 { 2_000 } else { 8_000 };
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                }
            }
        }
    }
    Err(last)
}

/// `POST /api/email/send` — the immediate send entry point.
///
/// Identity and locale are resolved here; the delivery itself is
/// [`super::send_email::deliver_request`], which the scheduled worker
/// (#3805) calls too.
pub async fn send_email(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SendEmailRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let locale = botlib::i18n::locale_from_request(
        headers
            .get(botlib::i18n::LOCALE_HEADER)
            .and_then(|value| value.to_str().ok()),
        headers
            .get("accept-language")
            .and_then(|value| value.to_str().ok()),
    );
    let message =
        super::send_email::deliver_request(&state, user_id, &locale, &headers, request).await?;
    Ok(Json(ApiResponse {
        success: true,
        data: Some(()),
        message: Some(message),
    }))
}
