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
