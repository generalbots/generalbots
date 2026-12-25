//! Editable Drive working copies and mirror metadata (#4244).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Bool, Bytea, Integer, Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::workday_model::{set_xlsx_cell, sha256_hex};
use super::workday_store_analytics::refresh_analytics;
use super::workday_store_rows::{
    event_exists_for_idempotency, insert_event, pool_err, DriveContentRow, DriveObjectRow, Pool,
    RunRow, DRIVE_COLUMNS, RUN_COLUMNS,
};
use super::workday_store_work::load_record_conn;

pub(crate) fn list_drive_objects(pool: &Pool, run_id: Uuid) -> Result<Vec<DriveObjectRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(format!(
        "SELECT {DRIVE_COLUMNS} FROM sample_workday_drive_objects \
         WHERE run_id = $1 ORDER BY folder ASC, filename ASC"
    ))
    .bind::<SqlUuid, _>(run_id)
    .load::<DriveObjectRow>(&mut conn)
    .map_err(|error| pool_err(error))
}

fn load_drive_content_conn(
    conn: &mut PgConnection,
    run_id: Uuid,
    identifier: &str,
) -> Result<Option<DriveContentRow>, String> {
    if let Ok(id) = Uuid::parse_str(identifier) {
        return sql_query(
            "SELECT id, path, filename, mime_type, sha256, version, content \
             FROM sample_workday_drive_objects WHERE run_id = $1 AND id = $2 LIMIT 1",
        )
        .bind::<SqlUuid, _>(run_id)
        .bind::<SqlUuid, _>(id)
        .get_result::<DriveContentRow>(conn)
        .optional()
        .map_err(|error| pool_err(error));
    }
    sql_query(
        "SELECT id, path, filename, mime_type, sha256, version, content \
         FROM sample_workday_drive_objects WHERE run_id = $1 AND path = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(identifier)
    .get_result::<DriveContentRow>(conn)
    .optional()
    .map_err(|error| pool_err(error))
}

pub(crate) fn load_drive_content(
    pool: &Pool,
    run_id: Uuid,
    identifier: &str,
) -> Result<Option<DriveContentRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    load_drive_content_conn(&mut conn, run_id, identifier)
}

#[derive(Debug)]
pub(crate) struct DriveUpdateOutcome {
    pub(crate) drive: DriveContentRow,
    pub(crate) duplicate: bool,
}

#[derive(Debug)]
pub(crate) enum DriveUpdateFailure {
    NotFound,
    Forbidden,
    Invalid(String),
    Storage(String),
}

impl From<String> for DriveUpdateFailure {
    fn from(value: String) -> Self {
        Self::Storage(value)
    }
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        let rounded = (value * 1_000_000_000_000.0).round() / 1_000_000_000_000.0;
        format!("{rounded}")
    }
}

