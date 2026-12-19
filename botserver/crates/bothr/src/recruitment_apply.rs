//! #4442 — anonymous application intake for one published vacancy.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use axum::extract::{Form, Path};
use axum::http::{HeaderMap, StatusCode};
use botcore::i18n::locale_from_headers;
use chrono::Utc;
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::db;
use crate::recruitment_public::{
    canonical_url, closed_page, connection, html_response, not_found, public_path, rate_limited,
    redirect, unavailable,
};
use crate::recruitment_public_html as html;
use crate::recruitment_store as store;
use crate::storage::ensure_schema_sync;

const RATE_CAPACITY: f64 = 5.0;
const RATE_REFILL_PER_SECOND: f64 = 1.0 / 60.0;

struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

static SUBMISSION_LIMITER: OnceLock<Mutex<HashMap<String, Bucket>>> = OnceLock::new();

fn allow_submission(key: &str) -> bool {
    let now = Instant::now();
    let limiter = SUBMISSION_LIMITER.get_or_init(|| Mutex::new(HashMap::new()));
    let mut buckets = match limiter.lock() {
        Ok(guard) => guard,
        Err(_) => return false,
    };
    if buckets.len() > 10_000 {
        buckets.retain(|_, bucket| {
            now.saturating_duration_since(bucket.last_refill).as_secs() < 3600
        });
    }
    let bucket = buckets.entry(key.to_string()).or_insert(Bucket {
        tokens: RATE_CAPACITY,
        last_refill: now,
    });
    let elapsed = now
        .saturating_duration_since(bucket.last_refill)
        .as_secs_f64();
    bucket.tokens = (bucket.tokens + elapsed * RATE_REFILL_PER_SECOND).min(RATE_CAPACITY);
    bucket.last_refill = now;
    if bucket.tokens < 1.0 {
        return false;
    }
    bucket.tokens -= 1.0;
    true
}

fn caller_key(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|value| value.to_str().ok())
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .unwrap_or("local")
        .to_string()
}

