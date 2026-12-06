use super::*;

/// Strips the `\0GB_META\0{json}` trailer that `message_meta::encode` appends,
/// returning only the visible content. Legacy messages without the trailer pass
/// through unchanged.
pub(super) fn strip_meta_block(content: &str) -> String {
    const SEP: &str = "\0GB_META\0";
    if let Some(pos) = content.find(SEP) {
        content[..pos].trim_end_matches('\n').to_string()
    } else {
        content.to_string()
    }
}

impl SessionManager {
    /// Reads one bounded page of a conversation and decrypts it.
    ///
    /// #3280 — the window is pushed into SQL (`LIMIT`/`OFFSET` over a stable
    /// ordering), so a request for the latest N turns never transfers the whole
    /// conversation, and a long history costs the same as a short one. Rows are
    /// fetched newest-first for the window and reversed for replay, which keeps
    /// the oldest-first order the conversation replay and the history API have
    /// always used. `keep_meta` returns the stored content with its metadata
    /// trailer (the history API decodes reasoning/attachments itself); the
    /// model-facing callers get visible text only (#2562).
    fn read_history_page(
        &self,
        sess_id: Uuid,
        limit: Option<i64>,
        offset: Option<i64>,
        keep_meta: bool,
    ) -> Result<Vec<(String, String, i32)>, Box<dyn Error + Send + Sync>> {
        let page = HistoryPage::new(limit, offset);
        let mut conn = self.pool.get()?;
        let mut rows = message_history::table
            .filter(message_history::session_id.eq(sess_id))
            .order((
                message_history::message_index.desc(),
                message_history::created_at.desc(),
                message_history::id.desc(),
            ))
            .select((
                message_history::role,
                message_history::content_encrypted,
                message_history::message_index,
            ))
            .limit(page.rows)
            .offset(page.skip_rows)
            .load::<(i32, String, i32)>(&mut conn)?;
        rows.reverse();

        let bot_id: Uuid = user_sessions::table
            .filter(user_sessions::id.eq(sess_id))
            .select(user_sessions::bot_id)
            .first(&mut conn)?;
        let key_bytes = derive_scope_key(&self.master_key, "message", &bot_id);

        let mut history: Vec<(String, String, i32)> = Vec::new();
        let mut unreadable = 0usize;
        for (other_role, content, idx) in rows {
            let role_str = match other_role {
                1 => "user".to_string(),
                2 => "assistant".to_string(),
                3 => "system".to_string(),
                9 => "episodic".to_string(),
                _ => "unknown".to_string(),
            };
            // A message encrypted under a previous master key (Vault
            // re-init/re-key) can never be read back. Injecting the ciphertext
            // as history made the model narrate the garbage ("I've received 12
            // encrypted messages"), so the row is dropped instead — the
            // conversation continues without it and the count is reported once.
            match decrypt_field(&content, &key_bytes) {
                Ok(decrypted) => {
                    // The tool-call frame is a control message: the tool's
                    // result is stored as its own assistant turn. Replaying
                    // the raw JSON showed the protocol to the user.
                    if other_role == 2 && decrypted.trim_start().starts_with("{\"__tool_call__\"") {
                        continue;
                    }
                    // #2562 — strip the metadata block (reasoning etc.) so the
                    // model never sees its own reasoning replayed.
                    let visible = strip_meta_block(&decrypted);
                    if visible.trim().is_empty() {
                        continue;
                    }
                    let content = if keep_meta { decrypted } else { visible };
                    history.push((role_str, content, idx));
                }
                Err(_) => unreadable += 1,
            }
        }
        if unreadable > 0 {
            botlog::safe_warn!(
                "read_history_page: {unreadable} message(s) skipped for session {sess_id} \
                 (encrypted under another master key)"
            );
        }
        Ok(history)
    }

    pub fn get_conversation_history(
        &self,
        sess_id: Uuid,
        _uid: Uuid,
        history_limit: Option<i64>,
    ) -> Result<Vec<(String, String)>, Box<dyn Error + Send + Sync>> {
        Ok(self
            .read_history_page(sess_id, history_limit, None, false)?
            .into_iter()
            .map(|(role, content, _index)| (role, content))
            .collect())
    }

    /// Paged variant used by the "show more…" control: `offset` skips that many
    /// most-recent turns before the page is read, in SQL.
    pub fn get_conversation_history_paged(
        &self,
        sess_id: Uuid,
        _uid: Uuid,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<Vec<(String, String)>, Box<dyn Error + Send + Sync>> {
        Ok(self
            .read_history_page(sess_id, limit, offset, false)?
            .into_iter()
            .map(|(role, content, _index)| (role, content))
            .collect())
    }

    /// #2562 — Returns raw decrypted messages (metadata trailers intact) plus
    /// the DB `message_index`. The history API handler decodes reasoning and
    /// attachments itself; the model-facing methods strip metadata.
    pub fn get_conversation_history_raw(
        &self,
        sess_id: Uuid,
        _uid: Uuid,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<Vec<(String, String, i32)>, Box<dyn Error + Send + Sync>> {
        self.read_history_page(sess_id, limit, offset, true)
    }
}

mod page_window;
#[cfg(test)]
mod page_window_tests;
mod paged_raw;
mod session_ops;

use page_window::HistoryPage;
