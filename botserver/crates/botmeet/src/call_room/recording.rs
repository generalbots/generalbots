//! Recording and transcript references for room calls (#3151).
//!
//! Recording is only ever reported when a recorder backend is configured
//! (`MEET_RECORDER_URL`, provided by Vault). With no recorder the call answers
//! the typed `not_configured` instead of flipping a flag that implied audio was
//! being captured. Consent is explicit and stored with the row; a transcript is
//! only a reference to the artifact a pipeline fills — this module never
//! fabricates transcript text.

use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

use super::store::{internal, RecordingRow};
use super::types::CallRecordingView;

/// Where the recording egress/recorder service listens. Unset means the
/// deployment has no recorder and recording is not offered.
pub const RECORDER_URL_ENV: &str = "MEET_RECORDER_URL";

/// Normalises a configured recorder URL; whitespace or empty means "none".
pub fn recorder_url(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .map(|raw| raw.trim_end_matches('/').to_string())
}

/// Recording needs an operator-configured recorder; without one the answer is
/// the typed `not_configured`, never a pretend recording.
pub fn recorder_gate(value: Option<&str>) -> Result<String, ConversationError> {
    recorder_url(value).ok_or(ConversationError::NotConfigured)
}

/// Gate against the process environment.
pub fn require_recorder() -> Result<String, ConversationError> {
    let raw = std::env::var(RECORDER_URL_ENV).ok();
    recorder_gate(raw.as_deref())
}

/// Consent must be stated explicitly; a missing field is not a yes.
pub fn consent_given(consent: Option<bool>) -> bool {
    consent == Some(true)
}

/// Drive key the recorder writes the call media to.
pub fn artifact_key(conversation_id: Uuid, call_id: Uuid, recording_id: Uuid) -> String {
    format!("meet/calls/{conversation_id}/{call_id}/{recording_id}.webm")
}

/// Drive key the transcript pipeline writes next to the recording.
pub fn transcript_artifact_key(conversation_id: Uuid, call_id: Uuid, recording_id: Uuid) -> String {
    format!("meet/calls/{conversation_id}/{call_id}/{recording_id}.transcript.txt")
}

const RECORDING_COLUMNS: &str = "id, status, consent_by, started_at, stopped_at, artifact_key, \
                                 transcript_key, transcript_status";

/// Starts a consented recording when a recorder exists.
pub async fn start(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
    caller: Uuid,
    consent: Option<bool>,
) -> Result<CallRecordingView, ConversationError> {
    if !consent_given(consent) {
        return Err(ConversationError::ConsentRequired);
    }
    let recorder = require_recorder()?;
    log::info!("meet calls: recording call {call_id} through {recorder}");
    let mut conn = pool.get().map_err(internal)?;
    let recording_id = Uuid::new_v4();
    let key = artifact_key(conversation_id, call_id, recording_id);
    let now = Utc::now();

    let active: bool = sql_query(
        "SELECT EXISTS(SELECT 1 FROM meet_conversation_calls
           WHERE id = $1 AND conversation_id = $2 AND status = 'active') AS present",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<PresentRow>(&mut conn)
    .map(|row| row.present)
    .unwrap_or(false);
    if !active {
        return Err(ConversationError::NoActiveCall);
    }

    let already: bool = sql_query(
        "SELECT EXISTS(SELECT 1 FROM meet_call_recordings
           WHERE call_id = $1 AND status = 'recording') AS present",
    )
    .bind::<DieselUuid, _>(call_id)
    .get_result::<PresentRow>(&mut conn)
    .map(|row| row.present)
    .unwrap_or(false);
    if already {
        return Err(ConversationError::RecordingAlreadyActive);
    }

    sql_query(
        "INSERT INTO meet_call_recordings
            (id, call_id, conversation_id, status, consent_by, consent_at, started_by,
             started_at, artifact_key, transcript_status)
         VALUES ($1, $2, $3, 'recording', $4, $5, $4, $5, $6, 'none')",
    )
    .bind::<DieselUuid, _>(recording_id)
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(caller)
    .bind::<Timestamptz, _>(now)
    .bind::<Text, _>(&key)
    .execute(&mut conn)
    .map_err(internal)?;
    sql_query("UPDATE meet_conversation_calls SET is_recording = TRUE WHERE id = $1")
        .bind::<DieselUuid, _>(call_id)
        .execute(&mut conn)
        .map_err(internal)?;

    Ok(CallRecordingView {
        id: recording_id,
        status: "recording".to_string(),
        consent_by: caller,
        started_at: now,
        stopped_at: None,
        artifact_key: Some(key),
        transcript_artifact: None,
        transcript_status: "none".to_string(),
    })
}

