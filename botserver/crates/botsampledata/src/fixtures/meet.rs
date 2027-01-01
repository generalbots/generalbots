//! Deterministic Meet UAT fixture (#4754).
//!
//! Adapts `botserver/crates/botmeet/fixtures/meet_4754_seed.sql` into
//! idempotent branch-scoped Rust rows: two scheduled rooms, their legacy
//! `meetings` rows, participants, chat messages, polls, metadata-only
//! recordings, one ready-media recording/transcript pair and saved
//! transcripts. No live call, provider media token, outbound invite, VM or
//! paid model call is created. The ready-media recording points at the
//! deterministic `meet_ready_media.webm` fixture bytes seeded into the
//! dedicated sample Drive bucket by `seed_ready_media_object`.

use super::{require_tables, row_id, FixtureRow, FixtureScope};
use botlib::traits::DriveRepository;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

pub const TABLES: &[&str] = &[
    "meeting_rooms",
    "scheduled_meetings",
    "meetings",
    "meeting_participants",
    "meeting_chat_messages",
    "meeting_polls",
    "meeting_recordings",
    "meeting_transcriptions",
];
pub const PLANNED_ROWS: usize = 22;

const FIXTURE: &str = "meet-4754";
pub const READY_RECORDING_KEY: &str = "recording-ready";
pub const READY_TRANSCRIPT_KEY: &str = "transcript-ready";
pub const READY_MEDIA_FILE_NAME: &str = "meet_ready_media.webm";

pub fn ready_media_bytes() -> &'static [u8] {
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../botmeet/fixtures/meet_ready_media.webm"
    ))
}

pub fn ready_recording_id(branch_id: Uuid) -> Uuid {
    row_id(branch_id, "meet", READY_RECORDING_KEY)
}

pub fn ready_media_object_key(recording_id: Uuid) -> String {
    format!("meet/recordings/{recording_id}.webm")
}

/// Seeds the deterministic ready-media bytes into the dedicated sample Drive
/// bucket at the key Meet's recording file route reads. Idempotent and scoped
/// to the sample branch; no object is overwritten once present.
pub async fn seed_ready_media_object(
    scope: &FixtureScope,
    drive: &dyn DriveRepository,
) -> Result<(), String> {
    if scope.branch_id != crate::sample::SAMPLE_BRANCH_ID {
        return Err("Meet ready-media fixture bytes require the dedicated sample branch".to_string());
    }
    let location = botbasic_core::utils::resolve_bot_drive_location(
        "sample",
        Some("sample"),
        Some("sample"),
    );
    let bucket = location.bucket;
    let recording_id = ready_recording_id(scope.branch_id);
    let key = ready_media_object_key(recording_id);
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|error| format!("create Meet fixture bucket {bucket}: {error}"))?;
    if drive.object_exists(&bucket, &key).await.unwrap_or(false) {
        return Ok(());
    }
    drive
        .put_object(
            &bucket,
            &key,
            ready_media_bytes().to_vec(),
            Some("video/webm"),
        )
        .await
        .map_err(|error| format!("write Meet ready media {bucket}/{key}: {error}"))?;
    Ok(())
}

fn suffix(branch_id: Uuid) -> String {
    crate::branch::branch_suffix(branch_id)
}

fn fixture_json(scope: &FixtureScope, extra: serde_json::Value) -> String {
    let mut value = json!({
        "fixture": FIXTURE,
        "synthetic": true,
        "bot_id": scope.bot_id
    });
    if let (Some(target), Some(source)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in source {
            target.insert(key.clone(), item.clone());
        }
    }
    value.to_string()
}

