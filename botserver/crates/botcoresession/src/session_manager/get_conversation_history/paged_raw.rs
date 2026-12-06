use super::*;

/// Conversation queries that are not the replay page itself: listing, titles,
/// counts and rename support. History paging lives in `mod.rs` (#3280).
/// Rows scanned when deriving a conversation title from its first user turn.
const TITLE_SCAN_ROWS: i64 = 20;

impl SessionManager {
    pub fn count_conversation_messages(
        &self,
        sess_id: Uuid,
    ) -> Result<i64, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let count: i64 = message_history::table
            .filter(message_history::session_id.eq(sess_id))
            .count()
            .get_result(&mut conn)?;
        Ok(count)
    }

    pub fn get_first_user_message(
        &self,
        sess_id: Uuid,
    ) -> Result<Option<String>, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        // A conversation can start with an empty control message; keep
        // scanning user turns until one has readable text, otherwise the rail
        // labels every conversation "Conversation · <date>".
        // #3280 — a title only needs the opening turns; cap the scan so a long
        // conversation does not transfer every user row to label a list entry.
        let rows: Vec<String> = message_history::table
            .filter(message_history::session_id.eq(sess_id))
            .filter(message_history::role.eq(1))
            .order(message_history::message_index.asc())
            .select(message_history::content_encrypted)
            .limit(TITLE_SCAN_ROWS)
            .load::<String>(&mut conn)?;
        let bot_id: Uuid = user_sessions::table
            .filter(user_sessions::id.eq(sess_id))
            .select(user_sessions::bot_id)
            .first(&mut conn)?;
        let key_bytes = derive_scope_key(&self.master_key, "message", &bot_id);
        for content in rows {
            match decrypt_field(&content, &key_bytes) {
                Ok(decrypted) if !decrypted.trim().is_empty() => {
                    return Ok(Some(strip_meta_block(&decrypted)));
                }
                Ok(_) => continue,
                // Ciphertext would surface as the session title in the UI; an
                // unreadable title is better than a wall of base64.
                Err(e) => {
                    botlog::safe_warn!(
                        "get_first_user_message: title unreadable for session {sess_id}: {e}"
                    );
                }
            }
        }
        Ok(None)
    }

    pub fn get_user_sessions(
        &self,
        uid: Uuid,
    ) -> Result<Vec<UserSession>, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let sessions = if uid == Uuid::nil() {
            user_sessions::table
                .order(user_sessions::created_at.desc())
                .load::<UserSession>(&mut conn)
                .unwrap_or_else(|_| Vec::new())
        } else {
            user_sessions::table
                .filter(user_sessions::user_id.eq(uid.to_string()))
                .order(user_sessions::created_at.desc())
                .load::<UserSession>(&mut conn)
                .unwrap_or_else(|_| Vec::new())
        };
        Ok(sessions)
    }

    pub fn update_user_id(
        &self,
        session_id: Uuid,
        new_user_id: Uuid,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let updated_count =
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set((
                    user_sessions::user_id.eq(new_user_id.to_string()),
                    user_sessions::updated_at.eq(chrono::Utc::now()),
                ))
                .execute(&mut conn)?;
        if updated_count == 0 {
            botlog::safe_warn!("No session found with ID: {}", session_id);
        } else {
            botlog::safe_trace!("Updated user ID for session: {}", session_id);
        }
        Ok(())
    }

    pub fn active_count(&self) -> usize {
        self.state.active_count()
    }

    pub fn total_count(&self) -> usize {
        if let Ok(mut conn) = self.pool.get() {
            user_sessions::table
                .count()
                .first::<i64>(&mut conn)
                .unwrap_or(0) as usize
        } else {
            0
        }
    }

    pub fn recent_sessions(
        &self,
        hours: i64,
    ) -> Result<Vec<UserSession>, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let since = chrono::Utc::now() - chrono::Duration::hours(hours);
        let sessions = user_sessions::table
            .filter(user_sessions::created_at.gt(since))
            .order(user_sessions::created_at.desc())
            .load::<UserSession>(&mut conn)?;
        Ok(sessions)
    }

    pub fn get_statistics(&self) -> Result<serde_json::Value, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let total = user_sessions::table.count().first::<i64>(&mut conn)?;
        let active = self.state.active_count() as i64;
        let today = chrono::Utc::now().date_naive();
        let today_start = today
            .and_hms_opt(0, 0, 0)
            .unwrap_or_else(|| {
                today
                    .and_hms_opt(0, 0, 1)
                    .unwrap_or_else(|| chrono::NaiveDateTime::default())
            })
            .and_utc();
        let today_count = user_sessions::table
            .filter(user_sessions::created_at.ge(today_start))
            .count()
            .first::<i64>(&mut conn)?;
        Ok(serde_json::json!({
            "total_sessions": total,
            "active_sessions": active,
            "today_sessions": today_count,
            "waiting_for_input": self.state.waiting_count()
        }))
    }
}
