use super::*;
use uuid::Uuid;

/// #1289/#1291 — user bots as first-class launcher apps. Every active bot
/// becomes a chat tile (`bot-{slug}`) that opens the Chat window bound to
/// THAT bot via the `bot` deep-link param (chat-init consumes
/// `__gbAppParams__.bot` and calls ChatSwitchBot). Query is best-effort: a
/// DB hiccup degrades to the static catalog only.
pub(super) fn bot_launcher_apps(scope: StoreScope) -> Vec<serde_json::Value> {
    use diesel::prelude::*;
    let pool = match botcore::shared::utils::create_conn() {
        Ok(p) => p,
        Err(e) => {
            log::warn!("apps catalog: bots listing skipped (db: {e})");
            return Vec::new();
        }
    };
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        description: Option<String>,
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("apps catalog: bots listing skipped (pool: {e})");
            return Vec::new();
        }
    };
    // #1296 — the launcher must list only the caller's organization bots,
    // not every active bot across all tenants.
    // Use the same verified cookie or token principal as store mutations.
    let org_filter = (!scope.tenant_id.is_nil()).then_some(scope.tenant_id);
    let branch_filter = (!scope.branch_id.is_nil()).then_some(scope.branch_id);
    // #1386 follow-up — vibe-origin bots (`bots.origin = 'vibe'`, bot-kind
    // Vibe projects) are TEST bots: they are reachable through the Vibe
    // workbench (Run window / Chat button) and /chat/{slug}, never as
    // launcher tiles. Only drive-origin (production) bots are listed.
    let rows: Vec<BotRow> = match (org_filter, branch_filter) {
        (Some(org_id), Some(branch_id)) => diesel::sql_query(
            "SELECT name, description FROM bots \
             WHERE is_active = true AND org_id = $1 AND branch_id = $2 \
             AND (origin = 'drive' OR origin IS NULL) \
             ORDER BY created_at DESC LIMIT 40",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .load(&mut conn)
        .map_or_else(|_| { log::warn!("defaulting after error at {}:{}", file!(), line!()); Default::default() }, |v| v),
        (Some(org_id), None) => {
            // Branch-less tokens see only this org's DEFAULT bots — every
            // other org's bots stay invisible even when 30 rows worldwide
            // are flagged is_default_for_branch.
            diesel::sql_query(
                "SELECT name, description FROM bots \
                 WHERE is_active = true AND org_id = $1 AND is_default_for_branch = true \
                 AND (origin = 'drive' OR origin IS NULL) \
                 ORDER BY created_at DESC LIMIT 40",
            )
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .load(&mut conn)
            .map_or_else(|_| { log::warn!("defaulting after error at {}:{}", file!(), line!()); Default::default() }, |v| v)
        }
        (None, _) => diesel::sql_query(
            "SELECT name, description FROM bots \
             WHERE is_active = true AND id = 'f47ac10b-58cc-4372-a567-0e02b2c3d480'::uuid \
             ORDER BY created_at DESC LIMIT 40",
        )
        .load(&mut conn)
        .map_or_else(|_| { log::warn!("defaulting after error at {}:{}", file!(), line!()); Default::default() }, |v| v),
    };
    rows.into_iter()
        .map(|b| {
            // Slug must be URL/launcher-safe: names like "Helper Bot" would
            // otherwise produce ids with spaces and deep-links that never
            // match the bot's chat route.
            let slug = b
                .name
                .to_lowercase()
                .replace([' ', '_'], "-")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect::<String>();
            json!({
                "id": format!("bot-{slug}"),
                "title": b.name,
                "category": "ai",
                "color": "#84d669",
                "url": "/suite/partials/chat.html",
                "description": b.description.unwrap_or_else(|| format!("Chat with the {} assistant.", b.name)),
                "keywords": format!("bot chat assistant {slug}"),
                "icon": "<rect x=\"4\" y=\"8\" width=\"16\" height=\"12\" rx=\"2\"/><path d=\"M12 8V4M8 4h8\"/><circle cx=\"9\" cy=\"13\" r=\"1\"/><circle cx=\"15\" cy=\"13\" r=\"1\"/>",
                "kind": "app",
                "widget": serde_json::Value::Null,
                "launcher_default": true,
                "enabled": true,
                "compiled": true,
                "available": true,
                "openable": true,
                "open_blocker": serde_json::Value::Null,
                "commands": [],
                "deep_link_params": { "bot": slug },
            })
        })
        .collect()
}
/// #1291 — vibe-published apps as launcher tiles. Every `apps`/`website`
/// project whose publish recorded a launcher entry (`payload.launcher.enabled`)
/// surfaces with id `vibeapp-{project UUID}`; the tile opens the shared Browser
/// window deep-linked to the recorded published URL (falling back to the
/// workspace serve route only for legacy rows). Query is best-effort: a DB hiccup
/// degrades to the static catalog only.
pub(super) fn published_app_launcher_apps(scope: StoreScope) -> Vec<serde_json::Value> {
    let pool = match botcore::shared::utils::create_conn() {
        Ok(p) => p,
        Err(e) => {
            log::warn!("apps catalog: published apps listing skipped (db: {e})");
            return Vec::new();
        }
    };
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("apps catalog: published apps listing skipped (pool: {e})");
            return Vec::new();
        }
    };
    published_rows(&mut conn, scope)
}