pub(crate) fn update_drive_object(
    pool: &Pool,
    run: &RunRow,
    identifier: &str,
    raw_content: Option<Vec<u8>>,
    cell: Option<&str>,
    cell_value: Option<f64>,
    actor_user_id: Option<Uuid>,
    actor_participant_id: Option<Uuid>,
    actor_role: &str,
    idempotency_key: Option<&str>,
) -> Result<DriveUpdateOutcome, DriveUpdateFailure> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    if let Some(key) = idempotency_key {
        if event_exists_for_idempotency(&mut conn, run.id, key)? {
            if let Some(drive) = load_drive_content_conn(&mut conn, run.id, identifier)? {
                return Ok(DriveUpdateOutcome {
                    drive,
                    duplicate: true,
                });
            }
        }
    }
    let Some(mut drive) = load_drive_content_conn(&mut conn, run.id, identifier)? else {
        return Err(DriveUpdateFailure::NotFound);
    };
    let mut new_content = raw_content.unwrap_or_else(|| drive.content.clone());
    let mut changed_cells: Vec<(String, String)> = Vec::new();
    if let Some(cell_ref) = cell {
        let Some(value) = cell_value else {
            return Err(DriveUpdateFailure::Invalid("cell value is required".to_string()));
        };
        let cell_ref = cell_ref.trim().to_ascii_uppercase();
        if !cell_ref.starts_with('E') || cell_ref.len() < 2 || !cell_ref[1..].chars().all(|c| c.is_ascii_digit()) {
            return Err(DriveUpdateFailure::Invalid(
                "only the Checked column (for example E8) can be updated".to_string(),
            ));
        }
        let row_number: i64 = cell_ref[1..]
            .parse()
            .map_err(|_| DriveUpdateFailure::Invalid("invalid workbook cell".to_string()))?;
        let Some(mut tracker) = load_record_conn(&mut conn, run.id, "tracker")? else {
            return Err(DriveUpdateFailure::Invalid(
                "workbook tracker record is missing".to_string(),
            ));
        };
        let Some(rows) = tracker.payload.get_mut("rows").and_then(Value::as_array_mut) else {
            return Err(DriveUpdateFailure::Invalid(
                "workbook tracker has no review rows".to_string(),
            ));
        };
        let mut planned_for_row = None;
        let mut found = false;
        for row in rows.iter_mut() {
            let row_id = row.get("row").and_then(Value::as_i64).unwrap_or(0);
            if row_id == row_number {
                let planned = row.get("planned").and_then(Value::as_i64).unwrap_or(0);
                if value < 0.0 || value > planned as f64 || value.fract() != 0.0 {
                    return Err(DriveUpdateFailure::Invalid(
                        "checked value must be a whole number between zero and planned".to_string(),
                    ));
                }
                let checked = value as i64;
                if let Some(obj) = row.as_object_mut() {
                    obj.insert("checked".to_string(), json!(checked));
                    obj.insert("pending".to_string(), json!(planned - checked));
                }
                planned_for_row = Some((planned, checked));
                found = true;
                break;
            }
        }
        if !found {
            return Err(DriveUpdateFailure::Invalid("workbook row is outside the review table".to_string()));
        }
        let total_planned: i64 = rows
            .iter()
            .filter_map(|row| row.get("planned").and_then(Value::as_i64))
            .sum();
        let total_checked: i64 = rows
            .iter()
            .filter_map(|row| row.get("checked").and_then(Value::as_i64))
            .sum();
        if let Some(obj) = tracker.payload.as_object_mut() {
            obj.insert(
                "totals".to_string(),
                json!({"planned": total_planned, "checked": total_checked, "pending": total_planned - total_checked}),
            );
            let old_version = obj.get("version").and_then(Value::as_i64).unwrap_or(1);
            obj.insert("version".to_string(), json!(old_version + 1));
        }
        let Some((planned, checked)) = planned_for_row else {
            return Err(DriveUpdateFailure::Invalid("workbook row is missing".to_string()));
        };
        let sheet_xml = botcore::office_zip::read_part_text(&drive.content, "xl/worksheets/sheet1.xml")
            .map_err(DriveUpdateFailure::Invalid)?
            .ok_or_else(|| DriveUpdateFailure::Invalid("workbook has no sheet XML".to_string()))?;
        let mut updated_xml = sheet_xml;
        for (cell_name, value_text) in [
            (format!("E{row_number}"), checked.to_string()),
            (format!("F{row_number}"), (planned - checked).to_string()),
            (
                format!("G{row_number}"),
                format_number(checked as f64 / planned.max(1) as f64),
            ),
            ("E11".to_string(), total_checked.to_string()),
            ("F11".to_string(), (total_planned - total_checked).to_string()),
            (
                "G11".to_string(),
                format_number(total_checked as f64 / total_planned.max(1) as f64),
            ),
        ] {
            if let Some(next) = set_xlsx_cell(&updated_xml, &cell_name, &value_text) {
                updated_xml = next;
                changed_cells.push((cell_name, value_text));
            }
        }
        new_content = botcore::office_zip::rewrite_package(
            &drive.content,
            &["xl/worksheets/sheet1.xml"],
            |name, _| {
                if name == "xl/worksheets/sheet1.xml" {
                    Ok(Some(updated_xml.clone().into_bytes()))
                } else {
                    Ok(None)
                }
            },
        )
        .map_err(DriveUpdateFailure::Invalid)?;
        tracker.version += 1;
        sql_query(
            "UPDATE sample_workday_records SET payload = $3, version = $4, updated_at = NOW() \
             WHERE run_id = $1 AND id = $2",
        )
        .bind::<SqlUuid, _>(run.id)
        .bind::<SqlUuid, _>(tracker.id)
        .bind::<Jsonb, _>(&tracker.payload)
        .bind::<Integer, _>(tracker.version)
        .execute(&mut conn)
        .map_err(|error| pool_err(error))?;
        if let Some(mut lists) = load_record_conn(&mut conn, run.id, "work-queues")? {
            if let Some(obj) = lists.payload.as_object_mut() {
                if let Some(queues) = tracker.payload.get("rows").and_then(Value::as_array) {
                    obj.insert("queues".to_string(), json!(queues.iter().map(|row| json!({
                        "name": row.get("item").and_then(Value::as_str).unwrap_or(""),
                        "planned": row.get("planned").and_then(Value::as_i64).unwrap_or(0),
                        "checked": row.get("checked").and_then(Value::as_i64).unwrap_or(0),
                        "pending": row.get("pending").and_then(Value::as_i64).unwrap_or(0)
                    })).collect::<Vec<_>>()));
                }
            }
            lists.version += 1;
            sql_query(
                "UPDATE sample_workday_records SET payload = $3, version = $4, updated_at = NOW() \
                 WHERE run_id = $1 AND id = $2",
            )
            .bind::<SqlUuid, _>(run.id)
            .bind::<SqlUuid, _>(lists.id)
            .bind::<Jsonb, _>(&lists.payload)
            .bind::<Integer, _>(lists.version)
            .execute(&mut conn)
            .map_err(|error| pool_err(error))?;
        }
    }
    let digest = sha256_hex(&new_content);
    drive.content = new_content;
    drive.sha256 = digest.clone();
    drive.version += 1;
    sql_query(
        "UPDATE sample_workday_drive_objects SET content = $3, size = $4, sha256 = $5, \
         version = version + 1, updated_by_user_id = $6, updated_at = NOW() \
         WHERE run_id = $1 AND id = $2",
    )
    .bind::<SqlUuid, _>(run.id)
    .bind::<SqlUuid, _>(drive.id)
    .bind::<Bytea, _>(drive.content.clone())
    .bind::<BigInt, _>(drive.content.len() as i64)
    .bind::<Text, _>(&digest)
    .bind::<Nullable<SqlUuid>, _>(actor_user_id)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    let apps = vec![
        "drive".to_string(),
        "sheet".to_string(),
        "lists".to_string(),
        "analytics".to_string(),
    ];
    insert_event(
        &mut conn,
        run.id,
        run.revision,
        "drive.updated",
        &apps,
        actor_user_id,
        actor_participant_id,
        idempotency_key,
        &json!({
            "path": drive.path,
            "filename": drive.filename,
            "sha256": digest,
            "version": drive.version,
            "role": actor_role,
            "cell_updates": changed_cells
        }),
    )
    .map_err(DriveUpdateFailure::Storage)?;
    drop(conn);
    if let Err(error) = refresh_analytics(pool, run.id) {
        log::debug!("sample-workday: analytics refresh after drive update failed: {error}");
    }
    Ok(DriveUpdateOutcome {
        drive,
        duplicate: false,
    })
}

