//! Read/download resolution that honours `drive_shares` (#3207).
//!
//! A client addresses a Drive object as `(bucket, path)`. Inside user scope the
//! personal bucket and the `users/<uid>/` prefix belong to the caller, so the
//! old rule "always use the caller's scope" was right for the caller's own
//! files and wrong for everything else: a `drive_shares` row names the
//! *owner's* bucket and an owner-relative path, and prepending the recipient's
//! prefix built `user-<recipient>/users/<recipient>/users/<owner>/…`, which S3
//! answers with `NoSuchKey`.
//!
//! This module classifies what a request addresses — the caller's own scope,
//! another owner's tree, or two identities in one request — and resolves the
//! effective target from the grant:
//!
//! * own scope → caller bucket + caller prefix (unchanged behaviour);
//! * another owner → only a `drive_shares` row that covers the path is served,
//!   from the owner's bucket, and the key is rebuilt under `users/<owner>/`
//!   (never under the caller's prefix, never outside the owner's namespace);
//! * a mixture of two owners, or no grant → refused, fail closed.

use super::*;

/// One `drive_shares` row naming the caller as recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReadGrant {
    pub bucket: String,
    pub path: String,
}

/// The bucket and object key a read must use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReadTarget {
    pub bucket: String,
    pub key: String,
}

/// What a request addresses: the caller's own scope, another owner's tree, or
/// two identities at once (refused).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OwnerScope {
    Caller,
    Other(String),
    Ambiguous,
}

/// The `users/<id>/` prefix a path names, if it names one.
fn users_path_owner(path: &str) -> Option<String> {
    let trimmed = path.trim().trim_start_matches('/');
    let rest = trimmed.strip_prefix("users/")?;
    let segment = rest.split('/').next().unwrap_or("");
    (!segment.is_empty()).then(|| segment.to_string())
}

/// Decides whose tree a `(bucket, path)` request addresses.
///
/// A `user-<id>` bucket and a `users/<id>/` path are two statements about the
/// owner. They must agree, or exactly one of them must name the caller (the
/// shared-file flow sends the owner's bucket with the owner's path; a legacy
/// client kept its own bucket). Anything else mixes two other identities and is
/// refused instead of guessed.
pub(super) fn classify_owner(bucket: Option<&str>, path: &str, caller: &str) -> OwnerScope {
    let from_bucket = match bucket {
        Some(bucket) => user_scope::extract_user_from_bucket(bucket),
        None => None,
    }
    .filter(|id| !id.is_empty())
    .map(str::to_string);
    let from_path = users_path_owner(path);
    match (from_bucket, from_path) {
        (Some(from_bucket), Some(from_path)) if from_bucket != from_path => {
            if from_bucket == caller {
                // The client kept its own bucket but named a shared path.
                OwnerScope::Other(from_path)
            } else {
                OwnerScope::Ambiguous
            }
        }
        (Some(from_bucket), _) if from_bucket != caller => OwnerScope::Other(from_bucket),
        (_, Some(from_path)) if from_path != caller => OwnerScope::Other(from_path),
        _ => OwnerScope::Caller,
    }
}

/// Canonical key for an owner-relative path: always under `users/<owner>/`.
///
/// `normalize_path` has already dropped `.`/`..` segments, so prepending the
/// owner root cannot escape it: a traversal attempt only ever lands deeper
/// inside the same owner's namespace, where the grant check still decides.
pub(super) fn owner_key(owner: &str, path: &str) -> String {
    let normalized = normalize_path(path);
    let root = format!("users/{owner}");
    if normalized == root {
        format!("{root}/")
    } else if normalized.starts_with(&format!("{root}/")) {
        normalized
    } else {
        format!("{root}/{normalized}")
    }
}

fn path_covers(grant: &str, candidate: &str) -> bool {
    let grant = grant.trim_end_matches('/');
    if grant.is_empty() {
        return false;
    }
    candidate == grant
        || candidate
            .strip_prefix(grant)
            .map(|rest| rest.starts_with('/'))
            .unwrap_or(false)
}

/// Whether a stored share path covers the target key.
///
/// Shares written by the Drive UI store the full key (`users/<owner>/…`); rows
/// created by older clients store the owner-relative path. Both are accepted.
fn grant_covers(grant: &str, key: &str, owner_root: &str) -> bool {
    let normalized = normalize_path(grant);
    let relative = key.strip_prefix(owner_root).unwrap_or(key);
    path_covers(&normalized, key) || path_covers(&normalized, relative)
}

/// Serves `path` for `owner` only when a grant covers it.
///
/// `requested_bucket` is a hint, never authority: when the client names the
/// caller's own bucket (a stale UI state) the grant's bucket is used instead;
/// any other bucket must match the grant exactly. `None` when no row covers the
/// request, which the handler turns into 404.
pub(super) fn owner_read_target(
    owner: &str,
    requested_bucket: Option<&str>,
    caller_bucket: &str,
    path: &str,
    grants: &[ReadGrant],
) -> Option<ReadTarget> {
    let key = owner_key(owner, path);
    let owner_root = format!("users/{owner}/");
    let expected = requested_bucket
        .filter(|bucket| !bucket.is_empty() && *bucket != caller_bucket)
        .map(str::to_string)
        .unwrap_or_else(|| user_scope::get_user_bucket(owner));
    grants
        .iter()
        .filter(|grant| grant.bucket == expected)
        .find(|grant| grant_covers(&grant.path, &key, &owner_root))
        .map(|grant| ReadTarget {
            bucket: grant.bucket.clone(),
            key: key.clone(),
        })
}

