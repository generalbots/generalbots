//! Managed virtual desktops (#3434).
//!
//! Turns the Desktop app from a manual VNC/RDP address book into a managed
//! service: a profile (CPU/RAM/disk/image) provisions an Incus container, the
//! app waits for the VNC endpoint and connects automatically, and the normal
//! lifecycle (start/stop/reset/delete) is available from the app.
//!
//! The Incus driver lives in [`incus`]; this module owns the profile catalogue
//! and the `desktop_vms` rows. Ownership is always the authenticated user, so a
//! second account can never see or connect to someone else's desktop.

pub mod incus;
pub mod provision;

use diesel::sql_types::{Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::routes::DbPool;

/// A provisioning profile. `custom` takes its limits from the request.
#[derive(Debug, Clone, Serialize)]
pub struct DesktopProfile {
    pub id: &'static str,
    pub cpu: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub image: &'static str,
    pub label_key: &'static str,
}

pub const PROFILES: [DesktopProfile; 3] = [
    DesktopProfile {
        id: "standard",
        cpu: 2,
        memory_mb: 4096,
        disk_gb: 20,
        image: "gb-desktop-vnc",
        label_key: "vdi-profile-standard",
    },
    DesktopProfile {
        id: "power",
        cpu: 4,
        memory_mb: 8192,
        disk_gb: 40,
        image: "gb-desktop-vnc",
        label_key: "vdi-profile-power",
    },
    DesktopProfile {
        id: "custom",
        cpu: 0,
        memory_mb: 0,
        disk_gb: 0,
        image: "gb-desktop-vnc",
        label_key: "vdi-profile-custom",
    },
];

/// Largest accepted custom profile; protects the host from one request.
pub const CUSTOM_MAX: (u32, u32, u32) = (8, 16384, 100);
pub const CUSTOM_MIN: (u32, u32, u32) = (1, 1024, 10);

#[derive(Debug, Clone, Deserialize)]
pub struct CreateDesktopRequest {
    pub name: String,
    #[serde(default = "default_profile")]
    pub profile: String,
    #[serde(default)]
    pub cpu: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub disk_gb: Option<u32>,
    /// Overrides the profile image (an operator-provided Incus alias).
    #[serde(default)]
    pub image: Option<String>,
}

fn default_profile() -> String {
    "standard".to_string()
}

/// The resolved profile for one request.
#[derive(Debug, Clone)]
pub struct ResolvedProfile {
    pub id: String,
    pub cpu: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub image: String,
}

impl ResolvedProfile {
    pub fn resolve(req: &CreateDesktopRequest) -> Result<Self, String> {
        let wanted = req.profile.trim().to_ascii_lowercase();
        let base = PROFILES
            .iter()
            .find(|profile| profile.id == wanted)
            .ok_or_else(|| {
                format!(
                    "unknown profile '{wanted}'; choose one of: {}",
                    PROFILES
                        .iter()
                        .map(|profile| profile.id)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
        let image = req
            .image
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(base.image)
            .to_string();
        if base.id != "custom" {
            return Ok(Self {
                id: base.id.to_string(),
                cpu: base.cpu,
                memory_mb: base.memory_mb,
                disk_gb: base.disk_gb,
                image,
            });
        }
        let cpu = req.cpu.unwrap_or(2);
        let memory_mb = req.memory_mb.unwrap_or(4096);
        let disk_gb = req.disk_gb.unwrap_or(20);
        let (min_cpu, min_mem, min_disk) = CUSTOM_MIN;
        let (max_cpu, max_mem, max_disk) = CUSTOM_MAX;
        if !(min_cpu..=max_cpu).contains(&cpu) {
            return Err(format!("cpu must be between {min_cpu} and {max_cpu}"));
        }
        if !(min_mem..=max_mem).contains(&memory_mb) {
            return Err(format!("memory_mb must be between {min_mem} and {max_mem}"));
        }
        if !(min_disk..=max_disk).contains(&disk_gb) {
            return Err(format!("disk_gb must be between {min_disk} and {max_disk}"));
        }
        Ok(Self {
            id: "custom".to_string(),
            cpu,
            memory_mb,
            disk_gb,
            image,
        })
    }
}

/// One managed desktop row.
#[derive(Debug, Clone, QueryableByName, Serialize)]
pub struct ManagedDesktop {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub user_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub org_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub profile: String,
    #[diesel(sql_type = Text)]
    pub image: String,
    #[diesel(sql_type = Integer)]
    pub cpu: i32,
    #[diesel(sql_type = Integer)]
    pub memory_mb: i32,
    #[diesel(sql_type = Integer)]
    pub disk_gb: i32,
    #[diesel(sql_type = Text)]
    pub container: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Text)]
    pub stage: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub error: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub ip: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Reconciles the managed-desktop table (idempotent; no migration is required
/// for an install that predates this feature).
pub fn ensure_schema(pool: &DbPool) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    for statement in [
        "CREATE TABLE IF NOT EXISTS desktop_vms (
            id UUID PRIMARY KEY,
            user_id UUID NOT NULL,
            org_id UUID,
            name VARCHAR(120) NOT NULL,
            profile VARCHAR(20) NOT NULL,
            image VARCHAR(200) NOT NULL,
            cpu INTEGER NOT NULL,
            memory_mb INTEGER NOT NULL,
            disk_gb INTEGER NOT NULL,
            container VARCHAR(120) NOT NULL UNIQUE,
            status VARCHAR(30) NOT NULL DEFAULT 'queued',
            stage VARCHAR(40) NOT NULL DEFAULT 'queued',
            error TEXT,
            ip VARCHAR(64),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            last_used_at TIMESTAMPTZ
        )",
        "CREATE INDEX IF NOT EXISTS idx_desktop_vms_user ON desktop_vms(user_id)",
        "CREATE INDEX IF NOT EXISTS idx_desktop_vms_container ON desktop_vms(container)",
    ] {
        diesel::sql_query(statement)
            .execute(&mut conn)
            .map_err(|e| format!("managed desktop schema: {e}"))?;
    }
    Ok(())
}

pub fn list_for_user(pool: &DbPool, user_id: Uuid, is_admin: bool) -> Result<Vec<ManagedDesktop>, String> {
    ensure_schema(pool)?;
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let sql = "SELECT id, user_id, org_id, name, profile, image, cpu, memory_mb, disk_gb, \
               container, status, stage, error, ip, created_at, updated_at, last_used_at \
               FROM desktop_vms";
    let rows = if is_admin {
        diesel::sql_query(format!("{sql} ORDER BY created_at DESC LIMIT 200"))
            .load::<ManagedDesktop>(&mut conn)
    } else {
        diesel::sql_query(format!(
            "{sql} WHERE user_id = $1 ORDER BY created_at DESC LIMIT 200"
        ))
        .bind::<SqlUuid, _>(user_id)
        .load::<ManagedDesktop>(&mut conn)
    };
    rows.map_err(|e| format!("list desktops: {e}"))
}

pub fn get(pool: &DbPool, user_id: Uuid, is_admin: bool, id: Uuid) -> Result<Option<ManagedDesktop>, String> {
    ensure_schema(pool)?;
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let sql = "SELECT id, user_id, org_id, name, profile, image, cpu, memory_mb, disk_gb, \
               container, status, stage, error, ip, created_at, updated_at, last_used_at \
               FROM desktop_vms WHERE id = $1 LIMIT 1";
    let row = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(id)
        .get_result::<ManagedDesktop>(&mut conn)
        .optional()
        .map_err(|e| format!("load desktop: {e}"))?;
    Ok(row.filter(|desktop| is_admin || desktop.user_id == user_id))
}

pub fn count_for_user(pool: &DbPool, user_id: Uuid) -> Result<i64, String> {
    ensure_schema(pool)?;
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let row = diesel::sql_query(
        "SELECT COUNT(*)::BIGINT AS count FROM desktop_vms \
         WHERE user_id = $1 AND status <> 'deleted'",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<Row>(&mut conn)
    .map_err(|e| format!("count desktops: {e}"))?;
    Ok(row.count)
}

pub fn insert(pool: &DbPool, desktop: &ManagedDesktop) -> Result<(), String> {
    ensure_schema(pool)?;
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "INSERT INTO desktop_vms (id, user_id, org_id, name, profile, image, cpu, memory_mb, \
         disk_gb, container, status, stage, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13)",
    )
    .bind::<SqlUuid, _>(desktop.id)
    .bind::<SqlUuid, _>(desktop.user_id)
    .bind::<Nullable<SqlUuid>, _>(desktop.org_id)
    .bind::<Text, _>(desktop.name.as_str())
    .bind::<Text, _>(desktop.profile.as_str())
    .bind::<Text, _>(desktop.image.as_str())
    .bind::<Integer, _>(desktop.cpu)
    .bind::<Integer, _>(desktop.memory_mb)
    .bind::<Integer, _>(desktop.disk_gb)
    .bind::<Text, _>(desktop.container.as_str())
    .bind::<Text, _>(desktop.status.as_str())
    .bind::<Text, _>(desktop.stage.as_str())
    .bind::<Timestamptz, _>(desktop.created_at)
    .execute(&mut conn)
    .map_err(|e| format!("insert desktop: {e}"))?;
    Ok(())
}

pub fn set_state(
    pool: &DbPool,
    id: Uuid,
    status: &str,
    stage: &str,
    error: Option<&str>,
    ip: Option<&str>,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "UPDATE desktop_vms SET status = $1, stage = $2, error = $3, \
         ip = COALESCE($4, ip), updated_at = NOW() WHERE id = $5",
    )
    .bind::<Text, _>(status)
    .bind::<Text, _>(stage)
    .bind::<Nullable<Text>, _>(error)
    .bind::<Nullable<Text>, _>(ip)
    .bind::<SqlUuid, _>(id)
    .execute(&mut conn)
    .map_err(|e| format!("update desktop: {e}"))?;
    Ok(())
}

pub fn touch(pool: &DbPool, id: Uuid) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query("UPDATE desktop_vms SET last_used_at = NOW() WHERE id = $1")
        .bind::<SqlUuid, _>(id)
        .execute(&mut conn)
        .map_err(|e| format!("touch desktop: {e}"))?;
    Ok(())
}

