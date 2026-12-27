//! Reusable local fixtures. Never reset a password or adopt an existing identity.
use super::{env_path, field_string, post, random_password};
use serde_json::{json, Value};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub(super) fn private_cache(stack: &Path) -> Result<PathBuf, String> {
    let directory = fs::metadata(stack.join("conf/directory")).map_err(|e| e.to_string())?;
    let home = env_path("HOME")?;
    let owner = fs::metadata(&home).map_err(|e| e.to_string())?.uid();
    let cache = home.join(".cache/vibe/tmp").join(format!(
        "gb-uat-{}-{}",
        directory.dev(),
        directory.ino()
    ));
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&cache)
        .map_err(|e| format!("create private UAT cache: {e}"))?;
    let meta = fs::symlink_metadata(&cache).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o077 != 0 {
        return Err("UAT cache must be an owner-only directory".into());
    }
    Ok(cache)
}

pub(super) fn load_or_create(cache: &Path, name: &str, token: &str) -> Result<Value, String> {
    let alias = name.to_ascii_lowercase();
    let path = cache.join(format!("{alias}.json"));
    if path.try_exists().map_err(|e| e.to_string())? {
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.mode() & 0o077 != 0 || meta.len() > 4096 {
            return Err(format!("Unsafe UAT account file for {name}"));
        }
        let user: Value = serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|_| format!("Invalid local UAT record for {name}"))?;
        let email = field_string(&user, "email")?;
        if !email.starts_with(&format!("{alias}-")) || !email.ends_with("@example.test") {
            return Err(format!("Unexpected UAT identity for {name}"));
        }
        println!("{name}: reused private local fixture");
        return Ok(user);
    }
    let mut bytes = [0u8; 8];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| e.to_string())?;
    let username = format!("{alias}-{:016x}", u64::from_le_bytes(bytes));
    let email = format!("{username}@example.test");
    let password = random_password()?;
    let user = post(
        token,
        "users/human",
        &json!({
            "username": username,
            "profile": {"givenName": name, "familyName": "UAT"},
            "email": {"email": email, "isVerified": true},
            "password": {"password": password, "changeRequired": false}
        }),
    )?;
    let id = field_string(&user, "userId")?;
    let account = json!({"email": email, "password": password, "userId": id});
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("create {name} UAT record: {e}"))?;
    file.write_all(account.to_string().as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("save {name} UAT record: {e}"))?;
    println!("{name}: created disposable local fixture");
    Ok(account)
}
