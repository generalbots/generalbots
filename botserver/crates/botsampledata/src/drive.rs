//! Drive object seeding for the fiscal test scenarios (issues #722/#723/#724).
//!
//! Writes real OtterIO objects into the default bot's bucket so the chat/API
//! flows can discover them exactly like a production user's Drive:
//!
//!   * `faturas/`  — invoice folder used by the guided upload flow (#723)
//!   * `financeiro/` — cash-flow CSV files used by the banking import (#724)
//!
//! All inserts are guarded by `object_exists`, so re-running is safe.

use botlib::traits::DriveRepository;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::Text;
use crate::photos::{object_key, user_bucket, PHOTO_FIXTURES};
use crate::sample::{SAMPLE_BOT_ID, SAMPLE_BRANCH_ID, SAMPLE_ORG_ID, SAMPLE_USER_ID};
/// Name, branch slug and org slug of the default bot.
///
/// The slugs are not optional decoration: the org decides whether the files
/// land in the bot's own `{bot}.gbai` bucket or in the shared `{slug}.gborg`
/// workspace, and the branch names the `{branch}.gbai/` workspace inside that
/// bucket — so neither can be built from the bot name alone.
/// Bot name with its branch and org slugs.
type DefaultBotSlugs = (String, Option<String>, Option<String>);

fn resolve_default_bot(conn: &mut diesel::PgConnection) -> Result<Option<DefaultBotSlugs>, String> {
    #[derive(diesel::QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
        branch_slug: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
        org_slug: Option<String>,
    }
    let row: Option<BotRow> = sql_query(
        "SELECT b.name, br.slug AS branch_slug, o.slug AS org_slug
         FROM bots b
         LEFT JOIN branches br ON br.id = b.branch_id
         LEFT JOIN organizations o ON o.org_id = b.org_id
         WHERE b.is_default_for_branch = true
         ORDER BY b.created_at ASC LIMIT 1",
    )
    .get_result(conn)
    .ok();

    Ok(row.map(|r| (r.name, r.branch_slug, r.org_slug)))
}

/// Default prompt for the sample bot (#4538). Kept short: the detailed
/// procedures live in Agent Skills, not in the always-on system prompt.
pub(super) const SAMPLE_PROMPT_MD: &str = r#"# General Bots sample workspace assistant

You are the assistant for the Sample organization workspace. Help people use
Drive, Docs, XRM, Campaigns, Tasks and the other apps in the suite.

## Rules

- Always answer in the user's language. If the user writes in Portuguese, answer in Portuguese.
- When a request matches an installed skill, read that skill with `skills.find` before applying it.
- Use only facts present in the conversation, Drive files or app records; never invent numbers, names or citations.
- Ask for confirmation before sending messages, deleting data or changing shared records.
- Keep answers concise; show the source file or record when you use one.
"#;


/// Drive location of the sample chat attachment and its owner marker.
pub(super) fn sample_chat_attachment_locations() -> (String, String, String) {
    let location = botbasic_core::utils::resolve_bot_drive_location(
        "sample",
        Some("sample"),
        Some("sample"),
    );
    let (name, _, _) = crate::db::seed_chat::chat_fixture_attachment();
    (
        location.bucket.clone(),
        location.key_for(&format!("inbox/{name}")),
        location.key_for(&format!("inbox/.owners/{name}")),
    )
}

/// Server-authenticated owner marker matching the Chat attachment preview route.
pub(super) fn sample_chat_attachment_owner_marker() -> Result<String, String> {
    let (name, _, _) = crate::db::seed_chat::chat_fixture_attachment();
    let master_key = botsecurity_crypto::encryption::load_master_encryption_key();
    let key = botsecurity_crypto::encryption::derive_scope_key(
        &master_key,
        "attachment-owner",
        &SAMPLE_BOT_ID,
    );
    botsecurity_crypto::encryption::encrypt_field(
        &format!("{SAMPLE_USER_ID}:{name}"),
        &key,
    )
    .map_err(|error| format!("sample chat attachment owner marker: {error}"))
}

