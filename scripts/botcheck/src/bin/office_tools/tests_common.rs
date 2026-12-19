//! Shared temporary-directory and fixture helpers for the Rust port tests.

use crate::core::SOURCE_MARKERS;
use crate::codec::now_epoch;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    pub fn new() -> Result<Self, String> {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "office-tools-test-{}-{}-{}",
            std::process::id(),
            now_epoch(),
            id
        ));
        fs::create_dir_all(&path).map_err(|error| error.to_string())?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn clean_build() -> Value {
    json!({"revision": "abc1234", "dirty": false})
}

pub fn seed_source(root: &Path) -> Result<(), String> {
    for (relative, markers) in SOURCE_MARKERS.iter() {
        let path = root.join(*relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&path, format!("{}\n", markers.join("\n"))).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn control_record(evidence: &Value) -> Value {
    json!({
        "schema": "control-evidence-v1",
        "issue": 3721,
        "control": "protected Office artifact key lifecycle",
        "build": clean_build(),
        "owner": "security-lead",
        "status": "pass",
        "method": "scripts/office_key_lifecycle_3721.py --run --write-evidence",
        "evidence_ref": "private:security/3721/key-lifecycle",
        "reviewed_at": "2026-12-15T00:00:00Z",
        "drill_digest": evidence.get("journal").and_then(|journal| journal.get("head")).cloned().unwrap_or(Value::Null),
    })
}

pub fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}
