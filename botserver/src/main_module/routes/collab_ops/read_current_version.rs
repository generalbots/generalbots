use super::*;

/// Prefix mixed into the advisory-lock key so this module's lock cannot collide
/// with another feature that takes a single-argument advisory lock in the same
/// database. The resource address follows the prefix.
const LOCK_PREFIX: &str = "collab-ops";

/// Serialises every writer of one resource for the rest of the transaction
/// (#3716).
///
/// The key is derived from the resource address, so two replicas submitting to
/// the same document wait on the same lock even though they share no memory.
/// PostgreSQL releases it on commit, rollback or a dropped connection, which is
/// what makes a killed process safe: a fenced writer cannot keep the lock.
///
/// Call this before reading `current_version`; the Lamport stamp and the
/// conditional state write are only correct inside that critical section.
pub(crate) fn lock_resource(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
) -> Result<(), diesel::result::Error> {
    #[derive(QueryableByName)]
    struct Held {
        #[diesel(sql_type = Integer)]
        held: i32,
    }
    // A writer that dies releases its lock with the connection. A writer that is
    // merely slow must not pin a pooled connection forever, so the wait is
    // bounded; the caller answers a retryable error and a client_op_id retry is
    // safe. `SET LOCAL` is scoped to this transaction.
    diesel::sql_query("SET LOCAL lock_timeout = '10s'").execute(conn)?;
    let key = format!("{LOCK_PREFIX}\u{1f}{ty}\u{1f}{id}");
    let row = diesel::sql_query(
        "SELECT 1 AS held \
         FROM (SELECT pg_advisory_xact_lock(hashtextextended($1, 0))) AS held_lock",
    )
    .bind::<Text, _>(key)
    .get_result::<Held>(conn)?;
    let _ = row.held;
    Ok(())
}

pub(crate) fn read_current_version(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
) -> Result<i64, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        current_version: i64,
    }
    let opt = diesel::sql_query(
        "SELECT current_version FROM collab_resource_state \
         WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .get_result::<Row>(conn)
    .optional()?;
    Ok(opt.map(|r| r.current_version).unwrap_or(0))
}

pub(super) fn read_vector(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
) -> Result<HashMap<String, i64>, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        version_vector: String,
    }
    let opt = diesel::sql_query(
        "SELECT version_vector FROM collab_resource_state \
         WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .get_result::<Row>(conn)
    .optional()?;
    Ok(opt
        .and_then(|r| serde_json::from_str::<HashMap<String, i64>>(&r.version_vector).ok())
        .map_or_else(Default::default, |v| v))
}

/// Highest Lamport stamp ever appended for the resource (0 when empty).
///
/// This is the floor a new stamp must clear. `current_version` alone is not
/// enough: a conflicting operation is appended without advancing the converged
/// version, so two conflicts derived from the same base would otherwise be
/// stamped with the same number.
pub(super) fn read_max_lamport(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
) -> Result<i64, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        latest: i64,
    }
    diesel::sql_query(
        "SELECT COALESCE(MAX(lamport_ts), 0)::bigint AS latest \
         FROM collab_ops WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .get_result::<Row>(conn)
    .map(|r| r.latest)
}

/// Oldest Lamport stamp still retained (0 when empty). A cursor below it can no
/// longer be replayed.
pub(super) fn read_oldest_lamport(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
) -> Result<i64, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        oldest: i64,
    }
    diesel::sql_query(
        "SELECT COALESCE(MIN(lamport_ts), 0)::bigint AS oldest \
         FROM collab_ops WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .get_result::<Row>(conn)
    .map(|r| r.oldest)
}

/// True when more than one operation carries `lamport` for the resource.
///
/// Rows written before the serialised writer can share a stamp. A cursor that
/// names a shared stamp cannot identify which of the siblings the client
/// applied, so it must resync from the body rather than guess.
pub(super) fn cursor_is_shared(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
    lamport: i64,
) -> Result<bool, diesel::result::Error> {
    if lamport <= 0 {
        return Ok(false);
    }
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }
    diesel::sql_query(
        "SELECT COUNT(*)::bigint AS total FROM collab_ops \
         WHERE resource_type = $1 AND resource_id = $2 AND lamport_ts = $3",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(lamport)
    .get_result::<Row>(conn)
    .map(|r| r.total > 1)
}