pub(crate) fn mark_drive_mirror(
    pool: &Pool,
    run_id: Uuid,
    object_id: Uuid,
    bucket: &str,
    key: &str,
    mirrored: bool,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_drive_objects SET drive_bucket = $3, drive_key = $4, \
         drive_mirrored = $5, updated_at = NOW() WHERE run_id = $1 AND id = $2",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<SqlUuid, _>(object_id)
    .bind::<Nullable<Text>, _>(Some(bucket))
    .bind::<Nullable<Text>, _>(Some(key))
    .bind::<Bool, _>(mirrored)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn clear_drive_mirror_columns(pool: &Pool, run_id: Uuid) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_drive_objects SET drive_mirrored = FALSE, updated_at = NOW() \
         WHERE run_id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn run_has_group(run: &RunRow, group: &str) -> bool {
    serde_json::from_value::<Vec<String>>(run.enabled_groups.clone())
        .unwrap_or_else(|_| Vec::new())
        .iter()
        .any(|value| value == group)
}

pub(crate) fn find_resumable_run(
    pool: &Pool,
    owner_user_id: Uuid,
    template_id: &str,
) -> Result<Option<RunRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(format!(
        "SELECT {RUN_COLUMNS} FROM sample_workday_runs \
         WHERE owner_user_id = $1 AND template_id = $2 AND status = 'suspended' \
         ORDER BY updated_at DESC LIMIT 1"
    ))
    .bind::<SqlUuid, _>(owner_user_id)
    .bind::<Text, _>(template_id)
    .get_result::<RunRow>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))
}

pub(crate) fn delete_unedited_drive_objects(pool: &Pool, run_id: Uuid) -> Result<Vec<DriveObjectRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let rows = sql_query(format!(
        "DELETE FROM sample_workday_drive_objects \
         WHERE run_id = $1 AND version = 1 RETURNING {DRIVE_COLUMNS}"
    ))
    .bind::<SqlUuid, _>(run_id)
    .load::<DriveObjectRow>(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(rows)
}

pub(crate) fn drive_rows_for_run(pool: &Pool, run_id: Uuid) -> Result<Vec<DriveObjectRow>, String> {
    list_drive_objects(pool, run_id)
}

