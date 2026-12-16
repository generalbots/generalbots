use super::*;

/// #2547 — resolve the owning org from the bot when a chat session is created.
/// There is deliberately no global/default-bot fallback: an unknown bot simply
/// leaves the session unscoped, which degrades to the legacy cache key.
pub fn org_id_for_bot(pool: &botlib::db_pool::DbPool, bot_id: Uuid) -> Option<Uuid> {
    let mut conn = pool.get().ok()?;
    crate::schema::bots::table
        .filter(crate::schema::bots::id.eq(bot_id))
        .select(crate::schema::bots::org_id)
        .first::<Uuid>(&mut conn)
        .ok()
}

impl SessionManager {
    /// #2547 — read the org persisted at session creation. `None` for rows
    /// created before the field existed; callers fall back to legacy keys.
    #[cfg(feature = "cache")]
    fn session_org_id(&self, session_id: &Uuid) -> Option<Uuid> {
        let mut conn = self.pool.get().ok()?;
        let data: Option<serde_json::Value> = user_sessions::table
            .filter(user_sessions::id.eq(*session_id))
            .select(user_sessions::data)
            .first(&mut conn)
            .ok()?;
        data?
            .get("org_id")?
            .as_str()
            .and_then(|value| Uuid::parse_str(value).ok())
    }

    pub fn new(
        pool: Pool<ConnectionManager<PgConnection>>,
        #[cfg(feature = "cache")] redis_client: Option<Arc<Client>>,
    ) -> Self {
        let master_key = load_master_encryption_key();
        Self {
            pool,
            master_key,
            state: SessionRegistry::default(),
            branch_id: Uuid::nil(),
            #[cfg(feature = "cache")]
            redis: redis_client,
        }
    }

    pub fn with_key(
        pool: Pool<ConnectionManager<PgConnection>>,
        master_key: Vec<u8>,
        #[cfg(feature = "cache")] redis_client: Option<Arc<Client>>,
    ) -> Self {
        Self {
            pool,
            master_key,
            state: SessionRegistry::default(),
            branch_id: Uuid::nil(),
            #[cfg(feature = "cache")]
            redis: redis_client,
        }
    }

    pub fn provide_input(
        &self,
        session_id: Uuid,
        input: String,
    ) -> Result<Option<String>, Box<dyn Error + Send + Sync>> {
        botlog::safe_trace!(
            "SessionManager.provide_input called for session {}",
            session_id
        );
        // Only this conversation's cell is locked; another session's entry is
        // never touched, so a slow turn elsewhere cannot queue this one.
        let cell = self.state.entry(session_id);
        match cell.lock() {
            Ok(mut sess) => sess.data = input,
            Err(poisoned) => poisoned.into_inner().data = input,
        }
        self.state.waiting().remove(&session_id);
        Ok(Some("user_input".to_string()))
    }

    pub fn mark_waiting(&self, session_id: Uuid) {
        self.state.waiting().insert(session_id);
    }