#[derive(QueryableByName)]
struct ShareRow {
    #[diesel(sql_type = Text)]
    bucket: String,
    #[diesel(sql_type = Text)]
    path: String,
}

/// Every unexpired share naming the caller as recipient, `read` or `write`.
///
/// Both permissions grant reading, so the query only excludes expired rows. A
/// failing lookup yields no grants: the read is refused rather than guessed.
pub(super) fn load_read_grants(state: &AppState, user: &AuthenticatedUser) -> Vec<ReadGrant> {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("drive read: share lookup skipped (DB pool error): {e}");
            return Vec::new();
        }
    };
    let (email, uuid) = share_guard::recipient_candidates(user);
    let rows = diesel::sql_query(
        "SELECT bucket, path FROM drive_shares \
         WHERE (lower(recipient_id) = lower($1) OR lower(recipient_id) = lower($2)) \
           AND (expires_at IS NULL OR expires_at > NOW())",
    )
    .bind::<Text, _>(&uuid)
    .bind::<Text, _>(&email)
    .load::<ShareRow>(&mut conn);
    match rows {
        Ok(rows) => rows
            .into_iter()
            .map(|row| ReadGrant {
                bucket: row.bucket,
                path: row.path,
            })
            .collect(),
        Err(e) => {
            warn!("drive read: share lookup failed: {e}");
            Vec::new()
        }
    }
}

/// Resolves the bucket and key a read/download/open must use.
///
/// Bot scope keeps the historical resolution (org/bot buckets are guarded by
/// the tenant allow-list). A `user-<id>` bucket is personal whatever the
/// declared scope: the Shared tab can still carry `scope=bot` from another
/// tab, and a personal bucket never lives in bot scope. User scope is
/// owner-aware: the caller reads its own tree as before, a recipient reads the
/// owner's tree only through a grant.
pub(super) fn resolve_read_source(
    state: &AppState,
    user: &AuthenticatedUser,
    bucket: Option<&str>,
    path: &str,
    scope: Option<&FileScope>,
    user_id: Option<&str>,
) -> Result<ReadTarget, (StatusCode, Json<serde_json::Value>)> {
    let scope = scope.cloned().unwrap_or_default();
    let caller = get_user_id(user);
    let personal =
        matches!(scope, FileScope::User) || bucket.map(user_scope::is_user_bucket).unwrap_or(false);

    if !personal {
        let uid = effective_uid(state, user, user_id);
        let bucket = resolve_bucket(state, bucket, &scope, Some(&uid), None, user)?;
        let prefix = resolve_scope_prefix(&scope, &uid);
        let key = scoped_key(&prefix, path);
        // GHSA-p3r3-8r4v-hmp2: `scope=bot` must not make another user's
        // `users/<owner>/` subtree readable through the shared default bucket.
        if !crate::tenant_access::path_belongs_to_owner(&key, &caller)
            && !is_platform_admin(state, user)
        {
            warn!("drive read: bot scope addressed another user's tree: {key}");
            return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
        }
        return Ok(ReadTarget {
            bucket,
            key,
        });
    }

    match classify_owner(bucket, path, &caller) {
        OwnerScope::Caller => {
            let uid = effective_uid(state, user, user_id);
            let bucket = resolve_bucket(state, bucket, &scope, Some(&uid), None, user)?;
            // A personal bucket always carries the `users/<uid>/` prefix, even
            // when the request declared bot scope.
            let prefix = if user_scope::is_user_bucket(&bucket) {
                user_scope::resolve_key_prefix(&FileScope::User, &uid)
            } else {
                resolve_scope_prefix(&scope, &uid)
            };
            Ok(ReadTarget {
                bucket,
                key: scoped_key(&prefix, path),
            })
        }
        OwnerScope::Ambiguous => {
            warn!("drive read: refused a request mixing two user identities: {path}");
            Err(err(StatusCode::FORBIDDEN, "Access denied for this path"))
        }
        OwnerScope::Other(owner) => {
            // Platform support tooling may address another user's tree without
            // a share row, exactly as it may address any bucket.
            if is_platform_admin(state, user) {
                let bucket = bucket
                    .map(str::to_string)
                    .unwrap_or_else(|| user_scope::get_user_bucket(&owner));
                return Ok(ReadTarget {
                    bucket,
                    key: owner_key(&owner, path),
                });
            }
            let caller_bucket = user_scope::get_user_bucket(&caller);
            let grants = load_read_grants(state, user);
            owner_read_target(&owner, bucket, &caller_bucket, path, &grants).ok_or_else(|| {
                warn!(
                    "drive read: no share for user '{}' covering '{}' (owner '{}')",
                    caller, path, owner
                );
                err(StatusCode::NOT_FOUND, "File not found")
            })
        }
    }
}
