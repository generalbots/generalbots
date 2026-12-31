//! `projects::deployments` — split from `registry.rs` per the 450-line rule.
//!
//! Deployment history and launcher records live in the `vibe_projects.payload`
//! JSONB document. #3588 records the request → deploy → rollback provenance
//! here; #3589 bounds the derived history so it cannot grow forever.

use diesel::RunQueryDsl;
use uuid::Uuid;

use super::registry::ProjectRegistry;

impl ProjectRegistry {
    /// Append a deployment record to the project payload (deploy history;
    /// consumed by #772 rollback and the UI deployment list).
    ///
    /// #3589 — the history is a *derived* record family and must not grow
    /// forever. The append keeps only the newest
    /// [`MAX_DEPLOYMENT_RECORDS`](crate::retention::MAX_DEPLOYMENT_RECORDS)
    /// entries, in the same atomic UPDATE, oldest first, so a rollback still
    /// finds the previous deployment at the cap.
    pub fn append_deployment(&self, id: Uuid, record: &serde_json::Value) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "UPDATE vibe_projects AS v
             SET payload = jsonb_set(
                   v.payload,
                   '{deployments}',
                   (
                     SELECT COALESCE(jsonb_agg(kept.value ORDER BY kept.ordinality), '[]'::jsonb)
                     FROM (
                       SELECT element.value, element.ordinality
                       FROM jsonb_array_elements(
                              COALESCE(v.payload->'deployments', '[]'::jsonb) || $2::jsonb
                            ) WITH ORDINALITY AS element(value, ordinality)
                       ORDER BY element.ordinality DESC
                       LIMIT $3
                     ) AS kept
                   )
                 ),
                 updated_at = NOW()
             WHERE v.id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Jsonb, _>(record)
        .bind::<diesel::sql_types::BigInt, _>(crate::retention::MAX_DEPLOYMENT_RECORDS as i64)
        .execute(&mut conn)
        .map_err(|e| format!("append deployment: {e}"))?;
        Ok(())
    }

    /// #1160 — Records the desktop launch surface of a published project
    /// (`{enabled, kind: app|widget, at, env}`) in `vibe_projects.payload`
    /// under the `launcher` key. The desktop launcher reads it to auto-pin
    /// apps published with `launcher: true`.
    pub fn set_launcher(&self, id: Uuid, spec: &serde_json::Value) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "UPDATE vibe_projects
             SET payload = jsonb_set(payload, '{launcher}', $2::jsonb),
                 updated_at = NOW()
             WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Jsonb, _>(spec)
        .execute(&mut conn)
        .map_err(|e| format!("set launcher: {e}"))?;
        Ok(())
    }

    /// Only retire the exact launcher observed before the proxy operation.
    pub(crate) fn retire_launcher(
        &self,
        id: Uuid,
        payload: &serde_json::Value,
        target: crate::site_env::SiteEnv,
    ) -> Result<(), String> {
        let Some(launcher) = payload.get("launcher") else {
            return Ok(());
        };
        let env = launcher.get("env").and_then(|v| v.as_str())
            .and_then(crate::site_env::SiteEnv::parse);
        if env != Some(target) {
            return Ok(());
        }
        let mut conn = self.conn()?;
        retire_matching_launcher(&mut conn, id, launcher)
    }

    /// #772 — Deployment history for a project, newest first, optionally
    /// filtered by environment. Reads the `deployments` jsonb array that
    /// `append_deployment` accumulates in `vibe_projects.payload`.
    pub fn list_deployments(
        &self,
        id: Uuid,
        env: Option<&str>,
    ) -> Result<Vec<serde_json::Value>, String> {
        let project = self
            .get(id)?
            .ok_or_else(|| format!("project {id} not found"))?;
        let arr = project
            .payload
            .get("deployments")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_else(Vec::new);
        let mut rows: Vec<serde_json::Value> = arr
            .into_iter()
            .filter(|d| {
                env.map(|e| d.get("env").and_then(|v| v.as_str()) == Some(e))
                    .unwrap_or(true)
            })
            .collect();
        rows.sort_by(|a, b| deploy_at(b).cmp(deploy_at(a)));
        Ok(rows)
    }
}

/// Extract the deployment timestamp (`at` field) for history sorting.
pub(crate) fn deploy_at(v: &serde_json::Value) -> &str {
    v.get("at").and_then(|t| t.as_str()).unwrap_or("")
}

fn retire_matching_launcher(
    conn: &mut diesel::PgConnection,
    id: Uuid,
    launcher: &serde_json::Value,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE vibe_projects SET payload = payload - 'launcher', updated_at = NOW()
         WHERE id = $1 AND payload->'launcher' = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Jsonb, _>(launcher)
    .execute(conn)
    .map(|_| ())
    .map_err(|e| format!("retire launcher: {e}"))
}

#[cfg(test)]
mod launcher_tests {
    use super::*;
    use diesel::{connection::SimpleConnection, Connection, PgConnection};

    #[test]
    #[ignore = "requires a disposable STORE_TEST_DATABASE_URL"]
    fn unpublish_preserves_replacement_launcher_and_deployment_history() {
        let url = std::env::var("STORE_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
        let mut conn = PgConnection::establish(&url).expect("connect to test database");
        conn.batch_execute(
            r#"CREATE TEMP TABLE vibe_projects(id uuid, payload jsonb, updated_at timestamp);
               INSERT INTO vibe_projects VALUES ('00000000-0000-0000-0000-000000000001',
               '{"launcher":{"env":"test","at":2},"deployments":[1,2]}',NOW());"#,
        )
        .expect("create project");
        let id = Uuid::from_u128(1);
        let stale = serde_json::json!({"env":"test","at":1});
        let current = serde_json::json!({"env":"test","at":2});
        retire_matching_launcher(&mut conn, id, &stale).expect("ignore late completion");
        conn.batch_execute("ALTER TABLE vibe_projects ADD CONSTRAINT still_listed
            CHECK (payload ? 'launcher'); ALTER TABLE vibe_projects DROP CONSTRAINT still_listed;")
            .expect("newer publication remains");
        retire_matching_launcher(&mut conn, id, &current).expect("remove current tile");
        retire_matching_launcher(&mut conn, id, &current).expect("retry");
        conn.batch_execute(r#"ALTER TABLE vibe_projects ADD CONSTRAINT history_only
            CHECK (payload = '{"deployments":[1,2]}'::jsonb)"#)
            .expect("only the matching launcher was removed");
    }
}
