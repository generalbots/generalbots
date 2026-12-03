/*****************************************************************************\
|  █████  █████ ██    █ █████ █████   ████  ██      ████   █████ █████  ███ ® |
| ██      █     ███   █ █     ██  ██ ██  ██ ██      ██  █ ██   ██  █   █      |
| ██  ███ ████  █ ██  █ ████  █████  ██████ ██      ████   █   █   █    ██    |
| ██   ██ █     █  ██ █ █     ██  ██ ██  ██ ██      ██  █ ██   ██  █      █   |
|  █████  █████ █   ███ █████ ██  ██ ██  ██ █████   ████   █████   █   ███    |
|                                                                             |
| General Bots Copyright (c) pragmatismo.com.br. All rights reserved.         |
| Licensed under the MIT License.                                             |
|                                                                             |
| This program is free software: you can redistribute it and/or modify        |
| it under the terms of the MIT License.                                      |
|                                                                             |
| The text of the MIT License can be found in the LICENSE file you have       |
| received along with this program.                                           |
|                                                                             |
| This program is distributed in the hope that it will be useful,             |
| but WITHOUT ANY WARRANTY, without even the implied warranty of              |
| MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.                        |
|                                                                             |
| "General Bots" is a registered trademark of pragmatismo.com.br.             |
| The licensing of the program under the MIT License does not imply a         |
| trademark license. Therefore any rights, title and interest in              |
| our trademarks remain entirely with us.                                     |
|                                                                             |
\*****************************************************************************/

use botbasic_types::UserSession;
use botbasic_types::BasicRuntime;
use std::sync::Arc;
use log::trace;
use std::error::Error;

pub async fn execute_read(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    path: &str,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    let client = state.drive_repository().ok_or("S3 client not configured")?;

    let loc = {
        let mut db_conn = state.db_pool().get().map_err(|e| format!("DB error: {e}"))?;
        botbasic_core::utils::bot_drive_location_for(&mut db_conn, user.bot_id)
    };
    let bucket_name = loc.bucket.clone();
    let key = loc
        .checked_key_for(path)
        .map_err(|e| format!("READ rejected path: {e}"))?;

    let data = client
        .get_object(&bucket_name, &key)
        .await
        .map_err(|e| format!("S3 get failed: {e}"))?;

    let content =
        String::from_utf8(data).map_err(|_| "File content is not valid UTF-8")?;

    trace!("READ successful: {} bytes", content.len());
    Ok(content)
}

pub async fn execute_write(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    path: &str,
    content: &str,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    execute_write_bytes(state, user, path, content.as_bytes().to_vec(), None).await
}

/// Write raw bytes to the bot's `.gbdrive`. Used by binary-producing keywords
/// (`GENERATE PDF`) that cannot round-trip through UTF-8.
pub async fn execute_write_bytes(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    path: &str,
    content: Vec<u8>,
    content_type: Option<&str>,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let client = state.drive_repository().ok_or("S3 client not configured")?;

    let loc = {
        let mut db_conn = state.db_pool().get().map_err(|e| format!("DB error: {e}"))?;
        botbasic_core::utils::bot_drive_location_for(&mut db_conn, user.bot_id)
    };
    let bucket_name = loc.bucket.clone();
    let key = loc
        .checked_key_for(path)
        .map_err(|e| format!("WRITE rejected path: {e}"))?;

    let len = content.len();
    client
        .put_object(&bucket_name, &key, content, content_type)
        .await
        .map_err(|e| format!("S3 put failed: {e}"))?;

    trace!("WRITE successful: {len} bytes to {path}");
    Ok(())
}

/// CREATE FILE — create a *new* file in the bot's `.gbdrive`; fails if the
/// object already exists so existing data is never silently overwritten
/// (docs: `CREATE FILE "{path}" WITH {content}`; scripts use `WRITE` to
/// overwrite).
pub async fn execute_create_file(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    path: &str,
    content: &str,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let client = state.drive_repository().ok_or("S3 client not configured")?;

    let loc = {
        let mut db_conn = state.db_pool().get().map_err(|e| format!("DB error: {e}"))?;
        botbasic_core::utils::bot_drive_location_for(&mut db_conn, user.bot_id)
    };
    let bucket_name = loc.bucket.clone();
    let key = loc
        .checked_key_for(path)
        .map_err(|e| format!("CREATE FILE rejected path: {e}"))?;

    if client.object_exists(&bucket_name, &key).await
        .map_err(|e| format!("S3 exists check failed: {e}"))?
    {
        return Err(format!("CREATE FILE failed: object already exists: {key}").into());
    }

    client
        .put_object(&bucket_name, &key, content.as_bytes().to_vec(), Some("text/plain"))
        .await
        .map_err(|e| format!("S3 put failed: {e}"))?;

    trace!("CREATE successful: {} bytes to {path}", content.len());
    Ok(())
}

pub async fn execute_delete_file(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    path: &str,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let client = state.drive_repository().ok_or("S3 client not configured")?;

    let loc = {
        let mut db_conn = state.db_pool().get().map_err(|e| format!("DB error: {e}"))?;
        botbasic_core::utils::bot_drive_location_for(&mut db_conn, user.bot_id)
    };
    let bucket_name = loc.bucket.clone();
    let key = loc
        .checked_key_for(path)
        .map_err(|e| format!("DELETE FILE rejected path: {e}"))?;

    client
        .delete_object(&bucket_name, &key).await
        .map_err(|e| format!("S3 delete failed: {e}"))?;

    trace!("DELETE_FILE successful: {path}");
    Ok(())
}

pub async fn execute_list(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    path: &str,
) -> Result<Vec<String>, Box<dyn Error + Send + Sync>> {
    let client = state.drive_repository().ok_or("S3 client not configured")?;

    let loc = {
        let mut db_conn = state.db_pool().get().map_err(|e| format!("DB error: {e}"))?;
        botbasic_core::utils::bot_drive_location_for(&mut db_conn, user.bot_id)
    };
    let bucket_name = loc.bucket.clone();
    let prefix = loc
        .checked_key_prefix(path)
        .map_err(|e| format!("LIST rejected path: {e}"))?;

    let files: Vec<String> = client
        .list_objects(&bucket_name, Some(&prefix))
        .await
        .map_err(|e| format!("S3 list failed: {e}"))?
        .iter()
        .map(|k| {
            k.strip_prefix(loc.key_prefix.as_str())
                .unwrap_or(k)
                .to_string()
        })
        .collect();

    trace!("LIST successful: {} files", files.len());
    Ok(files)
}
