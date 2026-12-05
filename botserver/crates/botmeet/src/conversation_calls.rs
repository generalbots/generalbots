//! Screen-share operations for meet group conversations.
//!
//! Call lifecycle, joining and recording now live in [`crate::call_room`]
//! (#3151); this module keeps the screen-share rows the messaging UI toggles
//! while a call is in progress.

use anyhow::Result;
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversations::{ScreenShareRequest, ScreenShareResponse, SuccessResponse};

use crate::conversation_store::DbPool;

pub async fn start_screen_share(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &ScreenShareRequest,
    user_id: Uuid,
) -> Result<ScreenShareResponse> {
    let mut conn = pool.get()?;
    let share_id = Uuid::new_v4();
    let user_id = if user_id == Uuid::nil() {
        Uuid::new_v4()
    } else {
        user_id
    };
    let now = Utc::now();
    let quality = req.quality.clone().unwrap_or_else(|| "high".to_string());
    let audio_included = req.audio_included.unwrap_or(false);

    sql_query(
        "INSERT INTO meet_conversation_screen_shares (id, conversation_id, user_id, status, quality, audio_included, started_at)
         VALUES ($1, $2, $3, 'active', $4, $5, $6)",
    )
    .bind::<DieselUuid, _>(share_id)
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(&quality)
    .bind::<Bool, _>(audio_included)
    .bind::<Timestamptz, _>(now)
    .execute(&mut conn)?;

    Ok(ScreenShareResponse {
        id: share_id,
        user_id,
        conversation_id,
        status: "active".to_string(),
        quality,
        audio_included,
        started_at: now,
    })
}

pub async fn stop_screen_share(pool: &DbPool, conversation_id: Uuid) -> Result<SuccessResponse> {
    let mut conn = pool.get()?;
    sql_query(
        "UPDATE meet_conversation_screen_shares SET status = 'stopped', ended_at = NOW()
         WHERE conversation_id = $1 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)?;
    Ok(SuccessResponse {
        success: true,
        message: Some("Screen sharing stopped".to_string()),
    })
}