fn clean_request_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 100 {
        return None;
    }
    if trimmed.chars().all(|character| {
        character.is_ascii_alphanumeric() || character == '-' || character == '_'
    }) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn valid_email(email: &str) -> bool {
    !email.is_empty()
        && email.len() <= 320
        && !email.chars().any(char::is_whitespace)
        && email.split('@').count() == 2
        && email.split('@').all(|part| !part.is_empty())
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn existing_application(
    conn: &mut diesel::PgConnection,
    vacancy_id: Uuid,
    branch_id: Uuid,
    email: &str,
    request_key: &str,
) -> Result<Option<Uuid>, (StatusCode, String)> {
    let row = diesel::sql_query(
        "SELECT id FROM hr_job_applications \
         WHERE vacancy_id = $1 AND branch_id = $2 \
           AND (lower(email) = lower($3) OR ($4 <> '' AND request_key = $4)) \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(vacancy_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Text, _>(request_key)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    Ok(row.map(|item| item.id))
}

fn field_value(fields: &HashMap<String, String>, name: &str) -> String {
    fields
        .get(name)
        .map(|value| value.trim().to_string())
        .unwrap_or_default()
}

fn truncated(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

pub async fn apply_public_vacancy(
    headers: HeaderMap,
    Path((organization, vacancy)): Path<(String, String)>,
    Form(fields): Form<HashMap<String, String>>,
) -> axum::response::Response {
    let request_locale = locale_from_headers(&headers);
    let rate_key = format!(
        "{}/{}:{}",
        organization.trim(),
        vacancy.trim(),
        caller_key(&headers)
    );
    if !allow_submission(&rate_key) {
        return rate_limited(&request_locale);
    }
    if let Err(error) = ensure_schema_sync() {
        log::error!("HR careers schema sync failed: {}", error.1);
        return unavailable(&request_locale);
    }
    let mut conn = match connection() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("HR careers database unavailable: {}", error.1);
            return unavailable(&request_locale);
        }
    };
    let row = match store::get_public(&mut conn, organization.trim(), vacancy.trim()) {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(&request_locale),
        Err(error) => {
            log::error!("HR careers lookup failed: {}", error.1);
            return unavailable(&request_locale);
        }
    };
    let locale = html::locale_for(&row.public_language);
    if !store::is_live(&row, Utc::now().date_naive()) {
        return closed_page(&locale, Some(row.position.as_str()));
    }
    let path = public_path(&row, &organization, &vacancy);
    if fields
        .get("website")
        .is_some_and(|value| !value.trim().is_empty())
    {
        return redirect(format!("{path}?applied=1"));
    }
    let request_key = fields
        .get("request_key")
        .map(String::as_str)
        .and_then(clean_request_key)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let full_name = field_value(&fields, "full_name");
    let email = field_value(&fields, "email").to_lowercase();
    let phone = field_value(&fields, "phone");
    let cover_letter = field_value(&fields, "cover_letter");
    let mut errors: HashMap<String, String> = HashMap::new();
    if full_name.is_empty() {
        errors.insert(
            "full_name".to_string(),
            html::text(&locale, "hr-careers-error-name", "Enter your full name."),
        );
    } else if full_name.chars().count() > 200 {
        errors.insert(
            "full_name".to_string(),
            html::text(&locale, "hr-careers-error-long", "This field is too long."),
        );
    }
    if !valid_email(&email) {
        errors.insert(
            "email".to_string(),
            html::text(
                &locale,
                "hr-careers-error-email",
                "Enter a valid email address.",
            ),
        );
    }
    if phone.chars().count() > 50 {
        errors.insert(
            "phone".to_string(),
            html::text(
                &locale,
                "hr-careers-error-phone",
                "Enter a valid phone number.",
            ),
        );
    }
    if cover_letter.chars().count() > 4000 {
        errors.insert(
            "cover_letter".to_string(),
            html::text(
                &locale,
                "hr-careers-error-message",
                "The cover letter is too long.",
            ),
        );
    }
    if !errors.is_empty() {
        let values = HashMap::from([
            ("full_name".to_string(), truncated(&full_name, 200)),
            ("email".to_string(), truncated(&email, 320)),
            ("phone".to_string(), truncated(&phone, 50)),
            ("cover_letter".to_string(), truncated(&cover_letter, 4000)),
        ]);
        let form = html::FormState::with_input(values, errors, request_key);
        let canonical = canonical_url(&headers, &path);
        let body = html::render_vacancy_page(&row, &locale, &canonical, false, &form);
        return html_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            body,
            true,
            "no-store",
        );
    }
    let existing = match existing_application(
        &mut conn,
        row.id,
        row.branch_id,
        &email,
        &request_key,
    ) {
        Ok(existing) => existing,
        Err(error) => {
            log::error!("HR application duplicate check failed: {}", error.1);
            return unavailable(&locale);
        }
    };
    if existing.is_some() {
        return redirect(format!("{path}?applied=1"));
    }
    let slug = match row.public_slug.as_deref().map(str::trim) {
        Some(slug) if !slug.is_empty() => slug.to_string(),
        _ => return closed_page(&locale, Some(row.position.as_str())),
    };
    let public_organization = match row.public_organization.as_deref().map(str::trim) {
        Some(organization) if !organization.is_empty() => organization.to_string(),
        _ => return closed_page(&locale, Some(row.position.as_str())),
    };
    let inserted = diesel::sql_query(
        "INSERT INTO hr_job_applications \
            (id, vacancy_id, branch_id, full_name, email, phone, cover_letter, request_key, status, created_at, updated_at) \
         SELECT $1, v.id, v.branch_id, $3, $4, $5, $6, $7, 'received', NOW(), NOW() \
         FROM hr_recruitment v \
         WHERE v.id = $2 AND v.branch_id = $8 AND v.public_slug = $9 \
           AND v.public_organization = $10 AND v.published_at IS NOT NULL \
           AND v.closed_at IS NULL AND lower(v.status) = 'open' \
           AND (v.application_deadline IS NULL OR v.application_deadline >= CURRENT_DATE) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(row.id)
    .bind::<diesel::sql_types::Text, _>(&full_name)
    .bind::<diesel::sql_types::Text, _>(&email)
    .bind::<diesel::sql_types::Text, _>(&phone)
    .bind::<diesel::sql_types::Text, _>(&cover_letter)
    .bind::<diesel::sql_types::Text, _>(&request_key)
    .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
    .bind::<diesel::sql_types::Text, _>(&slug)
    .bind::<diesel::sql_types::Text, _>(&public_organization)
    .execute(&mut conn)
    .map_err(db::map_diesel_err);
    match inserted {
        Ok(1) => {
            log::info!("HR public application recorded for vacancy {}", row.id);
            redirect(format!("{path}?applied=1"))
        }
        Ok(_) => match existing_application(
            &mut conn,
            row.id,
            row.branch_id,
            &email,
            &request_key,
        ) {
            Ok(Some(_)) => redirect(format!("{path}?applied=1")),
            Ok(None) => closed_page(&locale, Some(row.position.as_str())),
            Err(error) => {
                log::error!("HR application retry lookup failed: {}", error.1);
                unavailable(&locale)
            }
        },
        Err(error) => {
            log::error!("HR public application insert failed: {}", error.1);
            unavailable(&locale)
        }
    }
}