    pub fn get_session_by_id(
        &self,
        session_id: Uuid,
    ) -> Result<Option<UserSession>, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let result = user_sessions::table
            .filter(user_sessions::id.eq(session_id))
            .first::<UserSession>(&mut conn)
            .optional()?;
        Ok(result)
    }

    pub fn get_user_session(
        &self,
        uid: Uuid,
        bid: Uuid,
    ) -> Result<Option<UserSession>, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let result = user_sessions::table
            .filter(user_sessions::user_id.eq(uid.to_string()))
            .filter(user_sessions::bot_id.eq(bid))
            .order(user_sessions::created_at.desc())
            .first::<UserSession>(&mut conn)
            .optional()?;
        Ok(result)
    }

    pub fn get_or_create_user_session(
        &self,
        uid: Uuid,
        bid: Uuid,
        session_title: &str,
    ) -> Result<Option<UserSession>, Box<dyn Error + Send + Sync>> {
        if let Some(existing) = self.get_user_session(uid, bid)? {
            return Ok(Some(existing));
        }
        self.create_session(uid, bid, session_title).map(Some)
    }

    pub fn get_or_create_anonymous_user(
        &self,
        uid: Option<Uuid>,
    ) -> Result<Uuid, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let user_id = uid.unwrap_or_else(Uuid::new_v4);
        let user_exists: Option<Uuid> = users::table
            .filter(users::id.eq(user_id))
            .select(users::id)
            .first(&mut conn)
            .optional()?;
        if user_exists.is_none() {
            let now = Utc::now();
            diesel::insert_into(users::table)
                .values((
                    users::id.eq(user_id),
                    users::username.eq(format!("guest_{}", &user_id.to_string()[..8])),
                    users::email.eq(format!(
                        "guest_{}@anonymous.local",
                        &user_id.to_string()[..8]
                    )),
                    users::password_hash.eq(""),
                    users::is_active.eq(true),
                    users::created_at.eq(now),
                    users::updated_at.eq(now),
                ))
                .execute(&mut conn)?;
        }
        Ok(user_id)
    }

    pub fn create_session(
        &self,
        uid: Uuid,
        bid: Uuid,
        session_title: &str,
    ) -> Result<UserSession, Box<dyn Error + Send + Sync>> {
        self.create_session_with_id(Uuid::new_v4(), uid, bid, session_title)
    }

    pub fn create_session_with_id(
        &self,
        session_id: Uuid,
        uid: Uuid,
        bid: Uuid,
        _session_title: &str,
    ) -> Result<UserSession, Box<dyn Error + Send + Sync>> {
        let verified_uid = self.get_or_create_anonymous_user(Some(uid))?;
        let mut conn = self.pool.get()?;
        let now = Utc::now();
        // #2547 — persist the org with the session. `data` is the existing
        // nullable JSON column; a bot with no org leaves it NULL, which older
        // sessions also have, so both degrade to `None` on read.
        let session_data = org_id_for_bot(&self.pool, bid)
            .map(|org| serde_json::json!({ "org_id": org.to_string() }));
        let inserted: UserSession = diesel::insert_into(user_sessions::table)
            .values((
                user_sessions::id.eq(session_id),
                user_sessions::branch_id.eq(self.branch_id),
                user_sessions::bot_id.eq(bid),
                user_sessions::session_id.eq(session_id.to_string()),
                user_sessions::user_id.eq(verified_uid.to_string()),
                user_sessions::data.eq(session_data),
                user_sessions::created_at.eq(now),
                user_sessions::updated_at.eq(now),
            ))
            .returning(UserSession::as_returning())
            .get_result(&mut conn)
            .map_err(|e| {
                log::error!("Failed to create session in database: {}", e);
                e
            })?;

        botlog::safe_info!(
            "User {} created resource: session {}",
            verified_uid,
            inserted.id
        );
        Ok(inserted)
    }

    pub fn get_or_create_session_by_id(
        &self,
        session_id: Uuid,
        uid: Uuid,
        bid: Uuid,
        session_title: &str,
    ) -> Result<UserSession, Box<dyn Error + Send + Sync>> {
        if let Ok(Some(existing)) = self.get_session_by_id(session_id) {
            // #3572 — the id is client-supplied on `/api/auth`; a row with
            // this primary key may belong to a different account. Handing it
            // back would leak that conversation. Reuse it only for the same
            // owner and mint a fresh id otherwise (reusing `session_id` here
            // would collide with the existing primary key).
            let owner = Uuid::parse_str(&existing.user_id).ok();
            if super::session_owned_by(owner, uid) {
                return Ok(existing);
            }
            botlog::safe_warn!(
                "Refusing session {} owned by another user; minting a new session for {}",
                session_id,
                uid
            );
            return self.create_session(uid, bid, session_title);
        }
        self.create_session_with_id(session_id, uid, bid, session_title)
    }

    /// Gives a new conversation a human-readable name from its first user
    /// turn. A title that was already set (automatically or by the user) is
    /// never overwritten, so a later rename wins.
    pub fn ensure_title_from_message(
        &self,
        sess_id: Uuid,
        owner_id: Uuid,
        content: &str,
    ) -> Result<bool, Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let row: Option<(String, String)> = user_sessions::table
            .filter(user_sessions::id.eq(sess_id))
            .select((user_sessions::title, user_sessions::user_id))
            .first::<(String, String)>(&mut conn)
            .optional()?;
        let Some((current, owner)) = row else {
            return Ok(false);
        };
        if owner != owner_id.to_string() || !is_placeholder_title(&current) {
            return Ok(false);
        }
        let title: String = content
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(80)
            .collect();
        if title.trim().is_empty() {
            return Ok(false);
        }
        diesel::update(user_sessions::table.filter(user_sessions::id.eq(sess_id)))
            .set(user_sessions::title.eq(&title))
            .execute(&mut conn)?;
        Ok(true)
    }

    pub fn save_message(
        &self,
        sess_id: Uuid,
        uid: Uuid,
        ro: i32,
        content: &str,
        msg_type: i32,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let mut conn = self.pool.get()?;
        let next_index: i32 = message_history::table
            .filter(message_history::session_id.eq(sess_id))
            .count()
            .get_result::<i64>(&mut conn)
            .unwrap_or(0) as i32;

        let bot_id: Uuid = user_sessions::table
            .filter(user_sessions::id.eq(sess_id))
            .select(user_sessions::bot_id)
            .first(&mut conn)?;
        let key_bytes = derive_scope_key(&self.master_key, "message", &bot_id);
        let encrypted_content =
            encrypt_field(content, &key_bytes).map_err(|e| format!("Encryption failed: {e}"))?;
        // Usage and cost reports aggregate `message_history.token_count`.
        // Nothing populated it, so every deployment reported zero tokens
        // (#1712). A character-based estimate is the only measure available
        // here; it is close enough for budgeting and never invents a model.
        let token_count = i32::try_from(content.chars().count().div_ceil(4)).unwrap_or(i32::MAX);

        diesel::insert_into(message_history::table)
            .values((
                message_history::id.eq(Uuid::new_v4()),
                message_history::session_id.eq(sess_id),
                message_history::user_id.eq(uid),
                message_history::role.eq(ro),
                message_history::content_encrypted.eq(encrypted_content),
                message_history::message_type.eq(msg_type),
                message_history::message_index.eq(next_index),
                message_history::token_count.eq(token_count),
                message_history::created_at.eq(chrono::Utc::now()),
            ))
            .execute(&mut conn)?;
        // The history rail orders conversations by `updated_at`. Without this
        // bump every conversation keeps its creation time, so a session with
        // fresh messages sinks below thousands of untouched tabs.
        diesel::update(user_sessions::table.filter(user_sessions::id.eq(sess_id)))
            .set(user_sessions::updated_at.eq(chrono::Utc::now()))
            .execute(&mut conn)?;
        botlog::safe_trace!(
            "Message saved for session {} with index {}",
            sess_id,
            next_index
        );
        Ok(())
    }

    /// Records the model that produced the latest assistant message so the
    /// usage endpoint can price the tokens it just counted (#1712). The row is
    /// located by the highest message index, which is the reply that was saved
    /// immediately before this call.
    pub fn record_message_model(
        &self,
        sess_id: Uuid,
        model: &str,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        if model.trim().is_empty() {
            return Ok(());
        }
        let mut conn = self.pool.get()?;
        diesel::sql_query(
            "UPDATE message_history SET llm_model = $2 \
             WHERE id = (SELECT id FROM message_history \
                         WHERE session_id = $1 AND role = 2 \
                         ORDER BY message_index DESC LIMIT 1)",
        )
        .bind::<diesel::sql_types::Uuid, _>(sess_id)
        .bind::<diesel::sql_types::Text, _>(model.trim())
        .execute(&mut conn)?;
        Ok(())
    }

    /// Records the engine type and provider on the latest assistant message so
    /// the usage summary can group costs by subscription/api_key/local/free.
    pub fn record_message_engine(
        &self,
        sess_id: Uuid,
        engine: &str,
        provider: &str,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        if engine.trim().is_empty() {
            return Ok(());
        }
        let mut conn = self.pool.get()?;
        diesel::sql_query(
            "UPDATE message_history SET llm_engine = $2, llm_provider = $3 \
             WHERE id = (SELECT id FROM message_history \
                         WHERE session_id = $1 AND role = 2 \
                         ORDER BY message_index DESC LIMIT 1)",
        )
        .bind::<diesel::sql_types::Uuid, _>(sess_id)
        .bind::<diesel::sql_types::Text, _>(engine.trim())
        .bind::<diesel::sql_types::Text, _>(provider.trim())
        .execute(&mut conn)?;
        Ok(())
    }

    pub fn update_session_context(
        &self,
        session_id: &Uuid,
        user_id: &Uuid,
        context_data: String,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        #[cfg(feature = "cache")]
        {
            use redis::Commands;
            // #2547 — org-scoped key plus the legacy key (dual-write) so reads
            // that cannot yet resolve the org still find the value.
            let parts = ["context", &user_id.to_string(), &session_id.to_string()];
            let scoped = botlib::key_utils::scoped_key(self.session_org_id(session_id), &parts);
            let legacy = botlib::key_utils::legacy_key(&parts);
            if let Some(redis_client) = &self.redis {
                let mut conn = redis_client.get_connection()?;
                conn.set::<_, _, ()>(&scoped, &context_data)?;
                if scoped != legacy {
                    conn.set::<_, _, ()>(&legacy, &context_data)?;
                }
            } else {
                warn!("No Redis client configured, context not persisted");
            }
        }
        Ok(())
    }

    pub fn get_session_context_data(
        &self,
        session_id: &Uuid,
        user_id: &Uuid,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        #[cfg(feature = "cache")]
        {
            use redis::Commands;
            // #2547 — prefer the org-scoped key, then the legacy key written by
            // sessions created before the org field existed.
            let org = self.session_org_id(session_id);
            let parts = ["context", &user_id.to_string(), &session_id.to_string()];
            let scoped = botlib::key_utils::scoped_key(org, &parts);
            let legacy = botlib::key_utils::legacy_key(&parts);
            if let Some(redis_client) = &self.redis {
                let conn_option = redis_client
                    .get_connection()
                    .map_err(|e| {
                        warn!("Failed to get Cache connection: {}", e);
                        e
                    })
                    .ok();

                if let Some(mut connection) = conn_option {
                    for base_key in [&scoped, &legacy] {
                        let Ok(Some(context_name)) = connection.get::<_, Option<String>>(base_key)
                        else {
                            continue;
                        };
                        let full_parts = [
                            "context",
                            &user_id.to_string(),
                            &session_id.to_string(),
                            &context_name,
                        ];
                        let full_scoped = botlib::key_utils::scoped_key(org, &full_parts);
                        let full_legacy = botlib::key_utils::legacy_key(&full_parts);
                        for full_key in [&full_scoped, &full_legacy] {
                            if let Ok(Some(context_value)) =
                                connection.get::<_, Option<String>>(full_key)
                            {
                                trace!(
                                    "Retrieved context value from Cache: {} chars",
                                    context_value.len()
                                );
                                return Ok(context_value);
                            }
                        }
                    }
                }
            }
        }
        Ok(String::new())
    }
}

/// Titles that carry no information: the conversation still needs a name.
fn is_placeholder_title(title: &str) -> bool {
    let lowered = title.trim().to_lowercase();
    lowered.is_empty()
        || lowered == "new conversation"
        || lowered == "nova conversa"
        || lowered == "untitled"
        || lowered == "sem título"
}
