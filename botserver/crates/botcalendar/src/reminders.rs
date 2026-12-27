//! Persists event reminders into `calendar_event_reminders` so schedulers and
//! other readers see the same reminder the event JSON carries. Replacing the
//! rows on every write keeps create, edit and clearing a reminder consistent.
use super::*;
use botschema::calendar_event_reminders;

#[derive(Debug, Insertable)]
#[diesel(table_name = calendar_event_reminders)]
struct NewReminder {
    id: Uuid,
    event_id: Uuid,
    reminder_type: String,
    minutes_before: i32,
    is_sent: bool,
    sent_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub(crate) fn replace_reminders(
    conn: &mut diesel::PgConnection,
    event_id: Uuid,
    minutes: Option<i32>,
    now: DateTime<Utc>,
) -> Result<(), diesel::result::Error> {
    diesel::delete(
        calendar_event_reminders::table
            .filter(calendar_event_reminders::event_id.eq(event_id)),
    )
    .execute(conn)?;
    let Some(minutes) = minutes.filter(|value| *value > 0) else {
        return Ok(());
    };
    let row = NewReminder {
        id: Uuid::new_v4(),
        event_id,
        reminder_type: "notification".to_string(),
        minutes_before: minutes,
        is_sent: false,
        sent_at: None,
        created_at: now,
    };
    diesel::insert_into(calendar_event_reminders::table)
        .values(&row)
        .execute(conn)?;
    Ok(())
}
