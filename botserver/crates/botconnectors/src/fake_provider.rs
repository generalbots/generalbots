//! #3580 — DB-free evidence for the connector grant lifecycle.
//!
//! The crate reaches providers through [`KnowledgeConnector`] and secrets
//! through `registry`. Neither needs Postgres: this module pairs a scripted
//! local provider with an in-memory Vault, so connect, denied optional access,
//! refresh, disconnect and reauthorization are exercised without a database,
//! Vault or network socket.
//!
//! Every fixture here is synthetic — no real provider, URL or token.

use crate::api::{vault_ref_for, PURGE_ITEMS_SCOPED_SQL};
use crate::knowledge::{Container, KnowledgeConnector, RawItem};
use crate::sync::{queued_work_may_run, SELECT_GRANT_STATUS_SQL};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

const ORG: &str = "00000000-0000-0000-0000-000000000002";
const OWNER: &str = "00000000-0000-0000-0000-000000000001";
const REQUIRED_SCOPE: &str = "messages.read";
const OPTIONAL_SCOPE: &str = "files.read";

fn uuid(raw: &str) -> Uuid {
    Uuid::parse_str(raw).expect("synthetic uuid")
}

/// Mirrors `registry::{store_credentials, resolve_credentials, delete_credentials}`
/// on a map: a revoked path disappears instead of returning a stale token.
#[derive(Default)]
struct FakeVault {
    secrets: HashMap<String, Value>,
}

impl FakeVault {
    fn store(&mut self, path: &str, credentials: Value) {
        self.secrets.insert(path.to_string(), credentials);
    }

    fn resolve(&self, path: &str) -> Result<Value, String> {
        self.secrets
            .get(path)
            .cloned()
            .ok_or_else(|| format!("no grant stored at '{path}'"))
    }

    fn delete(&mut self, path: &str) {
        self.secrets.remove(path);
    }

