//! PostgreSQL fenced VM placement and host registry adapter (#4563/#4564).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text};

use botcontracts::cell::placement_shard_for_key;
use botcontracts::placement::{HostRecord, HostState, VmPlacement};

use crate::{begin, commit, pool_get, rollback, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct HostRow {
    #[diesel(sql_type = Text)]
    host_id: String,
    #[diesel(sql_type = Text)]
    address: String,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Integer)]
    cpu_millicores_total: i32,
    #[diesel(sql_type = Integer)]
    cpu_millicores_used: i32,
    #[diesel(sql_type = BigInt)]
    memory_mb_total: i64,
    #[diesel(sql_type = BigInt)]
    memory_mb_used: i64,
    #[diesel(sql_type = BigInt)]
    disk_mb_total: i64,
    #[diesel(sql_type = BigInt)]
    disk_mb_used: i64,
    #[diesel(sql_type = Integer)]
    active_vms: i32,
    #[diesel(sql_type = Integer)]
    max_vms: i32,
    #[diesel(sql_type = Text)]
    labels: String,
    #[diesel(sql_type = Text)]
    version: String,
    #[diesel(sql_type = BigInt)]
    last_heartbeat_ms: i64,
    #[diesel(sql_type = Integer)]
    reserved_headroom_percent: i32,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[allow(dead_code)]
struct PlacementRow {
    #[diesel(sql_type = Text)]
    vm_id: String,
    #[diesel(sql_type = Text)]
    workload_key: String,
    #[diesel(sql_type = Text)]
    workload_kind: String,
    #[diesel(sql_type = Text)]
    owner_id: String,
    #[diesel(sql_type = Text)]
    environment: String,
    #[diesel(sql_type = Text)]
    host_id: String,
    #[diesel(sql_type = Text)]
    desired_state: String,
    #[diesel(sql_type = Text)]
    observed_state: String,
    #[diesel(sql_type = BigInt)]
    placement_generation: i64,
    #[diesel(sql_type = Text)]
    lease_owner: String,
    #[diesel(sql_type = BigInt)]
    lease_expiration_ms: i64,
    #[diesel(sql_type = Text)]
    storage_reference: String,
    #[diesel(sql_type = Text)]
    image_version: String,
    #[diesel(sql_type = BigInt)]
    last_heartbeat_ms: i64,
}


#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct FenceRow {
    #[diesel(sql_type = BigInt)]
    found: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct AuthHashRow {
    #[diesel(sql_type = Text)]
    auth_token_hash: String,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[allow(dead_code)]
struct TokenRow {
    #[diesel(sql_type = Text)]
    token_hash: String,
}

fn parse_host_state(value: &str) -> HostState {
    match value {
        "draining" => HostState::Draining,
        "maintenance" => HostState::Maintenance,
        "revoked" => HostState::Revoked,
        "unreachable" => HostState::Unreachable,
        _ => HostState::Ready,
    }
}

fn host_state_text(state: HostState) -> &'static str {
    match state {
        HostState::Ready => "ready",
        HostState::Draining => "draining",
        HostState::Maintenance => "maintenance",
        HostState::Revoked => "revoked",
        HostState::Unreachable => "unreachable",
    }
}

impl HostRow {
    fn into_host(self) -> HostRecord {
        let labels: Vec<String> = serde_json::from_str(&self.labels).unwrap_or_default();
        HostRecord {
            host_id: self.host_id,
            address: self.address,
            state: parse_host_state(&self.state),
            cpu_millicores_total: u32::try_from(self.cpu_millicores_total).unwrap_or(0),
            cpu_millicores_used: u32::try_from(self.cpu_millicores_used).unwrap_or(0),
            memory_mb_total: u64::try_from(self.memory_mb_total).unwrap_or(0),
            memory_mb_used: u64::try_from(self.memory_mb_used).unwrap_or(0),
            disk_mb_total: u64::try_from(self.disk_mb_total).unwrap_or(0),
            disk_mb_used: u64::try_from(self.disk_mb_used).unwrap_or(0),
            active_vms: u32::try_from(self.active_vms).unwrap_or(0),
            max_vms: u32::try_from(self.max_vms).unwrap_or(0),
            labels,
            version: self.version,
            last_heartbeat_ms: self.last_heartbeat_ms,
            reserved_headroom_percent: u8::try_from(self.reserved_headroom_percent)
                .unwrap_or(10)
                .min(100),
        }
    }
}