pub fn seed(conn: &mut PgConnection, scope: &FixtureScope) -> Result<Vec<FixtureRow>, String> {
    require_tables(conn, TABLES)?;
    let branch = scope.branch_id;
    let mut rows = Vec::with_capacity(PLANNED_ROWS);
    let bob_user = row_id(branch, "meet", "participant-bob-user");

    let room_a = row_id(branch, "meet", "room-a");
    let room_b = row_id(branch, "meet", "room-b");
    let schedule_a = row_id(branch, "meet", "schedule-a");
    let schedule_b = row_id(branch, "meet", "schedule-b");
    let rooms = [
        (
            room_a,
            format!("GB4754-{}-A", suffix(branch)),
            "Synthetic planning room A",
            "First deterministic synthetic room.",
            "GB4754 synthetic check-in A",
            "Scheduled Alice/Bob room A.",
            "2030-01-15 15:00:00+00",
        ),
        (
            room_b,
            format!("GB4754-{}-B", suffix(branch)),
            "Synthetic planning room B",
            "Second deterministic synthetic room.",
            "GB4754 synthetic check-in B",
            "Scheduled Alice/Bob room B.",
            "2030-01-16 16:00:00+00",
        ),
    ];

    for (room_id, room_code, name, description, schedule_title, schedule_description, start) in
        rooms
    {
        let settings = fixture_json(scope, json!({ "synthetic": true }));
        sql_query(
            "INSERT INTO meeting_rooms \
             (id, org_id, branch_id, bot_id, room_code, name, description, created_by, \
              max_participants, is_recording, is_transcribing, status, settings, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 8, FALSE, FALSE, 'scheduled', $9::jsonb, \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(room_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<Text, _>(&room_code)
        .bind::<Text, _>(name)
        .bind::<Text, _>(description)
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(&settings)
        .execute(conn)
        .map_err(|error| format!("meet fixture room {name}: {error}"))?;
        rows.push(FixtureRow {
            table: "meeting_rooms",
            id: room_id,
        });

        let schedule_id = if room_id == room_a {
            schedule_a
        } else {
            schedule_b
        };
        let attendees = json!([
            { "user_id": scope.user_id, "name": "Alice (synthetic)" },
            { "user_id": bob_user, "name": "Bob (synthetic)" },
            { "bot_id": scope.bot_id }
        ])
        .to_string();
        sql_query(
            "INSERT INTO scheduled_meetings \
             (id, org_id, branch_id, bot_id, room_id, title, description, organizer_id, \
              scheduled_start, scheduled_end, timezone, recurrence_rule, attendees, settings, \
              status, reminder_sent, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::timestamptz, \
                     $9::timestamptz + INTERVAL '30 minutes', 'UTC', NULL, $10::jsonb, $11::jsonb, \
                     'scheduled', FALSE, TIMESTAMPTZ '2030-01-01 00:00:00+00', \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(schedule_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(room_id)
        .bind::<Text, _>(schedule_title)
        .bind::<Nullable<Text>, _>(Some(schedule_description))
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(start)
        .bind::<Text, _>(&attendees)
        .bind::<Text, _>(&settings)
        .execute(conn)
        .map_err(|error| format!("meet fixture schedule {schedule_title}: {error}"))?;
        rows.push(FixtureRow {
            table: "scheduled_meetings",
            id: schedule_id,
        });
    }

    for (room_id, schedule_id, meeting_title) in [
        (room_a, schedule_a, "GB4754 synthetic meeting A"),
        (room_b, schedule_b, "GB4754 synthetic meeting B"),
    ] {
        sql_query(
            "INSERT INTO meetings \
             (id, scheduled_meeting_id, room_id, title, status, started_at, created_at) \
             VALUES ($1, $2, $3, $4, 'active', TIMESTAMPTZ '2030-01-01 00:00:00+00', \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(room_id)
        .bind::<SqlUuid, _>(schedule_id)
        .bind::<SqlUuid, _>(room_id)
        .bind::<Text, _>(meeting_title)
        .execute(conn)
        .map_err(|error| format!("meet fixture meeting {meeting_title}: {error}"))?;
        rows.push(FixtureRow {
            table: "meetings",
            id: room_id,
        });
    }

    let mut host_participants = Vec::new();
    for (room_label, room_id) in [("a", room_a), ("b", room_b)] {
        for (role_label, user_id, display_name, role) in [
            ("alice", scope.user_id, "Alice (synthetic)", "host"),
            ("bob", bob_user, "Bob (synthetic)", "participant"),
        ] {
            let participant_id = row_id(branch, "meet", &format!("participant-{room_label}-{role_label}"));
            sql_query(
                "INSERT INTO meeting_participants \
                 (id, room_id, user_id, participant_name, email, role, is_bot, is_active, \
                  has_video, has_audio, joined_at, created_at) \
                 VALUES ($1, $2, $3, $4, NULL, $5, FALSE, TRUE, FALSE, FALSE, \
                         TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00') \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(participant_id)
            .bind::<SqlUuid, _>(room_id)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(display_name)
            .bind::<Text, _>(role)
            .execute(conn)
            .map_err(|error| format!("meet fixture participant {room_label}/{role_label}: {error}"))?;
            rows.push(FixtureRow {
                table: "meeting_participants",
                id: participant_id,
            });
            if role == "host" {
                host_participants.push((room_label, room_id, participant_id, display_name));
            }

            let chat_id = row_id(
                branch,
                "meet",
                &format!("chat-{room_label}-{role_label}"),
            );
            let content = if role_label == "alice" {
                "Synthetic UAT: agenda is ready."
            } else {
                "Synthetic UAT: received, thank you."
            };
            let metadata = fixture_json(scope, json!({ "synthetic": true }));
            sql_query(
                "INSERT INTO meeting_chat_messages \
                 (id, room_id, participant_id, sender_name, message_type, content, \
                  is_system_message, metadata, created_at) \
                 VALUES ($1, $2, $3, $4, 'text', $5, FALSE, $6::jsonb, \
                         TIMESTAMPTZ '2030-01-01 00:01:00+00') \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(chat_id)
            .bind::<SqlUuid, _>(room_id)
            .bind::<SqlUuid, _>(participant_id)
            .bind::<Text, _>(display_name)
            .bind::<Text, _>(content)
            .bind::<Text, _>(&metadata)
            .execute(conn)
            .map_err(|error| format!("meet fixture chat {room_label}/{role_label}: {error}"))?;
            rows.push(FixtureRow {
                table: "meeting_chat_messages",
                id: chat_id,
            });
        }

        let poll_id = row_id(branch, "meet", &format!("poll-{room_label}"));
        sql_query(
            "INSERT INTO meeting_polls \
             (id, meeting_id, created_by, question, poll_type, options_json, is_anonymous, \
              allow_multiple, is_active, results_json, created_at) \
             VALUES ($1, $2, $3, 'Synthetic UAT: proceed with the sample agenda?', 'single', \
                     '[\"Yes\",\"Needs follow-up\"]', FALSE, FALSE, TRUE, '{\"counts\":[1,1]}', \
                     TIMESTAMPTZ '2030-01-01 00:02:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(poll_id)
        .bind::<SqlUuid, _>(room_id)
        .bind::<SqlUuid, _>(scope.user_id)
        .execute(conn)
        .map_err(|error| format!("meet fixture poll {room_label}: {error}"))?;
        rows.push(FixtureRow {
            table: "meeting_polls",
            id: poll_id,
        });

        let recording_id = row_id(branch, "meet", &format!("recording-{room_label}"));
        let recording_metadata = fixture_json(
            scope,
            json!({
                "metadata_only": true,
                "artifact": "no media payload",
                "label": format!("recording-{room_label}")
            }),
        );
        sql_query(
            "INSERT INTO meeting_recordings \
             (id, room_id, org_id, branch_id, bot_id, recording_type, file_url, file_size, \
              duration_seconds, status, started_at, stopped_at, processed_at, metadata, \
              created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, 'synthetic-metadata', NULL, 0, 0, 'ready', \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00', \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00', $6::jsonb, \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(recording_id)
        .bind::<SqlUuid, _>(room_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<Text, _>(&recording_metadata)
        .execute(conn)
        .map_err(|error| format!("meet fixture recording {room_label}: {error}"))?;
        rows.push(FixtureRow {
            table: "meeting_recordings",
            id: recording_id,
        });
    }

    let recording_ready = ready_recording_id(branch);
    let ready_size = ready_media_bytes().len() as i64;
    let ready_file_url = format!(
        "/api/meet/rooms/{}/recordings/{}/file",
        room_a, recording_ready
    );
    let ready_recording_metadata = fixture_json(
        scope,
        json!({
            "metadata_only": false,
            "ready_media": true,
            "media_file": READY_MEDIA_FILE_NAME,
            "media_bytes": ready_size,
            "label": "recording-ready"
        }),
    );
    sql_query(
        "INSERT INTO meeting_recordings \
         (id, room_id, org_id, branch_id, bot_id, recording_type, file_url, file_size, \
          duration_seconds, status, started_at, stopped_at, processed_at, metadata, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'synthetic-ready', $6, $7, 1, 'ready', \
                 TIMESTAMPTZ '2030-01-02 00:00:00+00', TIMESTAMPTZ '2030-01-02 00:00:01+00', \
                 TIMESTAMPTZ '2030-01-02 00:00:02+00', $8::jsonb, \
                 TIMESTAMPTZ '2030-01-02 00:00:00+00', TIMESTAMPTZ '2030-01-02 00:00:00+00') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(recording_ready)
    .bind::<SqlUuid, _>(room_a)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<Text, _>(&ready_file_url)
    .bind::<BigInt, _>(ready_size)
    .bind::<Text, _>(&ready_recording_metadata)
    .execute(conn)
    .map_err(|error| format!("meet fixture ready recording: {error}"))?;
    rows.push(FixtureRow {
        table: "meeting_recordings",
        id: recording_ready,
    });

    for (room_label, room_id, participant_id, speaker_name) in host_participants {
        let recording_id = row_id(branch, "meet", &format!("recording-{room_label}"));
        let transcript_id = row_id(branch, "meet", &format!("transcript-{room_label}"));
        sql_query(
            "INSERT INTO meeting_transcriptions \
             (id, room_id, recording_id, org_id, branch_id, bot_id, participant_id, speaker_name, \
              content, start_time, end_time, confidence, language, is_final, metadata, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, \
                     'Synthetic transcript: sample agenda reviewed.', 0.000, 3.250, 1.000, 'en', \
                     TRUE, $9::jsonb, TIMESTAMPTZ '2030-01-01 00:03:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(transcript_id)
        .bind::<SqlUuid, _>(room_id)
        .bind::<SqlUuid, _>(recording_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(participant_id)
        .bind::<Text, _>(speaker_name)
        .bind::<Text, _>(fixture_json(
            scope,
            json!({ "metadata_only": true }),
        ))
        .execute(conn)
        .map_err(|error| format!("meet fixture transcript {room_label}: {error}"))?;
        rows.push(FixtureRow {
            table: "meeting_transcriptions",
            id: transcript_id,
        });
    }

    let host_a = row_id(branch, "meet", "participant-a-alice");
    let transcript_ready = row_id(branch, "meet", READY_TRANSCRIPT_KEY);
    let ready_transcript_metadata = fixture_json(
        scope,
        json!({
            "metadata_only": false,
            "ready_media": true,
            "recording_id": recording_ready
        }),
    );
    sql_query(
        "INSERT INTO meeting_transcriptions \
         (id, room_id, recording_id, org_id, branch_id, bot_id, participant_id, speaker_name, \
          content, start_time, end_time, confidence, language, is_final, metadata, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'Alice (synthetic)', \
                 'Synthetic transcript: ready recording reviewed.', 0.000, 1.000, 1.000, 'en', \
                 TRUE, $8::jsonb, TIMESTAMPTZ '2030-01-02 00:01:00+00') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(transcript_ready)
    .bind::<SqlUuid, _>(room_a)
    .bind::<SqlUuid, _>(recording_ready)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(host_a)
    .bind::<Text, _>(&ready_transcript_metadata)
    .execute(conn)
    .map_err(|error| format!("meet fixture ready transcript: {error}"))?;
    rows.push(FixtureRow {
        table: "meeting_transcriptions",
        id: transcript_ready,
    });

    Ok(rows)
}
