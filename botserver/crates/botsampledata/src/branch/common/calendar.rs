//! Calendar-only additions to the common sample branch pack. Called inside
//! seed_calendar_extra's savepoint after the room and recurring event exist.
use super::*;

pub(super) fn seed_schedule(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    if [branch, scope.org_id, scope.bot_id, scope.user_id].iter().any(Uuid::is_nil) {
        return Err("missing calendar sample scope".into());
    }
    let id = |key| row_id(branch, "calendar", key);
    let shared = id("shared");
    let share = id("shared-grant");
    let overlap = id("room-overlap");
    let booking = id("room-booking");
    sql_query(
        "INSERT INTO calendars
         (id,org_id,bot_id,branch_id,owner_id,name,timezone,is_primary,is_visible,is_shared,created_at,updated_at)
         VALUES ($1,$2,$3,$4,$5,'GB-CALENDAR-TEAM-001','UTC',false,true,true,NOW(),NOW())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(shared)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|e| format!("sample team calendar: {e}"))?;

    sql_query(
        "INSERT INTO calendar_shares (id,calendar_id,shared_with_email,permission,created_at)
         VALUES ($1,$2,$3,'read',NOW()) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(share)
    .bind::<SqlUuid, _>(shared)
    .bind::<Text, _>(collab::collaborator_email(branch))
    .execute(conn)
    .map_err(|e| format!("sample team share: {e}"))?;

    // Use the persisted occurrence even if a missing child is repaired days later.
    sql_query(
        "INSERT INTO calendar_events
         (id,org_id,bot_id,branch_id,calendar_id,owner_id,title,location,start_time,end_time,
          all_day,status,visibility,busy_status,reminders,attendees,metadata,created_at,updated_at)
         SELECT $1,e.org_id,e.bot_id,e.branch_id,$2,e.owner_id,'GB-CALENDAR-ROOM-001',r.name,
                e.start_time + INTERVAL '15 minutes',e.start_time + INTERVAL '45 minutes',
                false,'confirmed','team','busy','[]'::jsonb,'[]'::jsonb,'{}'::jsonb,NOW(),NOW()
         FROM calendar_events e JOIN calendar_resources r ON r.id=$3 AND r.bot_id=e.bot_id
         WHERE e.id=$4 AND e.branch_id=$5 AND e.org_id=$6 AND e.bot_id=$7 AND e.owner_id=$8
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(overlap)
    .bind::<SqlUuid, _>(shared)
    .bind::<SqlUuid, _>(id("resource-1"))
    .bind::<SqlUuid, _>(id("collab-event"))
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|e| format!("sample room event: {e}"))?;

    sql_query(
        "INSERT INTO calendar_resource_bookings
         (id,resource_id,event_id,booked_by,title,start_time,end_time,status,created_at)
         SELECT $1,r.id,e.id,e.owner_id,e.title,e.start_time,e.end_time,'confirmed',NOW()
         FROM calendar_events e JOIN calendar_resources r ON r.id=$2 AND r.bot_id=e.bot_id
         WHERE e.id=$3 AND e.branch_id=$4 AND e.org_id=$5 AND e.bot_id=$6 AND e.owner_id=$7
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(booking)
    .bind::<SqlUuid, _>(id("resource-1"))
    .bind::<SqlUuid, _>(overlap)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|e| format!("sample room booking: {e}"))?;

    #[derive(diesel::QueryableByName)]
    struct Check {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        ready: bool,
    }
    let check = sql_query(
        "SELECT EXISTS (
            SELECT 1 FROM calendar_resource_bookings b
            JOIN calendar_resources r ON r.id=b.resource_id
            JOIN calendar_events e ON e.id=b.event_id AND e.bot_id=r.bot_id
            JOIN calendars c ON c.id=e.calendar_id AND c.bot_id=e.bot_id
            JOIN calendar_shares s ON s.calendar_id=c.id
            WHERE b.id=$1 AND r.id=$2 AND e.id=$3 AND c.id=$4 AND s.id=$5
              AND c.org_id=$6 AND e.org_id=$6 AND c.branch_id=$7 AND e.branch_id=$7
              AND c.bot_id=$8 AND c.owner_id=$9 AND e.owner_id=$9 AND b.booked_by=$9
        ) AS ready",
    )
    .bind::<SqlUuid, _>(booking)
    .bind::<SqlUuid, _>(id("resource-1"))
    .bind::<SqlUuid, _>(overlap)
    .bind::<SqlUuid, _>(shared)
    .bind::<SqlUuid, _>(share)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .get_result::<Check>(conn)
    .map_err(|e| format!("verify calendar fixture: {e}"))?;
    if !check.ready {
        return Err("incomplete calendar sample scope".into());
    }

    for (table, key) in [
        ("calendars", shared),
        ("calendar_shares", share),
        ("calendar_events", overlap),
        ("calendar_resource_bookings", booking),
    ] {
        record(conn, run, branch, "calendar", table, key)?;
    }
    Ok(4)
}