/// Stops the recording in progress, keeping its artifact key.
pub async fn stop(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
) -> Result<CallRecordingView, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let row = sql_query(format!(
        "UPDATE meet_call_recordings
            SET status = 'stopped', stopped_at = NOW()
          WHERE call_id = $1 AND conversation_id = $2 AND status = 'recording'
         RETURNING {RECORDING_COLUMNS}"
    ))
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<RecordingRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::RecordingNotFound)?;
    sql_query("UPDATE meet_conversation_calls SET is_recording = FALSE WHERE id = $1")
        .bind::<DieselUuid, _>(call_id)
        .execute(&mut conn)
        .map_err(internal)?;
    Ok(row.into())
}

/// Attaches the transcript artifact reference to a stopped, consented
/// recording. The text itself is produced by the transcript pipeline from the
/// same artifact; nothing is invented here.
pub async fn attach_transcript(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
    language: Option<&str>,
) -> Result<CallRecordingView, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(QueryableByName)]
    struct StateRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        status: String,
    }
    let existing = sql_query(
        "SELECT id, status FROM meet_call_recordings
          WHERE call_id = $1 AND conversation_id = $2
          ORDER BY started_at DESC LIMIT 1",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<StateRow>(&mut conn)
    .optional()
    .map_err(internal)?;
    let Some(existing) = existing else {
        return Err(ConversationError::RecordingNotFound);
    };
    if existing.status != "stopped" {
        return Err(ConversationError::RecordingNotReady);
    }

    let key = transcript_artifact_key(conversation_id, call_id, existing.id);
    let language = language
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(20).collect::<String>());
    let row = sql_query(format!(
        "UPDATE meet_call_recordings
            SET transcript_key = $2, transcript_language = $3, transcript_status = 'pending'
          WHERE id = $1
         RETURNING {RECORDING_COLUMNS}"
    ))
    .bind::<DieselUuid, _>(existing.id)
    .bind::<Text, _>(&key)
    .bind::<Nullable<Text>, _>(language.as_deref())
    .get_result::<RecordingRow>(&mut conn)
    .map_err(internal)?;
    Ok(row.into())
}

#[derive(QueryableByName)]
struct PresentRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    present: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_recorder_is_not_configured() {
        assert_eq!(recorder_url(None), None);
        assert_eq!(recorder_url(Some("")), None);
        assert_eq!(recorder_url(Some("   ")), None);
        assert_eq!(
            recorder_url(Some(" http://recorder:8080/ ")),
            Some("http://recorder:8080".to_string())
        );
        assert_eq!(recorder_gate(None), Err(ConversationError::NotConfigured));
        assert_eq!(ConversationError::NotConfigured.code(), "not_configured");
        assert_eq!(
            recorder_gate(Some("http://recorder:8080")),
            Ok("http://recorder:8080".to_string())
        );
    }

    #[test]
    fn consent_must_be_explicit() {
        assert!(!consent_given(None));
        assert!(!consent_given(Some(false)));
        assert!(consent_given(Some(true)));
    }

    #[test]
    fn a_stopped_recording_exposes_its_transcript_artifact() {
        let room = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap_or(Uuid::nil());
        let call = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap_or(Uuid::nil());
        let recording =
            Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap_or(Uuid::nil());
        let key = transcript_artifact_key(room, call, recording);
        let view = CallRecordingView {
            id: recording,
            status: "stopped".to_string(),
            consent_by: room,
            started_at: Utc::now(),
            stopped_at: Some(Utc::now()),
            artifact_key: Some(artifact_key(room, call, recording)),
            transcript_artifact: Some(key.clone()),
            transcript_status: "pending".to_string(),
        };
        let json = serde_json::to_value(&view).unwrap_or(serde_json::Value::Null);
        assert_eq!(json["transcript_artifact"], serde_json::json!(key));
        assert_eq!(json["transcript_status"], serde_json::json!("pending"));
        assert!(json["artifact_key"].as_str().is_some());
    }

    #[test]
    fn artifact_keys_are_room_call_and_recording_scoped() {
        let room = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap_or(Uuid::nil());
        let call = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap_or(Uuid::nil());
        let recording =
            Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap_or(Uuid::nil());
        assert_eq!(
            artifact_key(room, call, recording),
            format!("meet/calls/{room}/{call}/{recording}.webm")
        );
        assert_eq!(
            transcript_artifact_key(room, call, recording),
            format!("meet/calls/{room}/{call}/{recording}.transcript.txt")
        );
    }
}