async fn seed_sample_chat_attachment(
    pool: &botcore::shared::utils::DbPool,
    drive: &dyn DriveRepository,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let mut conn = pool.get().map_err(|e| format!("Pool error: {e}"))?;
    let count: i64 = sql_query("SELECT count(*) AS n FROM bots WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(crate::sample::SAMPLE_BOT_ID)
        .get_result::<CountRow>(&mut conn)
        .map_err(|e| format!("probe sample bot: {e}"))?
        .n;
    drop(conn);
    if count == 0 {
        return Ok(());
    }
    let (name, mime, bytes) = crate::db::seed_chat::chat_fixture_attachment();
    let (bucket, file_key, owner_key) = sample_chat_attachment_locations();
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|error| format!("create bucket {bucket}: {error}"))?;
    if !drive.object_exists(&bucket, &file_key).await.unwrap_or(false) {
        drive
            .put_object(&bucket, &file_key, bytes, Some(mime.as_str()))
            .await
            .map_err(|error| format!("seed sample chat attachment {name}: {error}"))?;
    }
    if !drive.object_exists(&bucket, &owner_key).await.unwrap_or(false) {
        let marker = sample_chat_attachment_owner_marker()?;
        drive
            .put_object(
                &bucket,
                &owner_key,
                marker.into_bytes(),
                Some("text/plain; charset=utf-8"),
            )
            .await
            .map_err(|error| format!("seed sample chat attachment owner {name}: {error}"))?;
    }
    Ok(())
}

/// Drive location of the sample bot's PROMPT.md, resolved with the same
/// org/branch rules every bot uses (`sample.gborg/sample.gbai/sample.gbot/PROMPT.md`).
pub(super) fn sample_prompt_location() -> (String, String) {
    let location = botbasic_core::utils::resolve_bot_drive_location(
        "sample",
        Some("sample"),
        Some("sample"),
    );
    (
        location.bucket,
        format!("{}sample.gbot/PROMPT.md", location.bot_prefix),
    )
}

async fn seed_sample_prompt(
    pool: &botcore::shared::utils::DbPool,
    drive: &dyn DriveRepository,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let mut conn = pool.get().map_err(|e| format!("Pool error: {e}"))?;
    let count: i64 = sql_query("SELECT count(*) AS n FROM bots WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(crate::sample::SAMPLE_BOT_ID)
        .get_result::<CountRow>(&mut conn)
        .map_err(|e| format!("probe sample bot: {e}"))?
        .n;
    drop(conn);
    if count == 0 {
        return Ok(());
    }

    let (bucket, key) = sample_prompt_location();
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|e| format!("create bucket {bucket}: {e}"))?;
    if !drive
        .object_exists(&bucket, &key)
        .await
        .unwrap_or(false)
    {
        drive
            .put_object(
                &bucket,
                &key,
                SAMPLE_PROMPT_MD.as_bytes().to_vec(),
                Some("text/markdown"),
            )
            .await
            .map_err(|e| format!("seed sample prompt: {e}"))?;
    }
    Ok(())
}

/// Builds a cash-flow CSV with entries for the given month (so diagnosis
/// filters by the current month prefix correctly). Uses the real-world
/// Brazilian column names (data/historico/valor/tipo) that the import
/// parsers accept.
fn build_cashflow_csv(year: u32, month_idx: u32) -> String {
    let last_day = if month_idx == 2 { 28 } else { 30 };
    let d = |day: u32| format!("{year:04}-{month_idx:02}-{day:02}");
    format!(
        "data,historico,valor,tipo\n\
         {},\"Client contract\",5000.00,receita\n\
         {},\"Consulting hours\",2500.00,receita\n\
         {},\"Cloud subscription\",-1200.00,despesa\n\
         {},\"Office rent\",-1800.00,despesa\n\
         {},\"Telecom\",-{last_day}.00,despesa\n\
         {},\"Marketing\",-600.00,despesa\n",
        d(2),
        d(5),
        d(8),
        d(12),
        d(15),
        d(20),
    )
}

