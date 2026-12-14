//! Category list in the Mail navigation pane (#3482).
//!
//! Every category renders its text and a message count; the colour is only a
//! marker. Clicking one filters the list by that category without moving any
//! message. With no category defined the pane says so in the catalogue's
//! words instead of showing invented examples.

use axum::response::IntoResponse;

use super::*;

#[derive(diesel::QueryableByName)]
struct CategoryRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    color: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

pub async fn list_labels_htmx(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return axum::response::Html(
                r#"<p class="nav-hint" role="status"><span data-i18n="mail-thread-signin-required">Sign in to change this conversation</span></p>"#
                    .to_string(),
            )
        }
    };

    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        diesel::sql_query(
            "SELECT l.id, l.name, COALESCE(l.color, '') AS color, COUNT(a.id) AS count \
             FROM email_labels l \
             LEFT JOIN email_label_assignments a ON a.label_id = l.id \
             WHERE l.user_id = $1 \
             GROUP BY l.id, l.name, l.color \
             ORDER BY LOWER(l.name) ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<CategoryRow>(&mut conn)
        .map_err(|e| format!("Failed to load categories: {e}"))
    })
    .await;

    let categories = match loaded {
        Ok(Ok(rows)) => rows,
        Ok(Err(error)) => {
            log::warn!("Category list query failed: {error}");
            return axum::response::Html(
                r#"<p class="nav-hint" role="status"><span data-i18n="mail-list-error-title">Unable to load emails</span></p>"#
                    .to_string(),
            );
        }
        Err(error) => {
            log::warn!("Category list task failed: {error}");
            return axum::response::Html(
                r#"<p class="nav-hint" role="status"><span data-i18n="mail-list-error-title">Unable to load emails</span></p>"#
                    .to_string(),
            );
        }
    };

    if categories.is_empty() {
        return axum::response::Html(
            r#"<p class="nav-hint" data-i18n="mail-categories-empty">No categories yet. Create one to group mail without moving it.</p>"#
                .to_string(),
        );
    }

    let mut html = String::new();
    use std::fmt::Write;
    for category in categories {
        let name = botsecurity_core::validation::sanitize_html(&category.name);
        let query = encode_query(&category.name);
        let color = safe_color(&category.color);
        if let Err(e) = write!(
            html,
            r##"<button type="button" class="label-item" data-label-id="{}" data-label-name="{name}" hx-get="/api/ui/email/list?folder=inbox&label={query}" hx-target="#mail-list" hx-swap="innerHTML"><span class="label-dot" style="background:{color};" aria-hidden="true"></span><span class="label-text">{name}</span><span class="label-count">{}</span></button>"##,
            category.id, category.count,
        ) {
            log::warn!("Failed to render a category row: {e}");
        }
    }
    axum::response::Html(html)
}

/// Query-safe category value for the filter link.
fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                use std::fmt::Write;
                if let Err(e) = write!(out, "%{byte:02X}") {
                    log::warn!("Failed to encode a category name: {e}");
                }
            }
        }
    }
    out
}

/// Only a `#rgb`/`#rrggbb` catalogue value is used as a colour; anything else
/// falls back to the identity accent, so a stored value cannot inject CSS.
fn safe_color(raw: &str) -> &str {
    let candidate = raw.trim();
    let is_hex = (candidate.len() == 4 || candidate.len() == 7)
        && candidate.starts_with('#')
        && candidate[1..].chars().all(|c| c.is_ascii_hexdigit());
    if is_hex {
        candidate
    } else {
        "var(--id-accent)"
    }
}

#[cfg(test)]
mod tests {
    use super::safe_color;

    #[test]
    fn a_catalogue_colour_is_used_only_when_it_is_a_hex_value() {
        assert_eq!(safe_color("#3b82f6"), "#3b82f6");
        assert_eq!(safe_color("#abc"), "#abc");
        assert_eq!(safe_color("red; background:url(x)"), "var(--id-accent)");
        assert_eq!(safe_color(""), "var(--id-accent)");
    }
}