pub fn remove(pool: &DbPool, id: Uuid) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query("DELETE FROM desktop_vms WHERE id = $1")
        .bind::<SqlUuid, _>(id)
        .execute(&mut conn)
        .map_err(|e| format!("remove desktop: {e}"))?;
    Ok(())
}

/// Deterministic, tenant-scoped container name. Never reused across users.
pub fn container_name(user_id: Uuid, name: &str) -> Result<String, String> {
    let slug: String = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        return Err("a desktop name with at least one letter or number is required".to_string());
    }
    let slug: String = slug.chars().take(24).collect();
    let short: String = user_id.simple().to_string().chars().take(12).collect();
    Ok(format!("gbvdi-{short}-{slug}"))
}

/// Validates the display name before it reaches a container label.
pub fn validate_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.chars().count() < 2 {
        return Err("desktop name must have at least 2 characters".to_string());
    }
    if trimmed.chars().count() > 60 {
        return Err("desktop name must have at most 60 characters".to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(profile: &str) -> CreateDesktopRequest {
        CreateDesktopRequest {
            name: "Work desktop".to_string(),
            profile: profile.to_string(),
            cpu: None,
            memory_mb: None,
            disk_gb: None,
            image: None,
        }
    }

    #[test]
    fn the_standard_profile_maps_to_fixed_limits() {
        let resolved = ResolvedProfile::resolve(&request("standard")).expect("standard profile");
        assert_eq!((resolved.cpu, resolved.memory_mb, resolved.disk_gb), (2, 4096, 20));
        assert_eq!(resolved.image, "gb-desktop-vnc");
    }

    #[test]
    fn a_custom_profile_takes_and_validates_its_limits() {
        let mut req = request("custom");
        req.cpu = Some(4);
        req.memory_mb = Some(8192);
        req.disk_gb = Some(40);
        let resolved = ResolvedProfile::resolve(&req).expect("custom profile");
        assert_eq!((resolved.cpu, resolved.memory_mb, resolved.disk_gb), (4, 8192, 40));

        req.cpu = Some(99);
        assert!(ResolvedProfile::resolve(&req).is_err());
    }

    #[test]
    fn an_unknown_profile_lists_the_choices() {
        let error = ResolvedProfile::resolve(&request("huge")).expect_err("unknown profile");
        assert!(error.contains("standard"), "{error}");
        assert!(error.contains("custom"), "{error}");
    }

    #[test]
    fn container_names_are_tenant_scoped_and_safe() {
        let user = Uuid::parse_str("11111111-1111-1111-1111-111111111111").expect("uuid");
        let name = container_name(user, "Work desktop / QA").expect("container name");
        assert_eq!(name, "gbvdi-111111111111-work-desktop-qa");
        assert_ne!(name, container_name(Uuid::new_v4(), "Work desktop").expect("other"));
        assert!(container_name(user, "   ").is_err());
    }
}