/// Resolve the launch target for a published Store tile. The launcher record
/// stores the immutable published URL/revision; only legacy rows without one
/// fall back to the live workspace serve route.
fn published_target_url(project_id: Uuid, launcher: &serde_json::Value) -> String {
    launcher
        .get("url")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("/api/vibe/projects/{project_id}/serve/index.html"))
}

fn published_rows(conn: &mut diesel::PgConnection, scope: StoreScope) -> Vec<serde_json::Value> {
    use diesel::prelude::*;
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct AppRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        project_type: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        framework: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        launcher: serde_json::Value,
    }
    // Never widen a missing branch to all published projects in the org.
    let rows: Vec<AppRow> = diesel::sql_query(
        // The launcher flag is the explicit publish-time opt-in (payload.
        // launcher.enabled); project `status` tracks the VM lifecycle and
        // stays `pending` for proxy-published sites, so it must NOT gate
        // the tile.
        "SELECT id, name, project_type, framework, payload->'launcher' AS launcher \
         FROM vibe_projects \
         WHERE payload->'launcher'->>'enabled' = 'true' \
           AND org_id = $1 AND branch_id = $2 \
         ORDER BY updated_at DESC, id LIMIT 40",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.tenant_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .load(conn)
    .map_or_else(|_| { log::warn!("defaulting after error at {}:{}", file!(), line!()); Default::default() }, |v| v);
    rows.into_iter()
        .map(|a| {
            let slug = a
                .name
                .to_lowercase()
                .replace([' ', '_'], "-")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect::<String>();
            // Launch the recorded published target (proxy URL/deployment),
            // never the mutable development workspace. Legacy launcher rows
            // without a stored URL keep the workspace serve fallback.
            let app_url = published_target_url(a.id, &a.launcher);
            json!({
                // A display slug can collide or change after a rename.
                "id": format!("vibeapp-{}", a.id),
                "title": a.name,
                "category": "dev",
                "color": "#7c3aed",
                "url": "/suite/browser/browser.html",
                "description": format!(
                    "Vibe-published {} app ({}, {}) — click to open.",
                    if a.project_type == "website" { "website" } else { "runtime" },
                    a.framework.as_deref().unwrap_or("static"),
                    a.launcher
                        .get("kind")
                        .and_then(|k| k.as_str())
                        .unwrap_or("app")
                ),
                "keywords": format!("vibe app published {slug}"),
                "icon": "<rect x=\"3\" y=\"4\" width=\"18\" height=\"14\" rx=\"2\"/><path d=\"M8 2v4M16 2v4M3 10h18\"/>",
                "kind": "app",
                "widget": serde_json::Value::Null,
                "launcher_default": true,
                "enabled": true,
                "compiled": true,
                "available": true,
                "openable": true,
                "open_blocker": serde_json::Value::Null,
                "commands": [],
                "deep_link_params": { "url": app_url },
            })
        })
        .collect()
}
/// #1409 — "email is the same as mail": any product-file id spelled `email`
/// is normalized to the canonical `mail` app id, so enabling/hiding email in
/// `.product` behaves exactly as if the user wrote `mail`.
pub(super) fn normalize_email_app_alias(
    mut ids: std::collections::HashSet<String>,
) -> std::collections::HashSet<String> {
    if ids.remove("email") {
        ids.insert("mail".to_string());
    }
    ids
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use diesel::{connection::SimpleConnection, Connection, PgConnection};
    use uuid::Uuid;

    #[test]
    #[ignore = "requires a disposable STORE_TEST_DATABASE_URL"]
    fn published_tiles_are_stable_unique_and_scoped() {
        let url = std::env::var("STORE_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
        let mut conn = PgConnection::establish(&url).expect("connect to test database");
        let scope = StoreScope::new(Uuid::from_u128(1), Uuid::from_u128(2));
        conn.batch_execute(
            r#"CREATE TEMP TABLE vibe_projects(
                id uuid PRIMARY KEY, name text, project_type text, framework text,
                payload jsonb, org_id uuid, branch_id uuid, updated_at int);
            INSERT INTO vibe_projects SELECT lpad(i::text,32,'0')::uuid,
                CASE WHEN i = 1 THEN 'Demo App' ELSE 'Demo_App' END,
                CASE WHEN i = 1 THEN 'website' ELSE 'apps' END, NULL,
                jsonb_build_object('launcher', jsonb_build_object(
                    'enabled', i <> 3,
                    'env', 'test',
                    'url', 'https://published-' || i || '-test.example/',
                    'revision', 'rev-' || i)),
                lpad((CASE WHEN i = 4 THEN '9' ELSE '1' END),32,'0')::uuid,
                lpad((CASE WHEN i = 5 THEN '9' ELSE '2' END),32,'0')::uuid, i
                FROM generate_series(1,5) i;"#,
        )
        .expect("create temporary scoped fixtures");
        let before = published_rows(&mut conn, scope);
        assert_eq!(before.len(), 2);
        assert_ne!(before[0]["id"], before[1]["id"]);
        for (row, n) in before.iter().zip([2, 1]) {
            let project = Uuid::from_u128(n);
            assert_eq!(row["id"], format!("vibeapp-{project}"));
            assert_eq!(
                row["deep_link_params"]["url"],
                format!("https://published-{n}-test.example/")
            );
        }
        // Later development activity/metadata must not replace the published
        // tile target with the live workspace serve route.
        conn.batch_execute(
            "UPDATE vibe_projects SET payload = jsonb_set(payload, '{dev_revision}', '\"dirty-workspace\"')
             WHERE updated_at = 1;",
        )
        .expect("simulate later development edit metadata");
        let dirty = published_rows(&mut conn, scope);
        assert_eq!(
            dirty[0]["deep_link_params"]["url"],
            "https://published-2-test.example/"
        );
        conn.batch_execute(
            "UPDATE vibe_projects SET name = 'Renamed' WHERE updated_at = 2;
             DELETE FROM vibe_projects WHERE updated_at = 1;",
        )
        .expect("rename one project and remove the other");
        let after = published_rows(&mut conn, scope);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0]["id"], before[0]["id"]);
        assert_eq!(
            after[0]["deep_link_params"]["url"],
            "https://published-2-test.example/"
        );
    }

    #[test]
    fn published_tile_launches_recorded_target_when_workspace_changes() {
        let project = Uuid::from_u128(7);
        let published = serde_json::json!({
            "enabled": true,
            "url": "https://demo-test.generalbots.org/",
            "revision": "rev-1",
        });
        let target = published_target_url(project, &published);
        assert_eq!(target, "https://demo-test.generalbots.org/");
        assert!(!target.contains("/serve/"), "published tile must not point at live workspace");
        // A later development marker in the launcher document cannot change
        // the immutable published target.
        let dirty = serde_json::json!({
            "enabled": true,
            "url": "https://demo-test.generalbots.org/",
            "revision": "rev-1",
            "workspace_dirty": true,
            "dev_revision": "dirty-workspace",
        });
        assert_eq!(published_target_url(project, &dirty), target);
        assert_eq!(
            published_target_url(project, &serde_json::json!({"enabled": true})),
            format!("/api/vibe/projects/{project}/serve/index.html")
        );
    }
}
