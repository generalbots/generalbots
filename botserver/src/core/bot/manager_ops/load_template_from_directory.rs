use super::*;

impl BotManager {
    pub(crate) fn load_template_from_directory(
        &self,
        path: &std::path::Path,
        name: &str,
    ) -> Option<BotTemplate> {
        let metadata_path = path.join("template.toml");
        let description = if metadata_path.exists() {
            std::fs::read_to_string(&metadata_path)
                .ok()
                .and_then(|content| {
                    toml::from_str::<toml::Value>(&content).ok().and_then(|v| {
                        v.get("description")
                            .and_then(|d| d.as_str().map(String::from))
                    })
                })
                .unwrap_or_else(|| format!("Template loaded from {}", name))
        } else {
            format!("Template loaded from {}", name)
        };

        let dialog_dir = path.join(format!("{}.gbdialog", name));
        let dialogs = if dialog_dir.exists() {
            std::fs::read_dir(&dialog_dir)
                .ok()
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| e.path().extension().is_some_and(|ext| ext == "bas"))
                        .filter_map(|e| {
                            let file_name = e.file_name().to_string_lossy().to_string();
                            let content = std::fs::read_to_string(e.path()).ok()?;
                            Some(DialogFile {
                                name: file_name,
                                content,
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or(Default::default())
        } else {
            Vec::new()
        };

        let preview_image = ["preview.png", "preview.jpg", "preview.svg"]
            .iter()
            .map(|f| path.join(f))
            .find(|p| p.exists())
            .and_then(|p| p.to_str().map(String::from));

        Some(BotTemplate {
            name: name.to_string(),
            display_name: name.to_string(),
            description,
            category: "Custom".to_string(),
            dialogs,
            files: Vec::new(),
            preview_image,
        })
    }

    pub(crate) fn get_org_slug_from_db(&self, conn: &DbPool, org_id: Uuid) -> String {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to get database connection for org lookup: {}", e);
                return "default".to_string();
            }
        };

        let result = organizations::table
            .filter(organizations::org_id.eq(org_id))
            .select(organizations::slug)
            .first::<String>(&mut db_conn)
            .optional();

        match result {
            Ok(Some(slug)) => {
                debug!("Found org slug '{}' for org_id {}", slug, org_id);
                slug
            }
            Ok(None) => {
                debug!("No org found for org_id {}, using 'default'", org_id);
                "default".to_string()
            }
            Err(e) => {
                warn!("Database error looking up org {}: {}", org_id, e);
                "default".to_string()
            }
        }
    }

    pub(crate) async fn create_otterio_bucket(
        &self,
        bucket_name: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Creating OtterIO bucket: {}", bucket_name);

        let bucket_arg = format!("local/{}", bucket_name);
        if let Ok(cmd) = SafeCommand::new("oc")
            .and_then(|c| c.arg("mb"))
            .and_then(|c| c.arg(&bucket_arg))
            .and_then(|c| c.arg("--ignore-existing"))
        {
            match cmd.execute_async().await {
                Ok(result) => {
                    if !result.status.success() {
                        let stderr = String::from_utf8_lossy(&result.stderr);
                        if !stderr.contains("already exists") {
                            warn!("Bucket creation warning: {}", stderr);
                        }
                    }
                }
                Err(e) => error!("Failed to create bucket: {}", e),
            }
        }
        Ok(())
    }

    pub(crate) async fn apply_template(
        &self,
        bucket: &str,
        template_name: &str,
        bot_name: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!(
            "Applying template '{}' to bucket '{}'",
            template_name, bucket
        );

        let templates = self.templates.read().await;
        let template = templates
            .get(template_name)
            .ok_or_else(|| format!("Template not found: {}", template_name))?;

        for file in &template.files {
            let content = file.content.replace("{{botname}}", bot_name);
            self.upload_file(bucket, &file.path, content.as_bytes())
                .await?;
        }

        info!(
            "Applied template '{}' ({} files)",
            template_name,
            template.files.len()
        );
        Ok(())
    }

    pub(crate) async fn create_default_structure(
        &self,
        bucket: &str,
        bot_name: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Creating default structure in bucket: {}", bucket);

        let dirs = [
            format!("{}.gbdialog/", bot_name),
            format!("{}.gbkb/", bot_name),
            format!("{}.gbot/", bot_name),
        ];

        for dir in &dirs {
            self.upload_file(bucket, dir, b"").await?;
        }

        let start_script = format!(
            r#"REM {} - Start Script
TALK "Hello! I'm {}. How can I help you?"
HEAR user_input
response = LLM "Respond helpfully to: " + user_input
TALK response
"#,
            bot_name, bot_name
        );

        self.upload_file(
            bucket,
            &format!("{}.gbdialog/start.bas", bot_name),
            start_script.as_bytes(),
        )
        .await?;

        info!("Default structure created");
        Ok(())
    }

    async fn upload_file(
        &self,
        bucket: &str,
        path: &str,
        content: &[u8],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        debug!("Uploading to {}/{}", bucket, path);

        let temp_file = std::env::temp_dir().join(format!("upload_{}", Uuid::new_v4()));
        std::fs::write(&temp_file, content)?;
        let temp_str = temp_file.to_string_lossy();

        let dest_path = format!("local/{bucket}/{path}");
        if let Ok(cmd) = SafeCommand::new("oc")
            .and_then(|c| c.arg("cp"))
            .and_then(|c| c.arg(temp_str.as_ref()))
            .and_then(|c| c.arg(&dest_path))
        {
            if let Err(e) = cmd.execute_async().await {
                warn!("template upload failed: {e}");
            }
        }

        if let Err(e) = std::fs::remove_file(&temp_file) {
            warn!("template upload temp cleanup failed: {e}");
        }
        Ok(())
    }

    pub async fn get_templates(&self) -> Vec<BotTemplate> {
        let templates = self.templates.read().await;
        templates.values().cloned().collect()
    }

    pub async fn get_bot(&self, bot_id: Uuid) -> Option<BotConfig> {
        let cache = self.bots_cache.read().await;
        cache.get(&bot_id).cloned()
    }

    pub async fn get_bot_by_name(&self, org_slug: &str, bot_name: &str) -> Option<BotConfig> {
        let cache = self.bots_cache.read().await;
        cache
            .values()
            .find(|b| b.org_slug == org_slug && b.name == bot_name)
            .cloned()
    }

    pub async fn list_bots(&self, org_id: Uuid) -> Vec<BotConfig> {
        let cache = self.bots_cache.read().await;
        cache
            .values()
            .filter(|b| b.org_id == org_id)
            .cloned()
            .collect()
    }

    pub async fn delete_bot(
        &self,
        bot_id: Uuid,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let bot = self.get_bot(bot_id).await.ok_or("Bot not found")?;
        info!("Deleting bot: {} ({})", bot.name, bot_id);

        let bucket_path = format!("local/{}", bot.bucket);
        if let Ok(cmd) = SafeCommand::new("oc")
            .and_then(|c| c.arg("rm"))
            .and_then(|c| c.arg("--recursive"))
            .and_then(|c| c.arg("--force"))
            .and_then(|c| c.arg(&bucket_path))
        {
            if let Err(e) = cmd.execute_async().await {
                warn!("bot bucket cleanup during deletion failed: {e}");
            }
        }

        {
            let mut cache = self.bots_cache.write().await;
            cache.remove(&bot_id);
        }

        info!("Bot deleted: {}", bot_id);
        Ok(())
    }
}
pub fn get_default_bot() -> (String, String) {
    ("default".to_string(), "Default Bot".to_string())
}
/// Pure tenant-scope predicate for `GET /api/bot/config` (#3639).
///
/// Mirrors the sibling `GET /api/bots/{bot_id}/config`: a bot's configuration
/// is readable by a platform/tenant admin, when the bot is public, or when the
/// bot's organization is one of the caller's verified organizations. Kept pure
/// so the cross-tenant rule can be tested without a database.
fn bot_config_in_scope(
    is_public: bool,
    bot_org_id: Uuid,
    caller_org_ids: &[Uuid],
    privileged: bool,
) -> bool {
    is_public || privileged || caller_org_ids.contains(&bot_org_id)
}

fn bot_config_error(status: axum::http::StatusCode, code: &str) -> crate::security::ResponseError {
    crate::security::ResponseError::new(
        (status, axum::Json(serde_json::json!({ "error": code }))).into_response(),
    )
}

pub async fn get_bot_config(
    axum::extract::State(state): axum::extract::State<Arc<botcore::shared::state::AppState>>,
    axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
    req: axum::extract::Request,
) -> Result<axum::Json<serde_json::Value>, crate::security::ResponseError> {
    use crate::security::auth_api::types::AuthenticatedUser;
    use crate::security::user_role::{resolve_user_role_for_bot, ROLE_ADMIN};
    use botcore::shared::models::schema::bots;

    // #3639 — this endpoint used to be anonymous and accepted any `bot_name`.
    // Authentication is now required; the tenant check below authorizes the
    // caller against the bot's own organization before any value is read.
    let Some(user) = req.extensions().get::<AuthenticatedUser>() else {
        return Err(bot_config_error(
            axum::http::StatusCode::UNAUTHORIZED,
            "authentication_required",
        ));
    };
    let is_desktop_local = user
        .metadata
        .get("desktop_local")
        .is_some_and(|value| value == "true");
    if !user.is_authenticated() && !is_desktop_local {
        return Err(bot_config_error(
            axum::http::StatusCode::UNAUTHORIZED,
            "authentication_required",
        ));
    }

    let mut conn = state.conn.get().map_err(|e| {
        log::error!("DB connection error in get_bot_config: {}", e);
        crate::security::boxed_error(
            crate::security::error_sanitizer::SafeErrorResponse::internal_error(),
        )
    })?;

    let Some(name) = params.get("bot_name") else {
        return Ok(axum::Json(serde_json::json!({})));
    };

    // One lookup supplies everything the scope check needs. An unknown bot and
    // a foreign bot are deliberately indistinguishable to the caller.
    let bot: Option<(Uuid, Uuid, bool)> = bots::table
        .filter(bots::name.eq(name))
        .select((bots::id, bots::org_id, bots::is_public))
        .first(&mut conn)
        .optional()
        .map_err(|e| {
            log::error!("get_bot_config bot lookup failed: {e}");
            crate::security::boxed_error(
                crate::security::error_sanitizer::SafeErrorResponse::internal_error(),
            )
        })?;
    let Some((bot_id, bot_org_id, is_public)) = bot else {
        return Err(bot_config_error(
            axum::http::StatusCode::NOT_FOUND,
            "bot_not_found",
        ));
    };
    drop(conn);

    let privileged = is_desktop_local
        || resolve_user_role_for_bot(&state.conn, user.user_id, bot_id, None) == ROLE_ADMIN;
    let mut conn = state.conn.get().map_err(|e| {
        log::error!("DB connection error in get_bot_config: {}", e);
        crate::security::boxed_error(
            crate::security::error_sanitizer::SafeErrorResponse::internal_error(),
        )
    })?;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    let caller_org_ids: Vec<Uuid> = if is_public || privileged {
        Vec::new()
    } else {
        match diesel::sql_query("SELECT org_id FROM user_organizations WHERE user_id = $1")
            .bind::<diesel::sql_types::Uuid, _>(user.user_id)
            .load::<OrgRow>(&mut conn)
        {
            Ok(rows) => rows.into_iter().map(|row| row.org_id).collect(),
            Err(e) => {
                // Fail closed: a membership lookup failure never grants scope.
                log::error!("get_bot_config scope lookup failed: {e}");
                return Err(crate::security::boxed_error(
                    crate::security::error_sanitizer::SafeErrorResponse::internal_error(),
                ));
            }
        }
    };

    if !bot_config_in_scope(is_public, bot_org_id, &caller_org_ids, privileged) {
        return Err(bot_config_error(
            axum::http::StatusCode::FORBIDDEN,
            "forbidden",
        ));
    }

    let cfg = botcore::config::ConfigManager::new(state.conn.clone());
    let map: HashMap<String, String> = cfg
        .get_all_config(&bot_id)
        .into_iter()
        // #3639 — the ad-hoc substring list missed keys such as
        // `embedding-key` or `vibe-llm-<agent>-key`. Use the same whole-word
        // credential rule that routes values to Vault.
        .filter(|(key, _)| !botsecurity_crypto::secrets::is_sensitive_key(key))
        .collect();

    let mut map = map;
    map.insert(
        "is_public".to_string(),
        if is_public { "true" } else { "false" }.to_string(),
    );

    Ok(axum::Json(
        serde_json::to_value(&map).unwrap_or(Default::default()),
    ))
}

#[cfg(test)]
mod bot_config_scope_tests {
    use super::bot_config_in_scope;
    use uuid::Uuid;

    #[test]
    fn a_foreign_private_bot_is_not_visible() {
        let caller_org = Uuid::new_v4();
        let bot_org = Uuid::new_v4();
        assert!(!bot_config_in_scope(false, bot_org, &[caller_org], false));
    }

    #[test]
    fn a_bot_of_the_callers_organization_is_visible() {
        let org = Uuid::new_v4();
        assert!(bot_config_in_scope(false, org, &[org], false));
    }

    #[test]
    fn public_bots_and_privileged_admins_are_visible() {
        let bot_org = Uuid::new_v4();
        assert!(bot_config_in_scope(true, bot_org, &[], false));
        assert!(bot_config_in_scope(false, bot_org, &[], true));
    }
}