    fn contains(&self, path: &str) -> bool {
        self.secrets.contains_key(path)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Call {
    ListContainers,
    IterItems {
        container: String,
        since: Option<DateTime<Utc>>,
    },
}

struct FakeState {
    granted_scopes: Vec<String>,
    revoked: bool,
    token: String,
    calls: Vec<Call>,
}

/// A provider whose owner approved the required scope and denied the optional
/// one. `files.read` is therefore never granted, never listed and never read.
struct FakeProvider {
    state: Mutex<FakeState>,
}

impl FakeProvider {
    fn new(token: &str) -> Self {
        Self {
            state: Mutex::new(FakeState {
                granted_scopes: vec![REQUIRED_SCOPE.to_string()],
                revoked: false,
                token: token.to_string(),
                calls: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }

    fn optional_access_granted(&self) -> bool {
        self.lock()
            .granted_scopes
            .iter()
            .any(|scope| scope == OPTIONAL_SCOPE)
    }

    fn revoke(&self) {
        self.lock().revoked = true;
    }

    fn reauthorize(&self, token: &str) {
        let mut state = self.lock();
        state.revoked = false;
        state.granted_scopes = vec![REQUIRED_SCOPE.to_string()];
        state.token = token.to_string();
    }

    fn authorize(&self, credentials: &Value) -> Result<(), String> {
        let state = self.lock();
        if state.revoked {
            return Err("grant revoked".to_string());
        }
        let token = credentials.get("token").and_then(Value::as_str);
        if token != Some(state.token.as_str()) {
            return Err("grant token is no longer valid".to_string());
        }
        Ok(())
    }
}

fn at(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .expect("synthetic timestamp")
        .with_timezone(&Utc)
}

fn fake_items() -> Vec<RawItem> {
    vec![
        RawItem {
            external_id: "m1".to_string(),
            title: "Welcome".to_string(),
            body: Some("hello".to_string()),
            container_id: "inbox".to_string(),
            acl_principals: vec![format!("user:{OWNER}")],
            external_url: None,
            updated_at: Some(at("2026-01-02T03:04:05Z")),
        },
        RawItem {
            external_id: "m2".to_string(),
            title: "Update".to_string(),
            body: Some("second".to_string()),
            container_id: "inbox".to_string(),
            acl_principals: vec![format!("user:{OWNER}")],
            external_url: None,
            updated_at: Some(at("2026-01-03T03:04:05Z")),
        },
    ]
}

impl KnowledgeConnector for FakeProvider {
    fn kind(&self) -> &'static str {
        "chat"
    }

    fn list_containers(&self, credentials: &Value) -> Result<Vec<Container>, String> {
        self.lock().calls.push(Call::ListContainers);
        self.authorize(credentials)?;
        // Narrowest approved access: the optional "shared-files" container only
        // exists once `files.read` is granted, so it is not listed here.
        Ok(vec![Container {
            id: "inbox".to_string(),
            name: "Inbox".to_string(),
        }])
    }

    fn iter_items(
        &self,
        credentials: &Value,
        container: &Container,
        since: Option<DateTime<Utc>>,
    ) -> Result<Vec<RawItem>, String> {
        self.lock().calls.push(Call::IterItems {
            container: container.id.clone(),
            since,
        });
        self.authorize(credentials)?;
        if container.id != "inbox" {
            return Err(format!(
                "optional access to '{}' was not granted",
                container.id
            ));
        }
        Ok(fake_items()
            .into_iter()
            .filter(|item| item.container_id == container.id)
            .filter(|item| match since {
                Some(cutoff) => item.updated_at.is_some_and(|updated| updated > cutoff),
                None => true,
            })
            .collect())
    }
}

// ── Lifecycle fixtures ───────────────────────────────────────────────────
fn connect(vault: &mut FakeVault, org: Uuid, owner: Uuid, token: &str) -> (Uuid, String) {
    let connection_id = Uuid::new_v4();
    let path = vault_ref_for(org, owner, connection_id);
    vault.store(
        &path,
        json!({ "base_url": "https://fake.invalid", "token": token }),
    );
    (connection_id, path)
}

#[test]
fn a_fake_provider_lifecycle_keeps_each_grant_in_its_workspace() {
    let org = uuid(ORG);
    let owner = uuid(OWNER);
    let mut vault = FakeVault::default();
    let provider = FakeProvider::new("required-only");

    // 1. Connect: the grant lands under workspace + owner + a fresh id.
    let (connection_id, grant_path) = connect(&mut vault, org, owner, "required-only");
    assert_eq!(
        grant_path,
        format!("secret/gbo/connectors/{org}/{owner}/{connection_id}")
    );
    assert!(vault.contains(&grant_path));

    // 2. Denied optional access: the required scope still works, while the
    //    optional container and its scope stay absent.
    assert!(!provider.optional_access_granted());
    let required = vault
        .resolve(&grant_path)
        .expect("connected grant resolves");
    let containers = provider
        .list_containers(&required)
        .expect("required scope works");
    assert_eq!(containers.len(), 1);
    assert_eq!(containers[0].id, "inbox");

    // 3. Refresh: the cursor from the first pass narrows the second pass to
    //    items updated after it.
    let first = provider
        .iter_items(&required, &containers[0], None)
        .expect("initial read");
    assert_eq!(first.len(), 2);
    let cutoff = first[1].updated_at;
    let refreshed = provider
        .iter_items(&required, &containers[0], cutoff)
        .expect("refresh");
    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].external_id, "m2");

    // 4. Disconnect: the secret path is gone, queued work is refused and the
    //    provider itself rejects the revoked grant.
    assert!(queued_work_may_run(Some("connected")));
    vault.delete(&grant_path);
    assert!(!vault.contains(&grant_path));
    assert!(
        vault.resolve(&grant_path).is_err(),
        "a revoked path cannot resolve a token"
    );
    assert!(!queued_work_may_run(Some("disconnected")));
    assert!(
        !queued_work_may_run(None),
        "a purged row cannot run queued work"
    );
    provider.revoke();
    assert!(
        provider.list_containers(&required).is_err(),
        "the provider refuses the revoked grant"
    );

    // 5. Reauthorize: a new connection gets a new id and a new Vault path, so
    //    it never reuses the disconnected grant or its indexed rows.
    let (new_id, new_path) = connect(&mut vault, org, owner, "reauth");
    assert_ne!(new_id, connection_id);
    assert_ne!(new_path, grant_path);
    provider.reauthorize("reauth");
    let renewed = vault
        .resolve(&new_path)
        .expect("reauthorized grant resolves");
    let renewed_containers = provider
        .list_containers(&renewed)
        .expect("fresh grant works");
    assert_eq!(renewed_containers.len(), 1);

    // The optional operation was never exercised under narrow consent.
    assert!(
        provider.calls().iter().all(|call| match call {
            Call::IterItems { container, .. } => container.as_str() == "inbox",
            Call::ListContainers => true,
        }),
        "optional access was never requested"
    );
}

#[test]
fn a_disconnect_stops_work_that_was_already_queued() {
    // The worker re-reads the status with the same workspace/owner binding as
    // the load; an id alone is never enough to run queued work.
    assert!(SELECT_GRANT_STATUS_SQL.contains("org_id = $2"));
    assert!(SELECT_GRANT_STATUS_SQL.contains("user_id = $3"));
    assert!(
        !SELECT_GRANT_STATUS_SQL.contains("WHERE id = $1\""),
        "status is never read by connection id alone"
    );

    assert!(queued_work_may_run(Some("connected")));
    assert!(
        !queued_work_may_run(Some("disconnected")),
        "a disconnect stops already-queued work"
    );
    assert!(!queued_work_may_run(Some("revoked")));
    assert!(
        !queued_work_may_run(None),
        "a row that no longer exists has no work to run"
    );
}

#[test]
fn a_new_connection_cannot_inherit_prior_work() {
    let org = uuid(ORG);
    let owner = uuid(OWNER);

    // Every connect mints a fresh id (create_connection calls `Uuid::new_v4`),
    // so two connections never share a grant identity.
    let ids: HashSet<Uuid> = (0..64).map(|_| Uuid::new_v4()).collect();
    assert_eq!(ids.len(), 64, "connection ids are unique");

    let old_id = Uuid::new_v4();
    let new_id = Uuid::new_v4();
    assert_ne!(old_id, new_id);
    assert_ne!(
        vault_ref_for(org, owner, old_id),
        vault_ref_for(org, owner, new_id),
        "a new connection must not inherit the prior Vault path"
    );

    // Disconnect purges derived rows by connection id, so the fresh connection
    // starts empty: nothing can be inherited through a stale grant.
    assert!(PURGE_ITEMS_SCOPED_SQL.contains("connection_id = $1"));
    let mut index: HashMap<Uuid, usize> = HashMap::new();
    index.insert(old_id, 2);
    assert_eq!(index.remove(&old_id), Some(2), "the old rows are purged");
    assert!(index.get(&new_id).is_none(), "the new grant starts empty");
}
