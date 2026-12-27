//! App-record dispatch for sample workday seeding (#4244).

use diesel::prelude::*;
use serde_json::json;

use super::workday_model::localized;
use super::workday_store_seed::{localized_fixture_items, upsert_record};
use super::workday_store_seed_context::SeedContext;
use super::workday_store_seed_collab::seed_collaboration_app;
use super::workday_store_seed_work::seed_work_app;

pub(crate) fn seed_app_records(
    conn: &mut PgConnection,
    enabled_groups: &[String],
    ctx: &SeedContext<'_>,
    replace_unedited: bool,
) -> Result<(), String> {
    let catalog = super::catalog::catalog().map_err(str::to_string)?;
    let run = ctx.run;
    let template = ctx.template;
    let locale = ctx.locale;
    for group_id in enabled_groups {
        let Some(apps) = catalog.app_groups.get(group_id) else {
            continue;
        };
        for app_id in apps {
            let app = app_id.as_str();
            let fixture = localized_fixture_items(locale, &run.template_id, group_id);
            let primary_payload = json!({
                "title": localized(locale, &format!("sample-app-{app}"), app),
                "summary": ctx.task_request,
                "context": ctx.task_context,
                "items": fixture,
                "company": template.company,
                "case_id": template.case_id,
                "reference_date": run.reference_date,
                "locale": run.locale,
                "status": "ready",
                "sample": true
            });
            if seed_collaboration_app(conn, ctx, app, group_id, replace_unedited)? {
                continue;
            }
            if seed_work_app(conn, ctx, app, group_id, &primary_payload, replace_unedited)? {
                continue;
            }
            let mut payload = primary_payload.clone();
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("app_id".to_string(), json!(app));
                obj.insert("group_id".to_string(), json!(group_id));
                obj.insert("record_kind".to_string(), json!(format!("{app}.sample")));
                obj.insert("owner_role".to_string(), json!("learner"));
                obj.insert("base".to_string(), ctx.base.clone());
            }
            upsert_record(
                conn,
                run.id,
                app,
                group_id,
                "primary",
                &format!("{app}.sample"),
                &payload,
                None,
                replace_unedited,
            )?;
        }
    }
    Ok(())
}
