use super::*;
use diesel::sql_types::SmallInt;

struct CanvasElementSpec<'a> {
    module: &'a str,
    key: &'a str,
    canvas_id: Uuid,
    element_type: i16,
    properties: &'a str,
}

struct PlaylistItemSpec<'a> {
    module: &'a str,
    key: &'a str,
    playlist_id: Uuid,
    media_path: &'a str,
    title: &'a str,
    position: i32,
}

pub(super) fn seed_meet(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let room_id = row_id(branch, "meet", "room");
    sql_query(
        "INSERT INTO meeting_rooms \
         (id, org_id, bot_id, branch_id, room_code, name, description, created_by, \
          max_participants, is_recording, is_transcribing, status, settings, created_at, \
          updated_at) \
         VALUES ($1, $2, $3, $4, $6, 'Sample Weekly Sync', 'Sample meeting room', \
                 $5, 12, true, true, 'active', '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(room_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(format!("SAMPLE-ROOM-{}", branch_suffix(branch)))
    .execute(conn)
    .map_err(|error| format!("meeting room: {error}"))?;
    record(conn, run, branch, "meet", "meeting_rooms", room_id)?;

    let minutes_id = row_id(branch, "meet", "minutes");
    sql_query(
        "INSERT INTO meet_minutes \
         (id, bot_id, meeting_id, title, summary, key_points, action_items, decisions, attendees, \
          duration_minutes, status, version, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample Weekly Sync minutes', 'Sample minutes summary', \
                 '[]'::jsonb, '[]'::jsonb, '[]'::jsonb, '[]'::jsonb, 30, 'published', 1, \
                 NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(minutes_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(room_id)
    .execute(conn)
    .map_err(|error| format!("meet minutes: {error}"))?;
    record(conn, run, branch, "meet", "meet_minutes", minutes_id)?;

    let action_id = row_id(branch, "meet", "action");
    sql_query(
        "INSERT INTO minutes_actions \
         (id, meeting_id, title, owner, due, priority, notes, status, created_at, branch_id) \
         VALUES ($1, $2, 'Sample follow-up', 'Sample User', NOW() + INTERVAL '1 day', 'medium', \
                 '', 'open', NOW(), $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(action_id)
    .bind::<SqlUuid, _>(minutes_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("minutes action: {error}"))?;
    record(
        conn,
        run,
        branch,
        "meet",
        "minutes_actions",
        action_id,
    )?;
    let fixture_scope = crate::fixtures::FixtureScope {
        org_id: scope.org_id,
        branch_id: scope.branch_id,
        bot_id: scope.bot_id,
        user_id: scope.user_id,
    };
    let fixture_rows = crate::fixtures::meet::seed(conn, &fixture_scope)?;
    for row in &fixture_rows {
        record(conn, run, branch, "meet", row.table, row.id)?;
    }
    let rows = 3 + collab::seed_meet_fixture(conn, scope, run)? + fixture_rows.len();
    Ok(rows)
}

pub(super) fn seed_canvas(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let canvas_id = row_id(branch, "canvas", "board");
    sql_query(
        "INSERT INTO canvases \
         (id, org_id, bot_id, branch_id, name, description, width, height, background_color, \
          is_public, is_template, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Sample Product Roadmap', 'Sample canvas', 1920, 1080, \
                 '#ffffff', true, false, $5, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(canvas_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("canvas: {error}"))?;
    record(conn, run, branch, "canvas", "canvases", canvas_id)?;

    insert_canvas_element(
        conn,
        scope,
        run,
        &CanvasElementSpec {
            module: "canvas",
            key: "element",
            canvas_id,
            element_type: 8,
            properties: "{\"text\":\"Sample canvas note\"}",
        },
    )?;
    Ok(2)
}

fn insert_canvas_element(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    spec: &CanvasElementSpec<'_>,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, spec.module, spec.key);
    sql_query(
        "INSERT INTO canvas_elements \
         (id, canvas_id, element_type, x, y, width, height, rotation, z_index, locked, properties, \
          created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, 10, 10, 200, 100, 0, 1, false, $4::jsonb, $5, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(spec.canvas_id)
    .bind::<SmallInt, _>(spec.element_type)
    .bind::<Text, _>(spec.properties)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("canvas element {}: {error}", spec.key))?;
    record(
        conn,
        run,
        scope.branch_id,
        spec.module,
        "canvas_elements",
        id,
    )?;
    Ok(1)
}

pub(super) fn seed_memory(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, "memory", "sample-memory");
    sql_query(
        "INSERT INTO bot_memory_extended \
         (id, bot_id, session_id, memory_type, key, value, created_at, updated_at) \
         VALUES ($1, $2, NULL, 'long', 'sample-memory', 'Sample long-term memory', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(conn)
    .map_err(|error| format!("bot memory: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "memory",
        "bot_memory_extended",
        id,
    )?;
    Ok(1)
}

pub(super) fn seed_monitoring(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let camera_id = row_id(branch, "monitoring", "camera");
    sql_query(
        "INSERT INTO monitoring_cameras \
         (id, bot_id, organization_id, name, rtsp_url, location, zone, enabled, fps_target, \
          resolution, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample Camera', 'rtsp://sample.invalid/demo', 'Sample room', \
                 'sample', false, 5, '1280x720', 'offline', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(camera_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .execute(conn)
    .map_err(|error| format!("monitoring camera: {error}"))?;
    record(
        conn,
        run,
        branch,
        "monitoring",
        "monitoring_cameras",
        camera_id,
    )?;

    let rule_id = row_id(branch, "monitoring", "alert-rule");
    sql_query(
        "INSERT INTO monitoring_alert_rules \
         (id, bot_id, name, event_type, severity_threshold, camera_ids, zones, schedule, actions, \
          enabled, created_at, updated_at) \
         VALUES ($1, $2, 'Sample motion rule', 'motion', 'low', '[]'::jsonb, '[]'::jsonb, \
                 '{}'::jsonb, '[]'::jsonb, false, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(rule_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(conn)
    .map_err(|error| format!("monitoring alert rule: {error}"))?;
    record(
        conn,
        run,
        branch,
        "monitoring",
        "monitoring_alert_rules",
        rule_id,
    )?;
    Ok(2)
}

pub(super) fn seed_vision(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let id = row_id(branch, "vision", "event");
    sql_query(
        "INSERT INTO monitoring_events \
         (id, bot_id, camera_id, organization_id, event_type, severity, confidence, description, \
          metadata, detected_at) \
         VALUES ($1, $2, $3, $4, 'vision.classification', 'info', 0.9, \
                 'Sample vision evidence event', '{}'::jsonb, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(row_id(branch, "vision", "camera"))
    .bind::<SqlUuid, _>(scope.org_id)
    .execute(conn)
    .map_err(|error| format!("vision event: {error}"))?;
    record(
        conn,
        run,
        branch,
        "vision",
        "monitoring_events",
        id,
    )?;
    Ok(1)
}

pub(super) fn seed_media(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let playlist_id = row_id(branch, "media", "playlist");
    sql_query(
        "INSERT INTO player_playlists \
         (id, branch_id, user_id, name, visibility, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample Playlist', 'private', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(playlist_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("player playlist: {error}"))?;
    record(
        conn,
        run,
        branch,
        "media",
        "player_playlists",
        playlist_id,
    )?;

    insert_playlist_item(
        conn,
        scope,
        run,
        &PlaylistItemSpec {
            module: "media",
            key: "item",
            playlist_id,
            media_path: "/media/sample-audio.mp3",
            title: "Sample Audio",
            position: 0,
        },
    )?;
    let item_id = row_id(branch, "media", "item");

    let event_id = row_id(branch, "media", "playback");
    sql_query(
        "INSERT INTO player_playback_events \
         (id, playlist_id, item_id, user_id, media_path, event_type, position_seconds, created_at) \
         VALUES ($1, $2, $3, $4, '/media/sample-audio.mp3', 'completed', 30, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(event_id)
    .bind::<SqlUuid, _>(playlist_id)
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("player playback: {error}"))?;
    record(
        conn,
        run,
        branch,
        "media",
        "player_playback_events",
        event_id,
    )?;
    Ok(3)
}

fn insert_playlist_item(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    spec: &PlaylistItemSpec<'_>,
) -> Result<Uuid, String> {
    let id = row_id(scope.branch_id, spec.module, spec.key);
    sql_query(
        "INSERT INTO player_playlist_items \
         (id, playlist_id, media_path, title, position, added_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(spec.playlist_id)
    .bind::<Text, _>(spec.media_path)
    .bind::<Text, _>(spec.title)
    .bind::<Integer, _>(spec.position)
    .execute(conn)
    .map_err(|error| format!("playlist item {}: {error}", spec.key))?;
    record(
        conn,
        run,
        scope.branch_id,
        spec.module,
        "player_playlist_items",
        id,
    )?;
    Ok(id)
}

pub(super) fn seed_video(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, "video", "project");
    sql_query(
        "INSERT INTO video_projects \
         (id, organization_id, created_by, name, description, resolution_width, resolution_height, \
          fps, total_duration_ms, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample Video Project', 'Sample video project', 1920, 1080, 30, 0, \
                 'draft', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("video project: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        "video",
        "video_projects",
        id,
    )?;
    Ok(1)
}

pub(crate) fn seed_canvas_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    let canvas_id = row_id(scope.branch_id, "canvas", "board");
    insert_canvas_element(
        conn,
        scope,
        run,
        &CanvasElementSpec {
            module,
            key,
            canvas_id,
            element_type: 0,
            properties: "{\"role\":\"overlay-case\"}",
        },
    )
}

pub(crate) fn seed_media_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    let playlist_id = row_id(scope.branch_id, "media", "playlist");
    insert_playlist_item(
        conn,
        scope,
        run,
        &PlaylistItemSpec {
            module,
            key,
            playlist_id,
            media_path: "/media/overlay-case.mp3",
            title: "Overlay Case Audio",
            position: 1,
        },
    )?;
    Ok(1)
}
