//! Serialize admission across workers without a long-lived distributed lock.
//! A rotation also changes the account marker, so a selected eviction cannot
//! silently miss a session that just received a new ID.

use super::*;
use crate::session::evictions;

fn version_key(session: &Session) -> String {
    format!("auth:session-version:{}", session.user_id)
}

pub(super) fn mark_change(transaction: &mut redis::Pipeline, session: &Session, ttl: i64) {
    transaction
        .cmd("SET")
        .arg(version_key(session))
        .arg(uuid::Uuid::new_v4().to_string())
        .arg("PX")
        .arg(ttl)
        .ignore();
}

impl RedisSessionStore {
    pub(super) async fn admit(&self, session: Session, limit: Option<usize>) -> Result<()> {
        let key = self.session_key(&session.id);
        if !is_session_key(&key) || !session.is_valid() || limit == Some(0) {
            return Err(anyhow!("Invalid session or concurrency limit"));
        }
        let value = serde_json::to_string(&session)?;
        let mut conn = self
            .client
            .get_multiplexed_async_connection()
            .await
            .map_err(|_| anyhow!("Redis session connection failed"))?;
        for _ in 0..4 {
            redis::cmd("WATCH")
                .arg(version_key(&session))
                .arg(&key)
                .query_async::<()>(&mut conn)
                .await
                .map_err(|_| anyhow!("Failed to watch session admission"))?;
            if redis::cmd("EXISTS")
                .arg(&key)
                .query_async::<bool>(&mut conn)
                .await
                .map_err(|_| anyhow!("Failed to check session identity"))?
            {
                return Err(anyhow!("Duplicate session"));
            }
            let mut transaction = redis::pipe();
            transaction.atomic();
            if let Some(limit) = limit {
                let existing = self.get_user_sessions(session.user_id).await?;
                let victims: Vec<_> = evictions(existing.iter(), &session, limit)
                    .iter()
                    .map(|id| self.session_key(id))
                    .collect();
                if !victims.is_empty() {
                    transaction.cmd("DEL").arg(victims).ignore();
                }
            }
            let ttl = session_ttl_ms(&session)?;
            mark_change(&mut transaction, &session, ttl);
            let result: Option<(String,)> = transaction
                .cmd("SET")
                .arg(&key)
                .arg(&value)
                .arg("PX")
                .arg(ttl)
                .query_async(&mut conn)
                .await
                .map_err(|_| anyhow!("Failed to commit session admission"))?;
            if result.is_some() {
                return Ok(());
            }
            // Redis aborted EXEC. Recompute the eviction set from a fresh scan.
        }
        Err(anyhow!("Concurrent session admission did not settle"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionConfig;

    #[test]
    fn admission_marker_is_shared_by_owner_and_excluded_from_session_scans() {
        let config = SessionConfig::default();
        let first = Session::new(uuid::Uuid::new_v4(), &config);
        let second = Session::new(first.user_id, &config);
        let other = Session::new(uuid::Uuid::new_v4(), &config);
        assert_eq!(version_key(&first), version_key(&second));
        assert_ne!(version_key(&first), version_key(&other));
        assert!(!is_session_key(&version_key(&first)));
        assert!(!version_key(&first).contains(&first.id));
    }
}
