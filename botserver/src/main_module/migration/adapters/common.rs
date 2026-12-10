use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Stable provider identity. The provider and drive identifiers prevent
/// collisions between tenants, drives, and items whose opaque ids overlap.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileDescriptor {
    pub provider: String,
    pub drive_id: String,
    pub item_id: String,
}

impl FileDescriptor {
    pub fn source_key(&self) -> String {
        format!("{}:{}:{}", self.provider, self.drive_id, self.item_id)
    }
}

/// Metadata retained by the file adapters before the target write.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMetadata {
    pub name: String,
    pub relative_path: String,
    pub mime_type: Option<String>,
    pub size_bytes: u64,
    pub owner: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub modified_at: Option<DateTime<Utc>>,
    pub source_version: Option<String>,
    pub checksum_sha256: Option<String>,
    /// Original MIME type for files exported from a provider-native format.
    pub original_mime_type: Option<String>,
    pub custom_properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDescriptor {
    pub version_id: String,
    pub modified_at: Option<DateTime<Utc>>,
    pub size_bytes: Option<u64>,
    pub is_current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathCollision {
    pub original: String,
    pub mapped: String,
    pub suffix: String,
}

/// Maps one source root into a target prefix, preserving safe hierarchy.
/// Collisions get a stable suffix derived from the source identity.
#[derive(Debug, Clone, Default)]
pub struct PathMapper {
    root: String,
    prefix: String,
    occupied: BTreeSet<String>,
    collisions: Vec<PathCollision>,
}

impl PathMapper {
    pub fn new(source_root: &str, target_prefix: &str) -> Result<Self, &'static str> {
        Ok(Self {
            root: normalize_relative(source_root)?,
            prefix: normalize_relative(target_prefix)?,
            occupied: BTreeSet::new(),
            collisions: Vec::new(),
        })
    }

    pub fn map(&mut self, source_path: &str, source_identity: &str) -> Result<String, &'static str> {
        let path = normalize_relative(source_path)?;
        let relative = if self.root.is_empty() {
            path.as_str()
        } else if path == self.root {
            ""
        } else {
            path.strip_prefix(&self.root)
                .and_then(|rest| rest.strip_prefix('/'))
                .ok_or("path is outside the configured source root")?
        };
        let mut mapped = join(&self.prefix, relative);
        if !self.occupied.insert(mapped.clone()) {
            let suffix = stable_suffix(source_identity);
            mapped = add_suffix(&mapped, &suffix);
            let mut ordinal = 2u32;
            while !self.occupied.insert(mapped.clone()) {
                mapped = add_suffix(&join(&self.prefix, relative), &format!("{suffix}-{ordinal}"));
                ordinal += 1;
            }
            self.collisions.push(PathCollision {
                original: source_path.to_string(),
                mapped: mapped.clone(),
                suffix,
            });
        }
        Ok(mapped)
    }

    pub fn collisions(&self) -> &[PathCollision] {
        &self.collisions
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn normalize_relative(path: &str) -> Result<String, &'static str> {
    let value = path.replace('\\', "/");
    if value.starts_with('/') || value.starts_with("//") || value.contains('\0') {
        return Err("absolute or invalid path");
    }
    let mut parts = Vec::new();
    for raw in value.split('/') {
        let part = raw.trim();
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.chars().any(char::is_control) {
            return Err("path traversal or control character");
        }
        let safe: String = part
            .chars()
            .map(|ch| if matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { ch })
            .collect();
        let safe = safe.trim_end_matches(['.', ' ']);
        if safe.is_empty() {
            return Err("empty path component after sanitization");
        }
        parts.push(safe.to_string());
    }
    Ok(parts.join("/"))
}

fn join(prefix: &str, relative: &str) -> String {
    match (prefix.is_empty(), relative.is_empty()) {
        (true, true) => String::new(),
        (true, false) => relative.to_string(),
        (false, true) => prefix.to_string(),
        (false, false) => format!("{prefix}/{relative}"),
    }
}

fn stable_suffix(identity: &str) -> String {
    let hash = sha256(identity.as_bytes());
    hash[..10].to_string()
}

fn add_suffix(path: &str, suffix: &str) -> String {
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let renamed = if extension.is_empty() {
        format!("{stem}~{suffix}")
    } else {
        format!("{stem}~{suffix}.{extension}")
    };
    join(parent, &renamed)
}
