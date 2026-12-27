//! Deterministic branch-scoped fixtures for the two-user Office collaboration
//! UAT batch (#3060 / #2996). Every row id is derived from the selected branch
//! and fixture key, every insert is idempotent, and the owning module records
//! the row in the branch ledger so `disable` removes only these fixtures.

use super::*;

pub(crate) const DOCS_FIXTURE: &str = "GB-COLLAB-DOCS-001";
pub(crate) const SHEET_FIXTURE: &str = "GB-COLLAB-SHEET-001";
pub(crate) const SLIDES_FIXTURE: &str = "GB-COLLAB-SLIDES-001";
pub(crate) const DRIVE_FIXTURE: &str = "GB-COLLAB-DRIVE-001";
pub(crate) const DRIVE_EDIT_FIXTURE: &str = "GB-COLLAB-DRIVE-EDIT-001";
pub(crate) const CALENDAR_FIXTURE: &str = "GB-COLLAB-CALENDAR-001";
pub(crate) const TASKS_FIXTURE: &str = "GB-COLLAB-TASKS-001";
pub(crate) const NOTES_FIXTURE: &str = "GB-COLLAB-NOTES-001";
pub(crate) const GOALS_FIXTURE: &str = "GB-COLLAB-GOALS-001";
pub(crate) const MEET_FIXTURE: &str = "GB-COLLAB-MEET-001";
pub(crate) const MINUTES_FIXTURE: &str = "GB-COLLAB-MINUTES-001";
pub(crate) const P2P_FIXTURE: &str = "GB-COLLAB-P2P-001";

pub(crate) const COLLAB_FIXTURE_IDS: &[&str] = &[
    DOCS_FIXTURE,
    SHEET_FIXTURE,
    SLIDES_FIXTURE,
    DRIVE_FIXTURE,
    DRIVE_EDIT_FIXTURE,
    CALENDAR_FIXTURE,
    TASKS_FIXTURE,
    NOTES_FIXTURE,
    GOALS_FIXTURE,
    MEET_FIXTURE,
    MINUTES_FIXTURE,
    P2P_FIXTURE,
];

/// Synthetic collaborator identity derived from the branch, never a real user.
pub(crate) fn collaborator_email(branch: Uuid) -> String {
    format!("collab-{}@example.com", branch_suffix(branch))
}