/// Seeds the invoice folder and cash-flow spreadsheets of the default bot.
pub async fn seed_drive_objects(
    pool: &botcore::shared::utils::DbPool,
    drive: &dyn DriveRepository,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("Pool error: {e}"))?;
    let (bot_name, branch_slug, org_slug) =
        resolve_default_bot(&mut conn)?.ok_or("No default bot found")?;
    drop(conn);

    // Resolved rather than formatted: for an org-hosted bot this is the org
    // workspace bucket plus the bot's key prefix inside its branch workspace.
    let location = botbasic_core::utils::resolve_bot_drive_location(
        &bot_name,
        branch_slug.as_deref(),
        org_slug.as_deref(),
    );
    let prefix = location.drive_prefix();
    let bucket = location.bucket;

    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|e| format!("create bucket {bucket}: {e}"))?;

    let now = chrono::Utc::now();
    let current_month = now.format("%Y-%m").to_string();
    let prev = now
        .checked_sub_months(chrono::Months::new(1))
        .unwrap_or(now);
    let prev_month = prev.format("%Y-%m").to_string();
    let year = now.format("%Y").to_string().parse::<u32>().unwrap_or(2026);
    let month_idx = now.format("%m").to_string().parse::<u32>().unwrap_or(8);
    let prev_year = prev.format("%Y").to_string().parse::<u32>().unwrap_or(2026);
    let prev_month_idx = prev.format("%m").to_string().parse::<u32>().unwrap_or(7);

    let faturas_marker = format!("{prefix}faturas/.keep");
    if !drive
        .object_exists(&bucket, &faturas_marker)
        .await
        .unwrap_or(false)
    {
        drive
            .put_object(&bucket, &faturas_marker, Vec::new(), Some("text/plain"))
            .await
            .map_err(|e| format!("create faturas folder: {e}"))?;
    }

    let invoice_key = format!("{prefix}faturas/telefonia-{current_month}.pdf");
    if !drive
        .object_exists(&bucket, &invoice_key)
        .await
        .unwrap_or(false)
    {
        drive
            .put_object(
                &bucket,
                &invoice_key,
                format!("%PDF-1.4 sample invoice {current_month}").into_bytes(),
                Some("application/pdf"),
            )
            .await
            .map_err(|e| format!("seed invoice: {e}"))?;
    }

    let financeiro_marker = format!("{prefix}financeiro/.keep");
    if !drive
        .object_exists(&bucket, &financeiro_marker)
        .await
        .unwrap_or(false)
    {
        drive
            .put_object(&bucket, &financeiro_marker, Vec::new(), Some("text/plain"))
            .await
            .map_err(|e| format!("create financeiro folder: {e}"))?;
    }

    let finance_key = format!("{prefix}financeiro/fluxo-caixa-{current_month}.csv");
    if !drive
        .object_exists(&bucket, &finance_key)
        .await
        .unwrap_or(false)
    {
        drive
            .put_object(
                &bucket,
                &finance_key,
                build_cashflow_csv(year, month_idx).into_bytes(),
                Some("text/csv"),
            )
            .await
            .map_err(|e| format!("seed current cashflow: {e}"))?;
    }

    let prev_key = format!("{prefix}financeiro/fluxo-caixa-{prev_month}.csv");
    if !drive
        .object_exists(&bucket, &prev_key)
        .await
        .unwrap_or(false)
    {
        drive
            .put_object(
                &bucket,
                &prev_key,
                build_cashflow_csv(prev_year, prev_month_idx).into_bytes(),
                Some("text/csv"),
            )
            .await
            .map_err(|e| format!("seed previous cashflow: {e}"))?;
    }

    seed_sample_prompt(pool, drive).await?;
    seed_sample_chat_attachment(pool, drive).await?;
    let meet_scope = crate::fixtures::FixtureScope {
        org_id: SAMPLE_ORG_ID,
        branch_id: SAMPLE_BRANCH_ID,
        bot_id: SAMPLE_BOT_ID,
        user_id: SAMPLE_USER_ID,
    };
    crate::fixtures::meet::seed_ready_media_object(&meet_scope, drive).await?;

    Ok(())
}

/// Seeds the real user-scoped Drive objects consumed by the Photos MVP.
///
/// The companion metadata rows are created by the DB sample seed.  Both sides
/// use the same stable `/photos/...` paths, and object existence guards make a
/// second boot a no-op.
pub async fn seed_photo_objects(drive: &dyn DriveRepository) -> Result<(), String> {
    let bucket = user_bucket(SAMPLE_USER_ID);
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|e| format!("create Photos fixture bucket {bucket}: {e}"))?;

    for photo in PHOTO_FIXTURES {
        let key = object_key(SAMPLE_USER_ID, photo.path);
        if drive.object_exists(&bucket, &key).await.unwrap_or(false) {
            continue;
        }
        drive
            .put_object(&bucket, &key, photo.bytes.to_vec(), Some(photo.mime))
            .await
            .map_err(|e| format!("seed Photos fixture {}: {e}", photo.name))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "drive_tests.rs"]
mod drive_tests;
