use super::*;

pub(crate) fn evictions<'a>(
    sessions: impl Iterator<Item = &'a Session>,
    incoming: &Session,
    limit: usize,
) -> Vec<String> {
    let mut active: Vec<_> = sessions
        .filter(|session| session.user_id == incoming.user_id && session.is_valid())
        .collect();
    let count = active.len().saturating_sub(limit.saturating_sub(1));
    if count == 0 {
        return Vec::new();
    }
    active.sort_by_key(|session| (session.last_accessed_at, session.created_at));
    active
        .into_iter()
        .take(count)
        .map(|session| session.id.clone())
        .collect()
}

impl Default for InMemorySessionStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemorySessionStore {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}
impl SessionStore for InMemorySessionStore {
    async fn create(&self, session: Session) -> Result<()> {
        let mut sessions = self.sessions.write().await;
        if !session.is_valid() || session.id.is_empty() || sessions.contains_key(&session.id) {
            return Err(anyhow!("Invalid or duplicate session"));
        }
        sessions.insert(session.id.clone(), session);
        Ok(())
    }

    async fn create_with_limit(&self, session: Session, limit: usize) -> Result<()> {
        let mut sessions = self.sessions.write().await;
        if limit == 0
            || !session.is_valid()
            || session.id.is_empty()
            || sessions.contains_key(&session.id)
        {
            return Err(anyhow!("Invalid or duplicate session"));
        }
        // Count, evict and insert without releasing the lock. Concurrent
        // managers sharing a store cannot evict the same oldest ID twice.
        for id in evictions(sessions.values(), &session, limit) {
            sessions.remove(&id);
        }
        sessions.insert(session.id.clone(), session);
        Ok(())
    }

    async fn get(&self, session_id: &str) -> Result<Option<Session>> {
        let sessions = self.sessions.read().await;
        Ok(sessions.get(session_id).cloned())
    }

    async fn update(&self, session: &Session) -> Result<()> {
        let mut sessions = self.sessions.write().await;
        let stored = sessions
            .get_mut(&session.id)
            .ok_or_else(|| anyhow!("Session not found"))?;
        stored.check_update(session)?;
        stored.clone_from(session);
        Ok(())
    }

    async fn replace_active(&self, old_id: &str, replacement: Session) -> Result<bool> {
        let mut sessions = self.sessions.write().await;
        if sessions.contains_key(&replacement.id)
            || !sessions
                .get(old_id)
                .is_some_and(|old| old.can_replace_with(&replacement))
        {
            return Ok(false);
        }
        sessions.remove(old_id);
        sessions.insert(replacement.id.clone(), replacement);
        Ok(true)
    }

    async fn delete(&self, session_id: &str) -> Result<()> {
        let mut sessions = self.sessions.write().await;
        sessions.remove(session_id);
        Ok(())
    }

    async fn get_user_sessions(&self, user_id: Uuid) -> Result<Vec<Session>> {
        let sessions = self.sessions.read().await;
        let user_sessions: Vec<Session> = sessions
            .values()
            .filter(|s| s.user_id == user_id)
            .cloned()
            .collect();
        Ok(user_sessions)
    }

    async fn delete_user_sessions(&self, user_id: Uuid) -> Result<usize> {
        let mut sessions = self.sessions.write().await;
        let initial_count = sessions.len();
        sessions.retain(|_, s| s.user_id != user_id);
        let deleted = initial_count - sessions.len();
        Ok(deleted)
    }

    async fn cleanup_expired(&self) -> Result<usize> {
        let mut sessions = self.sessions.write().await;
        let initial_count = sessions.len();
        sessions.retain(|_, s| !s.is_expired());
        let cleaned = initial_count - sessions.len();
        Ok(cleaned)
    }
}