/// Docs, Sheet, Slides and Drive collaboration fixtures in the `office` module.
pub(super) fn seed_office_fixtures(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    let recipient = collaborator_email(branch);
    let files = [
        (DOCS_FIXTURE, DOCS_FIXTURE, "/docs", "md", "text/markdown", "write"),
        (SHEET_FIXTURE, SHEET_FIXTURE, "/sheets", "xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "write"),
        (SLIDES_FIXTURE, SLIDES_FIXTURE, "/slides", "pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation", "write"),
        (DRIVE_FIXTURE, DRIVE_FIXTURE, "/drive", "txt", "text/plain", "read"),
        (DRIVE_EDIT_FIXTURE, DRIVE_EDIT_FIXTURE, "/drive", "txt", "text/plain", "write"),
    ];
    let mut rows = 0usize;
    for (key, fixture, folder, ftype, mime, permission) in files {
        let name = format!("{fixture}.{ftype}");
        let path = format!("{folder}/{name}");
        rows += super::office::insert_drive_file(
            conn,
            scope,
            run,
            &super::office::DriveFileSpec {
                module: "office",
                key,
                path: &path,
                ftype,
                name: &name,
                mime,
                suffix: &suffix,
            },
        )?;
        let share_key = format!("collab-share-{key}");
        rows += super::office::insert_drive_share(
            conn,
            scope,
            run,
            &super::office::DriveShareSpec {
                module: "office",
                key: &share_key,
                path: &path,
                recipient: &recipient,
                permissions: permission,
            },
        )?;
    }
    Ok(rows)
}

/// Shared calendar event with recurrence, reminder, attendee and calendar share.
pub(super) fn seed_calendar_fixture(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let calendar_id = row_id(branch, "calendar", "primary");
    let event_id = row_id(branch, "calendar", "collab-event");
    let attendee = collaborator_email(branch);
    let reminders = serde_json::json!([{ "minutes_before": 15, "type": "notification" }]).to_string();
    let attendees = serde_json::json!([attendee]).to_string();
    sql_query(
        "INSERT INTO calendar_events \
         (id, org_id, bot_id, branch_id, calendar_id, owner_id, title, description, location, \
          start_time, end_time, all_day, recurrence_rule, color, status, visibility, busy_status, \
          reminders, attendees, metadata, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'Shared collaboration fixture', NULL, \
                 NOW() + INTERVAL '2 days', NOW() + INTERVAL '2 days' + INTERVAL '1 hour', \
                 false, 'FREQ=WEEKLY;COUNT=4', NULL, 'confirmed', 'team', 'busy', \
                 $8::jsonb, $9::jsonb, '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(event_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(calendar_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(CALENDAR_FIXTURE)
    .bind::<Text, _>(&reminders)
    .bind::<Text, _>(&attendees)
    .execute(conn)
    .map_err(|error| format!("calendar collab event: {error}"))?;
    record(conn, run, branch, "calendar", "calendar_events", event_id)?;

    let attendee_id = row_id(branch, "calendar", "collab-attendee");
    sql_query(
        "INSERT INTO calendar_event_attendees \
         (id, event_id, email, name, status, role, created_at) \
         VALUES ($1, $2, $3, 'Sample Collaborator', 'pending', 'required', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(attendee_id)
    .bind::<SqlUuid, _>(event_id)
    .bind::<Text, _>(&attendee)
    .execute(conn)
    .map_err(|error| format!("calendar collab attendee: {error}"))?;
    record(
        conn,
        run,
        branch,
        "calendar",
        "calendar_event_attendees",
        attendee_id,
    )?;

    let reminder_id = row_id(branch, "calendar", "collab-reminder");
    sql_query(
        "INSERT INTO calendar_event_reminders \
         (id, event_id, reminder_type, minutes_before, is_sent, created_at) \
         VALUES ($1, $2, 'notification', 15, false, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(reminder_id)
    .bind::<SqlUuid, _>(event_id)
    .execute(conn)
    .map_err(|error| format!("calendar collab reminder: {error}"))?;
    record(
        conn,
        run,
        branch,
        "calendar",
        "calendar_event_reminders",
        reminder_id,
    )?;

    let share_id = row_id(branch, "calendar", "collab-share");
    sql_query(
        "INSERT INTO calendar_shares \
         (id, calendar_id, shared_with_email, permission, created_at) \
         VALUES ($1, $2, $3, 'write', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(share_id)
    .bind::<SqlUuid, _>(calendar_id)
    .bind::<Text, _>(&attendee)
    .execute(conn)
    .map_err(|error| format!("calendar collab share: {error}"))?;
    record(conn, run, branch, "calendar", "calendar_shares", share_id)?;
    Ok(4)
}

pub(super) fn seed_note_fixture(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let id = row_id(branch, "notes", "collab-note");
    sql_query(
        "INSERT INTO app_notes \
         (id, owner_id, owner_name, body, color, pos_x, pos_y, created_at, updated_at) \
         VALUES ($1, $2, 'Sample User', $3, '#fef3c7', 120, 120, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(&scope.user_str)
    .bind::<Text, _>(NOTES_FIXTURE)
    .execute(conn)
    .map_err(|error| format!("collab note: {error}"))?;
    record(conn, run, branch, "notes", "app_notes", id)?;
    Ok(1)
}

pub(super) fn seed_goal_fixture(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let id = row_id(branch, "goals", "collab-objective");
    sql_query(
        "INSERT INTO okr_objectives \
         (id, org_id, bot_id, branch_id, owner_id, title, description, period, period_start, \
          period_end, status, progress, visibility, weight, tags, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'Private collaboration fixture', 'Q1', \
                 CURRENT_DATE, CURRENT_DATE + 90, 'on_track', 0, 'private', 1.0, \
                 ARRAY['gb-sample'], NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(GOALS_FIXTURE)
    .execute(conn)
    .map_err(|error| format!("collab goal objective: {error}"))?;
    record(conn, run, branch, "goals", "okr_objectives", id)?;
    Ok(1)
}

pub(super) fn seed_meet_fixture(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    let room_id = row_id(branch, "meet", "collab-room");
    let room_code = format!("{MEET_FIXTURE}-{suffix}");
    sql_query(
        "INSERT INTO meeting_rooms \
         (id, org_id, bot_id, branch_id, room_code, name, description, created_by, \
          max_participants, is_recording, is_transcribing, status, settings, created_at, \
          updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'Shared collaboration room', $7, 8, false, true, \
                 'active', '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(room_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(&room_code)
    .bind::<Text, _>(MEET_FIXTURE)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("collab meet room: {error}"))?;
    record(conn, run, branch, "meet", "meeting_rooms", room_id)?;

    let minutes_id = row_id(branch, "meet", "collab-minutes");
    let attendees = serde_json::json!([collaborator_email(branch)]).to_string();
    sql_query(
        "INSERT INTO meet_minutes \
         (id, bot_id, meeting_id, title, summary, key_points, action_items, decisions, attendees, \
          duration_minutes, status, version, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Shared meeting minutes', '[]'::jsonb, '[]'::jsonb, \
                 '[]'::jsonb, $5::jsonb, 30, 'published', 1, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(minutes_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(room_id)
    .bind::<Text, _>(MINUTES_FIXTURE)
    .bind::<Text, _>(&attendees)
    .execute(conn)
    .map_err(|error| format!("collab meet minutes: {error}"))?;
    record(conn, run, branch, "meet", "meet_minutes", minutes_id)?;

    let action_id = row_id(branch, "meet", "collab-action");
    sql_query(
        "INSERT INTO minutes_actions \
         (id, meeting_id, title, owner, due, priority, notes, status, created_at, branch_id) \
         VALUES ($1, $2, 'Review shared minutes', 'Sample Collaborator', \
                 NOW() + INTERVAL '1 day', 'medium', '', 'open', NOW(), $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(action_id)
    .bind::<SqlUuid, _>(minutes_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("collab minutes action: {error}"))?;
    record(conn, run, branch, "meet", "minutes_actions", action_id)?;
    Ok(3)
}
