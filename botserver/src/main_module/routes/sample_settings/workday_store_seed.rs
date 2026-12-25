//! Seeding of a sample run's working copies, tracker and typed app records (#4244).

use std::collections::HashMap;

use botcore::i18n::Locale;
use chrono::Duration;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Bytea, Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::catalog::CatalogTemplate;
use super::workday_model::{folder_labels, localized, mime_for, parse_eml, parse_ics, sha256_hex};
use super::workday_pack::{PackAsset, PackBundle};
use super::workday_store_analytics::refresh_analytics;
use super::workday_store_rows::{
    learner_email, participant_email, pool_err, ParticipantRow, Pool, RunRow,
};
use super::workday_store_seed_apps::seed_app_records;
use super::workday_store_seed_context::SeedContext;

pub(crate) fn upsert_record(
    conn: &mut PgConnection,
    run_id: Uuid,
    app_id: &str,
    group_id: &str,
    record_key: &str,
    record_type: &str,
    payload: &Value,
    owner_participant_id: Option<Uuid>,
    replace_unedited: bool,
) -> Result<(), String> {
    let id = Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("sample-workday-record:{run_id}:{app_id}:{record_key}").as_bytes(),
    );
    if replace_unedited {
        sql_query(
            "INSERT INTO sample_workday_records \
             (id, run_id, app_id, group_id, record_key, record_type, payload, owner_participant_id, version, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 1, NOW(), NOW()) \
             ON CONFLICT (run_id, app_id, record_key) DO UPDATE SET \
             payload = EXCLUDED.payload, record_type = EXCLUDED.record_type, \
             owner_participant_id = EXCLUDED.owner_participant_id, updated_at = NOW() \
             WHERE sample_workday_records.version = 1",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(run_id)
        .bind::<Text, _>(app_id)
        .bind::<Text, _>(group_id)
        .bind::<Text, _>(record_key)
        .bind::<Text, _>(record_type)
        .bind::<Jsonb, _>(payload)
        .bind::<Nullable<SqlUuid>, _>(owner_participant_id)
        .execute(conn)
        .map_err(|error| pool_err(error))?;
    } else {
        sql_query(
            "INSERT INTO sample_workday_records \
             (id, run_id, app_id, group_id, record_key, record_type, payload, owner_participant_id, version, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 1, NOW(), NOW()) \
             ON CONFLICT (run_id, app_id, record_key) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(run_id)
        .bind::<Text, _>(app_id)
        .bind::<Text, _>(group_id)
        .bind::<Text, _>(record_key)
        .bind::<Text, _>(record_type)
        .bind::<Jsonb, _>(payload)
        .bind::<Nullable<SqlUuid>, _>(owner_participant_id)
        .execute(conn)
        .map_err(|error| pool_err(error))?;
    }
    Ok(())
}

fn upsert_drive_object(
    conn: &mut PgConnection,
    run_id: Uuid,
    folder: &str,
    filename: &str,
    group_id: &str,
    content: &[u8],
    original_sha256: Option<&str>,
    replace_unedited: bool,
) -> Result<(), String> {
    let path = format!("{folder}/{filename}");
    let id = Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("sample-workday-drive:{run_id}:{path}").as_bytes(),
    );
    let digest = sha256_hex(content);
    let mime = mime_for(filename);
    if replace_unedited {
        sql_query(
            "INSERT INTO sample_workday_drive_objects \
             (id, run_id, path, folder, filename, group_id, mime_type, size, sha256, original_sha256, \
              version, content, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, NOW(), NOW()) \
             ON CONFLICT (run_id, path) DO UPDATE SET \
             folder = EXCLUDED.folder, filename = EXCLUDED.filename, mime_type = EXCLUDED.mime_type, \
             size = EXCLUDED.size, sha256 = EXCLUDED.sha256, original_sha256 = EXCLUDED.original_sha256, \
             content = EXCLUDED.content, updated_at = NOW() \
             WHERE sample_workday_drive_objects.version = 1",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(run_id)
        .bind::<Text, _>(&path)
        .bind::<Text, _>(folder)
        .bind::<Text, _>(filename)
        .bind::<Text, _>(group_id)
        .bind::<Text, _>(mime)
        .bind::<BigInt, _>(content.len() as i64)
        .bind::<Text, _>(&digest)
        .bind::<Nullable<Text>, _>(original_sha256)
        .bind::<Bytea, _>(content.to_vec())
        .execute(conn)
        .map_err(|error| pool_err(error))?;
    } else {
        sql_query(
            "INSERT INTO sample_workday_drive_objects \
             (id, run_id, path, folder, filename, group_id, mime_type, size, sha256, original_sha256, \
              version, content, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, NOW(), NOW()) \
             ON CONFLICT (run_id, path) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(run_id)
        .bind::<Text, _>(&path)
        .bind::<Text, _>(folder)
        .bind::<Text, _>(filename)
        .bind::<Text, _>(group_id)
        .bind::<Text, _>(mime)
        .bind::<BigInt, _>(content.len() as i64)
        .bind::<Text, _>(&digest)
        .bind::<Nullable<Text>, _>(original_sha256)
        .bind::<Bytea, _>(content.to_vec())
        .execute(conn)
        .map_err(|error| pool_err(error))?;
    }
    Ok(())
}

fn upsert_original(
    conn: &mut PgConnection,
    run_id: Uuid,
    asset: &PackAsset,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO sample_workday_originals (run_id, kind, filename, sha256, bytes, created_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) ON CONFLICT (run_id, kind) DO NOTHING",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(&asset.kind)
    .bind::<Text, _>(&asset.filename)
    .bind::<Text, _>(&asset.sha256)
    .bind::<Bytea, _>(asset.bytes.clone())
    .execute(conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

fn mapped_text(text: &str, template: &CatalogTemplate, run_id: Uuid) -> String {
    let mut output = text.to_string();
    for member in &template.staff {
        output = output.replace(&member.alias, &participant_email(run_id, &member.role));
    }
    if let Some(learner) = &template.learner {
        if !learner.alias.is_empty() {
            output = output.replace(&learner.alias, &learner_email(run_id));
        }
    }
    output
}

pub(crate) fn localized_fixture_items(locale: &Locale, template_id: &str, group_id: &str) -> Vec<String> {
    let items = super::catalog::fixture_items(locale, template_id, group_id);
    if !items.is_empty() {
        return items;
    }
    let workday = super::catalog::workday_items(locale, template_id);
    if !workday.is_empty() {
        return workday;
    }
    vec![localized(locale, &format!("sample-group-{group_id}-name"), group_id)]
}

pub(crate) fn seed_run_content(
    pool: &Pool,
    run: &RunRow,
    template: &CatalogTemplate,
    bundle: &PackBundle,
    participants: &[ParticipantRow],
    replace_unedited: bool,
) -> Result<(), String> {
    let locale = Locale::new(&run.locale).unwrap_or_else(|_| Locale::default());
    let enabled_groups: Vec<String> =
        serde_json::from_value(run.enabled_groups.clone()).unwrap_or_else(|_| Vec::new());
    let roles: HashMap<String, &ParticipantRow> = participants
        .iter()
        .map(|participant| (participant.role.clone(), participant))
        .collect();
    let role_name = |role: &str| {
        roles
            .get(role)
            .map(|participant| participant.display_name.clone())
            .unwrap_or_else(|| role.to_string())
    };
    let template_name = localized(
        &locale,
        &format!("sample-template-{}-name", run.template_id),
        &run.template_id,
    );
    let task_title = localized(
        &locale,
        &format!("sample-workday-{}-title", run.template_id),
        &template_name,
    );
    let task_context = localized(
        &locale,
        &format!("sample-workday-{}-context", run.template_id),
        "",
    );
    let task_request = localized(
        &locale,
        &format!("sample-workday-{}-request", run.template_id),
        "",
    );
    let base = json!({
        "company": template.company,
        "case_id": template.case_id,
        "reference_date": run.reference_date,
        "locale": run.locale,
        "sample": true
    });
    let brief_asset = bundle
        .asset("brief")
        .ok_or_else(|| "sample pack is missing the brief file".to_string())?;
    let tracker_asset = bundle
        .asset("tracker")
        .ok_or_else(|| "sample pack is missing the tracker file".to_string())?;
    let request_asset = bundle
        .asset("request")
        .ok_or_else(|| "sample pack is missing the request email".to_string())?;
    let meeting_asset = bundle
        .asset("meeting")
        .ok_or_else(|| "sample pack is missing the meeting calendar file".to_string())?;
    let reference_date = match chrono::NaiveDate::parse_from_str(&run.reference_date, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => chrono::NaiveDate::from_ymd_opt(2026, 9, 16)
            .ok_or_else(|| "sample reference date is invalid".to_string())?,
    };
    let previous_date = (reference_date - Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let next_date = (reference_date + Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let due_at = format!("{}T16:00:00", run.reference_date);
    let meeting_start = format!("{}T11:00:00", run.reference_date);
    let meeting_end = format!("{}T11:30:00", run.reference_date);
    let next_start = format!("{next_date}T09:00:00");
    let next_end = format!("{next_date}T09:30:00");
    let learner_addr = learner_email(run.id);
    let operations_addr = participant_email(run.id, "operations");
    let review_addr = participant_email(run.id, "review");
    let communications_addr = participant_email(run.id, "communications");
    let service_addr = participant_email(run.id, "service");
    let mapped_eml = mapped_text(&String::from_utf8_lossy(&request_asset.bytes), template, run.id);
    let parsed_request = parse_eml(mapped_eml.as_bytes());
    let request_subject = if parsed_request.subject.trim().is_empty() {
        task_title.clone()
    } else {
        parsed_request.subject.clone()
    };
    let parsed_meeting = parse_ics(&meeting_asset.bytes);
    let review_rows: Vec<Value> = if template.reviews.is_empty() {
        (0..4)
            .map(|index| {
                json!({
                    "row": 7 + index,
                    "item": localized(&locale, &format!("sample-workday-{}-item-{}", run.template_id, ["a", "b", "c", "d"][index]), "Item"),
                    "planned": 10,
                    "checked": 8,
                    "owner": "review"
                })
            })
            .collect()
    } else {
        template
            .reviews
            .iter()
            .enumerate()
            .map(|(index, review)| {
                let suffix = ["a", "b", "c", "d"].get(index).copied().unwrap_or("d");
                json!({
                    "row": 7 + index,
                    "item": localized(&locale, &format!("sample-workday-{}-item-{suffix}", run.template_id), review.item_key.rsplit('-').next().unwrap_or(suffix)),
                    "item_key": review.item_key,
                    "planned": review.planned,
                    "checked": review.checked,
                    "pending": review.planned - review.checked,
                    "owner": review.owner
                })
            })
            .collect()
    };
    let total_planned: i64 = review_rows
        .iter()
        .filter_map(|row| row.get("planned").and_then(Value::as_i64))
        .sum();
    let total_checked: i64 = review_rows
        .iter()
        .filter_map(|row| row.get("checked").and_then(Value::as_i64))
        .sum();
    let total_pending = total_planned - total_checked;
    let labels = folder_labels(&run.template_id, &run.locale);
    let folder = |key: &str| -> Option<String> {
        labels
            .iter()
            .find(|(id, _)| id == key)
            .map(|(_, label)| label.clone())
    };
    let team_folder = folder("team").unwrap_or_else(|| "Team".to_string());
    let cases_folder = folder("cases").unwrap_or_else(|| "Current cases".to_string());
    let meetings_folder = folder("meetings").unwrap_or_else(|| "Meetings".to_string());
    let commercial_folder = folder("commercial").unwrap_or_else(|| "Commercial records".to_string());
    let archive_folder = folder("archive").unwrap_or_else(|| "Archive".to_string());
    let classes_folder = folder("classes").unwrap_or_else(|| "Classes".to_string());
    let materials_folder = folder("materials").unwrap_or_else(|| "Lesson materials".to_string());

    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let collaboration_enabled = enabled_groups.iter().any(|group| group == "collaboration");
    if collaboration_enabled {
        for asset in &bundle.assets {
            upsert_original(&mut conn, run.id, asset)?;
        }
        upsert_drive_object(&mut conn, run.id, &team_folder, &brief_asset.filename, "collaboration", &brief_asset.bytes, Some(&brief_asset.sha256), replace_unedited)?;
        upsert_drive_object(&mut conn, run.id, &cases_folder, &tracker_asset.filename, "collaboration", &tracker_asset.bytes, Some(&tracker_asset.sha256), replace_unedited)?;
        upsert_drive_object(&mut conn, run.id, &cases_folder, &request_asset.filename, "collaboration", mapped_eml.as_bytes(), Some(&request_asset.sha256), replace_unedited)?;
        let mapped_ics = mapped_text(&String::from_utf8_lossy(&meeting_asset.bytes), template, run.id);
        upsert_drive_object(&mut conn, run.id, &meetings_folder, &meeting_asset.filename, "collaboration", mapped_ics.as_bytes(), Some(&meeting_asset.sha256), replace_unedited)?;
        let mut source_csv = String::from("Work area,Planned,Checked,Pending,Owner\n");
        for row in &review_rows {
            source_csv.push_str(&format!(
                "{},{},{},{},{}\n",
                row.get("item").and_then(Value::as_str).unwrap_or(""),
                row.get("planned").and_then(Value::as_i64).unwrap_or(0),
                row.get("checked").and_then(Value::as_i64).unwrap_or(0),
                row.get("pending").and_then(Value::as_i64).unwrap_or(0),
                role_name(row.get("owner").and_then(Value::as_str).unwrap_or("review"))
            ));
        }
        let quotation_name = format!("{} quotation.csv", template.case_id);
        let quotation_csv = format!(
            "Quote,Item,Amount\n{}-Q1,{} services,1200.00\n{}-Q2,Training materials,450.00\n",
            template.case_id, template.company, template.case_id
        );
        let archive_name = format!("{} prior-version.txt", template.case_id);
        let archive_text = format!(
            "Company: {}\nCase: {}\nReference date: {}\nLocale: {}\nFictional archived snapshot.\n",
            template.company, template.case_id, run.reference_date, run.locale
        );
        upsert_drive_object(&mut conn, run.id, &commercial_folder, &quotation_name, "collaboration", quotation_csv.as_bytes(), None, replace_unedited)?;
        upsert_drive_object(&mut conn, run.id, &archive_folder, &archive_name, "collaboration", archive_text.as_bytes(), None, replace_unedited)?;
        if run.template_id == "education" {
            let attendance_name = format!("{} attendance.csv", template.case_id);
            upsert_drive_object(&mut conn, run.id, &classes_folder, &attendance_name, "collaboration", source_csv.as_bytes(), None, replace_unedited)?;
            let materials_name = format!("{} lesson-materials.csv", template.case_id);
            let materials = format!("Material,Filename\nBrief,{}\nTracker,{}\n", brief_asset.filename, tracker_asset.filename);
            upsert_drive_object(&mut conn, run.id, &materials_folder, &materials_name, "collaboration", materials.as_bytes(), None, replace_unedited)?;
        }
    }

    let folder_index: Vec<Value> = labels
        .iter()
        .map(|(key, label)| json!({"key": key, "name": label}))
        .collect();
    let tracker_record = json!({
        "title": tracker_asset.filename,
        "file_path": format!("{cases_folder}/{}", tracker_asset.filename),
        "workbook_kind": "daily_review",
        "rows": review_rows.clone(),
        "totals": {"planned": total_planned, "checked": total_checked, "pending": total_pending},
        "cell_map": {"planned_col": "D", "checked_col": "E", "pending_col": "F", "ratio_col": "G", "total_row": 11},
        "decision_due_at": due_at,
        "version": 1,
        "sample": true
    });

    let folder_index_ref: &[Value] = &folder_index;
    let ctx = SeedContext {
        run,
        template,
        locale: &locale,
        brief_asset,
        tracker_asset,
        request_asset,
        meeting_asset,
        task_title: &task_title,
        task_context: &task_context,
        task_request: &task_request,
        request_subject: &request_subject,
        parsed_request: &parsed_request,
        parsed_meeting: &parsed_meeting,
        review_rows: &review_rows,
        total_planned,
        total_checked,
        total_pending,
        previous_date: &previous_date,
        due_at: &due_at,
        meeting_start: &meeting_start,
        meeting_end: &meeting_end,
        next_start: &next_start,
        next_end: &next_end,
        learner_addr: &learner_addr,
        operations_addr: &operations_addr,
        review_addr: &review_addr,
        communications_addr: &communications_addr,
        service_addr: &service_addr,
        team_folder: &team_folder,
        cases_folder: &cases_folder,
        folder_index: folder_index_ref,
        tracker_record: &tracker_record,
        base: &base,
        roles: &roles,
    };
    seed_app_records(&mut conn, &enabled_groups, &ctx, replace_unedited)?;
    drop(conn);
    refresh_analytics(pool, run.id)?;
    Ok(())
}

pub(crate) fn null_owner() -> Option<Uuid> {
    None
}