/// Inserts the converged state, never lowering the revision.
///
/// `GREATEST` is the second line of defence behind [`lock_resource`]: a replica
/// that ever ran an older writer (or a restored database that still accepts
/// writes) cannot move `current_version` backwards with a stale value.
pub(super) fn upsert_state(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
    current_version: i64,
    vector_json: &str,
) -> Result<usize, diesel::result::Error> {
    diesel::sql_query(
        "INSERT INTO collab_resource_state \
         (resource_type, resource_id, current_version, version_vector, updated_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (resource_type, resource_id) DO UPDATE SET \
             current_version = GREATEST(collab_resource_state.current_version, $3), \
             version_vector = $4, updated_at = NOW()",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(current_version)
    .bind::<Text, _>(vector_json)
    .execute(conn)
}

/// The collaborative operation to append to the log.
pub(super) struct NewOp<'a> {
    pub conn: &'a mut PgConnection,
    pub ty: &'a str,
    pub id: &'a str,
    pub actor_id: &'a str,
    pub actor_name: &'a str,
    pub actor_type: &'a str,
    pub op_type: &'a str,
    pub base_version: i64,
    pub lamport: i64,
    pub payload_json: &'a str,
    pub conflict: bool,
    /// Caller-supplied idempotency key; empty for clients that do not send one.
    pub client_op_id: &'a str,
}

pub(super) fn insert_op(op: NewOp<'_>) -> Result<String, diesel::result::Error> {
    let NewOp {
        conn,
        ty,
        id,
        actor_id,
        actor_name,
        actor_type,
        op_type,
        base_version,
        lamport,
        payload_json,
        conflict,
        client_op_id,
    } = op;
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
    }
    diesel::sql_query(
        "INSERT INTO collab_ops \
         (resource_type, resource_id, actor_id, actor_name, actor_type, op_type, \
          base_version, lamport_ts, payload, conflict, client_op_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         RETURNING id::text",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .bind::<Text, _>(actor_id)
    .bind::<Text, _>(actor_name)
    .bind::<Text, _>(actor_type)
    .bind::<Text, _>(op_type)
    .bind::<BigInt, _>(base_version)
    .bind::<BigInt, _>(lamport)
    .bind::<Text, _>(payload_json)
    .bind::<Bool, _>(conflict)
    .bind::<Text, _>(client_op_id)
    .get_result::<Row>(conn)
    .map(|r| r.id)
}

/// An operation already committed under a client idempotency key.
pub(super) struct StoredOp {
    pub id: String,
    pub lamport: i64,
    pub base_version: i64,
    pub conflict: bool,
}

/// Looks up the committed operation a retry is replaying, if any.
pub(super) fn find_stored_op(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
    actor_id: &str,
    client_op_id: &str,
) -> Result<Option<StoredOp>, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        lamport_ts: i64,
        #[diesel(sql_type = BigInt)]
        base_version: i64,
        #[diesel(sql_type = Bool)]
        conflict: bool,
    }
    let found = diesel::sql_query(
        "SELECT id::text, lamport_ts, base_version, conflict FROM collab_ops \
         WHERE resource_type = $1 AND resource_id = $2 \
           AND actor_id = $3 AND client_op_id = $4 \
         ORDER BY lamport_ts ASC LIMIT 1",
    )
    .bind::<Text, _>(ty)
    .bind::<Text, _>(id)
    .bind::<Text, _>(actor_id)
    .bind::<Text, _>(client_op_id)
    .get_result::<Row>(conn)
    .optional()?;
    Ok(found.map(|row| StoredOp {
        id: row.id,
        lamport: row.lamport_ts,
        base_version: row.base_version,
        conflict: row.conflict,
    }))
}

/// The revision a submitted operation takes, decided from the durable state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OpPlan {
    /// Lamport stamp of the appended operation.
    pub lamport: i64,
    /// The base the caller observed is behind the converged revision.
    pub conflict: bool,
    /// Converged revision after the commit.
    pub new_version: i64,
}

/// Plans one append from the state read inside the resource lock.
///
/// * The stamp clears `current_version`, every stamp already in the log and the
///   caller's base, so it is strictly greater than every revision any client can
///   have seen. Two conflicting operations from the same base therefore get
///   different stamps.
/// * A conflicting operation is appended but does not advance the converged
///   revision; resolution decides that later.
pub(super) fn plan_op(current_version: i64, log_latest: i64, base_version: i64) -> OpPlan {
    let lamport = current_version
        .max(log_latest)
        .max(base_version)
        .saturating_add(1);
    let conflict = base_version < current_version;
    OpPlan {
        lamport,
        conflict,
        new_version: if conflict { current_version } else { lamport },
    }
}