#[derive(Clone)]
pub struct PgPlacementStore {
    pool: PgPool,
}

impl PgPlacementStore {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn register_host(&self, host: &HostRecord) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let labels = serde_json::to_string(&host.labels)
            .map_err(|error| format!("host labels json: {error}"))?;
        diesel::sql_query(
            "INSERT INTO scale_hosts \
             (host_id, address, state, cpu_millicores_total, cpu_millicores_used, \
              memory_mb_total, memory_mb_used, disk_mb_total, disk_mb_used, active_vms, \
              max_vms, labels, version, reserved_headroom_percent, last_heartbeat_ms) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, $13, $14, $15) \
             ON CONFLICT (host_id) DO UPDATE SET \
               address = EXCLUDED.address, \
               cpu_millicores_total = EXCLUDED.cpu_millicores_total, \
               memory_mb_total = EXCLUDED.memory_mb_total, \
               disk_mb_total = EXCLUDED.disk_mb_total, \
               max_vms = EXCLUDED.max_vms, labels = EXCLUDED.labels, \
               version = EXCLUDED.version, \
               reserved_headroom_percent = EXCLUDED.reserved_headroom_percent, \
               last_heartbeat_ms = EXCLUDED.last_heartbeat_ms",
        )
        .bind::<Text, _>(&host.host_id)
        .bind::<Text, _>(&host.address)
        .bind::<Text, _>(host_state_text(host.state))
        .bind::<Integer, _>(i32::try_from(host.cpu_millicores_total).unwrap_or(0))
        .bind::<Integer, _>(i32::try_from(host.cpu_millicores_used).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(host.memory_mb_total).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(host.memory_mb_used).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(host.disk_mb_total).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(host.disk_mb_used).unwrap_or(0))
        .bind::<Integer, _>(i32::try_from(host.active_vms).unwrap_or(0))
        .bind::<Integer, _>(i32::try_from(host.max_vms).unwrap_or(0))
        .bind::<Text, _>(labels)
        .bind::<Text, _>(&host.version)
        .bind::<Integer, _>(i32::from(host.reserved_headroom_percent))
        .bind::<BigInt, _>(host.last_heartbeat_ms)
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|error| format!("scale host register failed: {error}"))
    }

    /// Store or rotate the per-host command authentication hash. Empty values
    /// preserve single-machine compatibility; configured hosts reject commands
    /// without a matching token hash.
    pub fn set_host_auth_token(&self, host_id: &str, token_hash: &str) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_hosts SET auth_token_hash = $2 WHERE host_id = $1",
        )
        .bind::<Text, _>(host_id)
        .bind::<Text, _>(token_hash)
        .execute(&mut conn)
        .map_err(|error| format!("scale host auth token update failed: {error}"))?;
        if updated == 1 {
            Ok(())
        } else {
            Err("unknown host".to_string())
        }
    }

    /// Verify a host's per-host command token hash. Unknown hosts, revoked
    /// hosts and hosts without a configured token are rejected closed.
    pub fn authenticate_host(&self, host_id: &str, token_hash: &str) -> Result<HostRecord, String> {
        if token_hash.trim().is_empty() {
            return Err("forbidden: missing host authentication token".to_string());
        }
        let host = self
            .hosts()?
            .into_iter()
            .find(|host| host.host_id == host_id)
            .ok_or_else(|| "forbidden: unknown host".to_string())?;
        if host.state == HostState::Revoked {
            return Err("forbidden: revoked host".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let expected = diesel::sql_query(
            "SELECT auth_token_hash FROM scale_hosts WHERE host_id = $1 AND state <> 'revoked'",
        )
        .bind::<Text, _>(host_id)
        .get_result::<AuthHashRow>(&mut conn)
        .map_err(|_| "forbidden: unknown host".to_string())?;
        if expected.auth_token_hash.is_empty()
            || expected.auth_token_hash.as_bytes() != token_hash.as_bytes()
        {
            return Err("forbidden: invalid host authentication token".to_string());
        }
        Ok(host)
    }

    /// Initial host registration authenticated by a single-use enrollment
    /// token, or idempotent re-registration authenticated by the host's own
    /// existing token hash. The host token is never stored in plaintext.
    pub fn register_host_authenticated(
        &self,
        host: &HostRecord,
        token_hash: &str,
        enrollment_token_hash: Option<&str>,
        now_ms: i64,
    ) -> Result<(), String> {
        if token_hash.trim().is_empty() {
            return Err("invalid: host authentication token is required".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let existing = diesel::sql_query(
            "SELECT auth_token_hash FROM scale_hosts WHERE host_id = $1",
        )
        .bind::<Text, _>(&host.host_id)
        .get_result::<AuthHashRow>(&mut conn);
        match existing {
            Ok(row) => {
                if row.auth_token_hash.is_empty()
                    || row.auth_token_hash.as_bytes() != token_hash.as_bytes()
                {
                    return Err("forbidden: host already registered with a different token".to_string());
                }
                drop(conn);
                let current = self
                    .hosts()?
                    .into_iter()
                    .find(|existing| existing.host_id == host.host_id)
                    .ok_or_else(|| "forbidden: unknown host".to_string())?;
                if current.state == HostState::Revoked {
                    return Err("forbidden: revoked host".to_string());
                }
                return self.register_host(host);
            }
            Err(diesel::result::Error::NotFound) => {}
            Err(error) => return Err(format!("scale host registration lookup failed: {error}")),
        }
        let Some(enrollment_hash) = enrollment_token_hash else {
            return Err("forbidden: enrollment token required for new host".to_string());
        };
        begin(&mut conn)?;
        let consumed = diesel::sql_query(
            "UPDATE scale_enrollment_tokens SET used_at_ms = $2              WHERE token_hash = $1 AND used_at_ms IS NULL AND revoked = FALSE \
               AND expires_at_ms > $2              RETURNING token_hash",
        )
        .bind::<Text, _>(enrollment_hash)
        .bind::<BigInt, _>(now_ms)
        .get_result::<TokenRow>(&mut conn);
        match consumed {
            Ok(_) => {
                commit(&mut conn)?;
            }
            Err(diesel::result::Error::NotFound) => {
                rollback(&mut conn);
                return Err("forbidden: invalid, used or expired enrollment token".to_string());
            }
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale enrollment token consume failed: {error}"));
            }
        }
        drop(conn);
        self.register_host(host)?;
        if let Err(error) = self.set_host_auth_token(&host.host_id, token_hash) {
            let mut cleanup = pool_get(&self.pool)?;
            let _ = diesel::sql_query("DELETE FROM scale_hosts WHERE host_id = $1")
                .bind::<Text, _>(&host.host_id)
                .execute(&mut cleanup);
            return Err(error);
        }
        // The enrollment token was consumed in a separate transaction above;
        // keep the registration durable even if the auth update failed is
        // intentionally prevented by the cleanup. This method is only called
        // after handler-side validation, and the host row is now usable.
        Ok(())
    }

    pub fn heartbeat(
        &self,
        host_id: &str,
        cpu_used: u32,
        memory_used_mb: u64,
        active_vms: u32,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_hosts SET \
               cpu_millicores_used = $2, memory_mb_used = $3, active_vms = $4, \
               last_heartbeat_ms = $5, \
               state = CASE WHEN state = 'unreachable' THEN 'ready' ELSE state END \
             WHERE host_id = $1 AND state <> 'revoked'",
        )
        .bind::<Text, _>(host_id)
        .bind::<Integer, _>(i32::try_from(cpu_used).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(memory_used_mb).unwrap_or(0))
        .bind::<Integer, _>(i32::try_from(active_vms).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale host heartbeat failed: {error}"))?;
        if updated == 1 {
            Ok(())
        } else {
            Err("unknown or revoked host".to_string())
        }
    }

    pub fn hosts(&self) -> Result<Vec<HostRecord>, String> {
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(
            "SELECT host_id, address, state, cpu_millicores_total, cpu_millicores_used, \
                    memory_mb_total, memory_mb_used, disk_mb_total, disk_mb_used, active_vms, \
                    max_vms, labels::text AS labels, version, last_heartbeat_ms, \
                    reserved_headroom_percent FROM scale_hosts ORDER BY host_id",
        )
        .load::<HostRow>(&mut conn)
        .map_err(|error| format!("scale host list failed: {error}"))?;
        Ok(rows.into_iter().map(HostRow::into_host).collect())
    }

    pub fn place(
        &self,
        vm_id: &str,
        workload_key: &str,
        workload_kind: &str,
        owner_id: &str,
        environment: &str,
        host_id: &str,
        storage_reference: &str,
        image_version: &str,
        now_ms: i64,
    ) -> Result<VmPlacement, String> {
        if storage_reference.trim().is_empty() {
            return Err("durable storage reference is required".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "INSERT INTO scale_vm_placements \
             (workload_key, vm_id, workload_kind, owner_id, environment, host_id, \
              desired_state, observed_state, placement_generation, lease_owner, \
              lease_expiration_ms, storage_reference, image_version, last_heartbeat_ms) \
             VALUES ($1, $2, $3, $4, $5, $6, 'running', 'starting', 1, $6, \
                     $7::bigint + 30000, $8, $9, $7) \
             ON CONFLICT (workload_key) DO NOTHING",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(vm_id)
        .bind::<Text, _>(workload_kind)
        .bind::<Text, _>(owner_id)
        .bind::<Text, _>(environment)
        .bind::<Text, _>(host_id)
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(storage_reference)
        .bind::<Text, _>(image_version)
        .execute(&mut conn)
        .map_err(|error| format!("scale placement failed: {error}"))?;
        self.placement_by_key(workload_key)?
            .ok_or_else(|| "placement disappeared".to_string())
    }

    /// Sharded placement write for cell-mode control planes (#4617). The
    /// placement row carries its cell and shard, so unrelated cells/workloads
    /// never contend on one placement transaction or index page.
    pub fn place_sharded(
        &self,
        cell_id: &str,
        shard_count: u32,
        vm_id: &str,
        workload_key: &str,
        workload_kind: &str,
        owner_id: &str,
        environment: &str,
        host_id: &str,
        storage_reference: &str,
        image_version: &str,
        now_ms: i64,
    ) -> Result<VmPlacement, String> {
        if cell_id.trim().is_empty() {
            return Err("cell id is required for sharded placement".to_string());
        }
        if storage_reference.trim().is_empty() {
            return Err("durable storage reference is required".to_string());
        }
        let shard = i32::try_from(placement_shard_for_key(
            cell_id,
            shard_count.max(1),
            workload_key,
        ))
        .unwrap_or(0);
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "INSERT INTO scale_vm_placements \
             (workload_key, vm_id, workload_kind, owner_id, environment, host_id, \
              desired_state, observed_state, placement_generation, lease_owner, \
              lease_expiration_ms, storage_reference, image_version, last_heartbeat_ms, \
              cell_id, placement_shard) \
             VALUES ($1, $2, $3, $4, $5, $6, 'running', 'starting', 1, $6, \
                     $7::bigint + 30000, $8, $9, $7, $10, $11) \
             ON CONFLICT (workload_key) DO NOTHING",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(vm_id)
        .bind::<Text, _>(workload_kind)
        .bind::<Text, _>(owner_id)
        .bind::<Text, _>(environment)
        .bind::<Text, _>(host_id)
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(storage_reference)
        .bind::<Text, _>(image_version)
        .bind::<Text, _>(cell_id)
        .bind::<diesel::sql_types::Integer, _>(shard)
        .execute(&mut conn)
        .map_err(|error| format!("scale sharded placement failed: {error}"))?;
        self.placement_by_key(workload_key)?
            .ok_or_else(|| "placement disappeared".to_string())
    }

    pub fn authorize_sharded_command(
        &self,
        cell_id: &str,
        shard_count: u32,
        workload_key: &str,
        host_id: &str,
        generation: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        let shard = i32::try_from(placement_shard_for_key(
            cell_id,
            shard_count.max(1),
            workload_key,
        ))
        .unwrap_or(0);
        let mut conn = pool_get(&self.pool)?;
        let found = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS found FROM scale_vm_placements \
             WHERE workload_key = $1 AND cell_id = $2 AND placement_shard = $3 \
               AND host_id = $4 AND lease_owner = $4 AND placement_generation = $5 \
               AND lease_expiration_ms > $6",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(cell_id)
        .bind::<diesel::sql_types::Integer, _>(shard)
        .bind::<Text, _>(host_id)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(now_ms)
        .get_result::<FenceRow>(&mut conn)
        .map_err(|error| format!("scale sharded placement fence lookup failed: {error}"))?
        .found;
        if found > 0 {
            Ok(())
        } else {
            Err("stale host, cell, shard or generation fence".to_string())
        }
    }

    pub fn placements_in_cell(&self, cell_id: &str) -> Result<Vec<VmPlacement>, String> {
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(
            "SELECT vm_id, workload_key, workload_kind, owner_id, environment, host_id, \
                    desired_state, observed_state, placement_generation, lease_owner, \
                    lease_expiration_ms, storage_reference, image_version, last_heartbeat_ms \
             FROM scale_vm_placements WHERE cell_id = $1 ORDER BY workload_key",
        )
        .bind::<Text, _>(cell_id)
        .load::<PlacementRow>(&mut conn)
        .map_err(|error| format!("scale cell placement list failed: {error}"))?;
        Ok(rows.into_iter().map(PlacementRow::into_placement).collect())
    }

    /// Record a runtime observation for a workload (VM create/stop/fail/delete)
    /// without stealing a lease already fenced to another host. New rows start
    /// with generation 1 owned by `host_id`; existing rows only renew the lease
    /// when this host is already the owner.
    pub fn observe_workload(
        &self,
        vm_id: &str,
        workload_key: &str,
        workload_kind: &str,
        owner_id: &str,
        environment: &str,
        host_id: &str,
        storage_reference: &str,
        image_version: &str,
        desired_state: &str,
        observed_state: &str,
        now_ms: i64,
    ) -> Result<VmPlacement, String> {
        if storage_reference.trim().is_empty() {
            return Err("durable storage reference is required".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "INSERT INTO scale_vm_placements \
             (workload_key, vm_id, workload_kind, owner_id, environment, host_id, \
              desired_state, observed_state, placement_generation, lease_owner, \
              lease_expiration_ms, storage_reference, image_version, last_heartbeat_ms) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 1, $6, \
                     $9::bigint + 30000, $10, $11, $9) \
             ON CONFLICT (workload_key) DO UPDATE SET \
               vm_id = EXCLUDED.vm_id, \
               desired_state = EXCLUDED.desired_state, \
               observed_state = EXCLUDED.observed_state, \
               last_heartbeat_ms = EXCLUDED.last_heartbeat_ms, \
               lease_expiration_ms = CASE \
                 WHEN scale_vm_placements.lease_owner = EXCLUDED.lease_owner \
                 THEN EXCLUDED.lease_expiration_ms \
                 ELSE scale_vm_placements.lease_expiration_ms END",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(vm_id)
        .bind::<Text, _>(workload_kind)
        .bind::<Text, _>(owner_id)
        .bind::<Text, _>(environment)
        .bind::<Text, _>(host_id)
        .bind::<Text, _>(desired_state)
        .bind::<Text, _>(observed_state)
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(storage_reference)
        .bind::<Text, _>(image_version)
        .execute(&mut conn)
        .map_err(|error| format!("scale placement observe failed: {error}"))?;
        self.placement_by_key(workload_key)?
            .ok_or_else(|| "placement disappeared after observe".to_string())
    }

    pub fn placements(&self) -> Result<Vec<VmPlacement>, String> {
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(
            "SELECT vm_id, workload_key, workload_kind, owner_id, environment, host_id, \
                    desired_state, observed_state, placement_generation, lease_owner, \
                    lease_expiration_ms, storage_reference, image_version, last_heartbeat_ms \
             FROM scale_vm_placements ORDER BY workload_key",
        )
        .load::<PlacementRow>(&mut conn)
        .map_err(|error| format!("scale placement list failed: {error}"))?;
        Ok(rows.into_iter().map(PlacementRow::into_placement).collect())
    }

    pub fn placement_by_key(&self, workload_key: &str) -> Result<Option<VmPlacement>, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(
            "SELECT vm_id, workload_key, workload_kind, owner_id, environment, host_id, \
                    desired_state, observed_state, placement_generation, lease_owner, \
                    lease_expiration_ms, storage_reference, image_version, last_heartbeat_ms \
             FROM scale_vm_placements WHERE workload_key = $1",
        )
        .bind::<Text, _>(workload_key)
        .get_result::<PlacementRow>(&mut conn);
        match row {
            Ok(row) => Ok(Some(row.into_placement())),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale placement lookup failed: {error}")),
        }
    }

    /// Move a workload to a new host, incrementing the generation fence so the
    /// old host's commands are rejected.
    pub fn move_workload(
        &self,
        workload_key: &str,
        new_host: &str,
        now_ms: i64,
    ) -> Result<VmPlacement, String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_vm_placements SET \
               host_id = $2, lease_owner = $2, placement_generation = placement_generation + 1, \
               lease_expiration_ms = $3::bigint + 30000, last_heartbeat_ms = $3, \
               observed_state = 'starting' \
             WHERE workload_key = $1 AND storage_reference <> ''",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(new_host)
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale placement move failed: {error}"))?;
        if updated == 0 {
            return Err("unknown workload or missing durable storage reference".to_string());
        }
        self.placement_by_key(workload_key)?
            .ok_or_else(|| "placement disappeared after move".to_string())
    }

    /// Authenticated command fence: generation, lease and optional per-host
    /// token hash must all match. Hosts with an empty stored hash keep the
    /// current single-machine behavior.
    pub fn authorize_authenticated_command(
        &self,
        workload_key: &str,
        host_id: &str,
        generation: u64,
        token_hash: &str,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let found = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS found \
             FROM scale_vm_placements p \
             JOIN scale_hosts h ON h.host_id = p.host_id \
             WHERE p.workload_key = $1 AND p.host_id = $2 AND p.lease_owner = $2 \
               AND p.placement_generation = $3 AND p.lease_expiration_ms > $4 \
               AND h.state <> 'revoked' \
               AND (h.auth_token_hash = '' OR h.auth_token_hash = $5)",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(host_id)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(token_hash)
        .get_result::<FenceRow>(&mut conn)
        .map_err(|error| format!("scale placement auth fence lookup failed: {error}"))?
        .found;
        if found > 0 {
            Ok(())
        } else {
            Err("stale host, authentication or generation fence".to_string())
        }
    }

    pub fn authorize_command(
        &self,
        workload_key: &str,
        host_id: &str,
        generation: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let found = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS found FROM scale_vm_placements \
             WHERE workload_key = $1 AND host_id = $2 AND lease_owner = $2 \
               AND placement_generation = $3 AND lease_expiration_ms > $4",
        )
        .bind::<Text, _>(workload_key)
        .bind::<Text, _>(host_id)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(now_ms)
        .get_result::<FenceRow>(&mut conn)
        .map_err(|error| format!("scale placement fence lookup failed: {error}"))?
        .found;
        if found > 0 {
            Ok(())
        } else {
            Err("stale host or generation fence".to_string())
        }
    }
}

impl PlacementRow {
    fn into_placement(self) -> VmPlacement {
        use botcontracts::placement::{DesiredState, ObservedState, WorkloadId, WorkloadKind};
        let kind = if self.workload_kind == "agent_home" {
            WorkloadKind::AgentHome
        } else {
            WorkloadKind::ProjectEnvironment
        };
        VmPlacement {
            vm_id: self.vm_id,
            workload: WorkloadId {
                kind,
                owner_id: self.owner_id,
                environment: self.environment,
            },
            host_id: self.host_id,
            desired_state: match self.desired_state.as_str() {
                "stopped" => DesiredState::Stopped,
                "suspended" => DesiredState::Suspended,
                "deleted" => DesiredState::Deleted,
                _ => DesiredState::Running,
            },
            observed_state: match self.observed_state.as_str() {
                "running" => ObservedState::Running,
                "stopped" => ObservedState::Stopped,
                "suspended" => ObservedState::Suspended,
                "failed" => ObservedState::Failed,
                "draining" => ObservedState::Draining,
                "starting" => ObservedState::Starting,
                _ => ObservedState::Unknown,
            },
            placement_generation: u64::try_from(self.placement_generation).unwrap_or(1),
            lease_owner: self.lease_owner,
            lease_expiration_ms: self.lease_expiration_ms,
            storage_reference: self.storage_reference,
            image_version: self.image_version,
            last_heartbeat_ms: self.last_heartbeat_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_state_round_trips() {
        for state in [
            HostState::Ready,
            HostState::Draining,
            HostState::Maintenance,
            HostState::Revoked,
            HostState::Unreachable,
        ] {
            assert_eq!(parse_host_state(host_state_text(state)), state);
        }
    }
}
