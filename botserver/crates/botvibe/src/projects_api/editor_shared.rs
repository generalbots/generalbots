//! Project text collaboration over the authenticated workspace REST surface.

mod disk;

use super::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const PRESENCE_TTL: Duration = Duration::from_secs(16);
const REPLAY_TTL: Duration = Duration::from_secs(3600);
const MAX_ROOMS: usize = 128;
const MAX_CLIENTS: usize = 64;

#[derive(Clone, Default)]
pub(super) struct SharedFiles(Arc<Mutex<Rooms>>);

#[derive(Default)]
pub(super) struct Rooms(HashMap<RoomKey, Room>);

#[derive(Clone, Eq, Hash, PartialEq)]
struct RoomKey {
    project: Uuid,
    workspace: String,
    path: String,
}

struct Room {
    file_id: Uuid,
    disk_id: disk::FileIdentity,
    clients: HashMap<(Uuid, Uuid), Client>,
    seen: Instant,
}

struct Client {
    name: String,
    sequence: u64,
    present: bool,
    writing: bool,
    seen: Instant,
}

#[derive(Deserialize)]
pub(super) struct SyncRequest {
    path: String,
    client_id: Uuid,
    file_id: Option<Uuid>,
    revision: Option<String>,
    edit: Option<Edit>,
    #[serde(default)]
    leave: bool,
}

#[derive(Deserialize)]
struct Edit {
    sequence: u64,
    start: usize,
    end: usize,
    insert: String,
}

#[derive(Serialize)]
struct SyncResponse {
    file_id: Uuid,
    revision: String,
    content: Option<String>,
    acknowledged: u64,
    can_write: bool,
    participants: Vec<String>,
}

impl SharedFiles {
    pub(super) fn lock(&self) -> Result<MutexGuard<'_, Rooms>, StatusCode> {
        self.0.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
    }
}

fn file_key(path: &str) -> String {
    let is_separator = |c| c == '/' || (cfg!(windows) && c == '\\');
    let path = path
        .split(is_separator)
        .filter(|part| !part.is_empty() && *part != ".")
        .map(|part| if cfg!(windows) { part.trim_end_matches(['.', ' ']) } else { part })
        .collect::<Vec<_>>()
        .join("/");
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path
    }
}

impl Rooms {
    pub(super) fn is_editing(&self, workspace: &str, path: &str) -> bool {
        let path = file_key(path);
        self.0.iter().any(|(key, room)| {
            key.workspace == workspace
                && key.path == path
                && room.clients.values().any(|client| client.writing && client.is_present())
        })
    }

    fn sweep(&mut self) {
        self.0.retain(|_, room| room.seen.elapsed() < REPLAY_TTL);
    }
}

impl Client {
    fn is_present(&self) -> bool {
        self.present && self.seen.elapsed() < PRESENCE_TTL
    }

    fn accepts(&self, edit: &Edit, current: &str, base: Option<&str>, can_write: bool) -> bool {
        can_write
            && self.sequence.checked_add(1) == Some(edit.sequence)
            && base == Some(current)
    }
}

fn error(status: StatusCode, code: &str) -> Response {
    (status, Json(serde_json::json!({ "code": code }))).into_response()
}

fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 1024
        && !path.contains([':', '\\'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.eq_ignore_ascii_case(".git")
                && (!cfg!(windows) || !part.ends_with(['.', ' ']))
        })
}

pub(super) async fn sync(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(shared): Extension<SharedFiles>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<SyncRequest>,
) -> Response {
    if !user.is_authenticated() {
        return error(StatusCode::UNAUTHORIZED, "access");
    }
    if !valid_path(&req.path) || req.client_id.is_nil() {
        return error(StatusCode::BAD_REQUEST, "unsupported");
    }
    let role = match rbac.resolve_membership_role(user.user_id, project_id) {
        Ok(Some(role)) => role,
        Ok(None) => return error(StatusCode::FORBIDDEN, "access"),
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    let project = match registry.get(project_id) {
        Ok(Some(project)) => project,
        Ok(None) => return error(StatusCode::NOT_FOUND, "missing"),
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    if !project.org_id.is_nil() && user.organization_id != Some(project.org_id) {
        return error(StatusCode::FORBIDDEN, "access");
    }

    let workspace = workspace_key(&project);
    match unique_workspace(&registry, project_id, &workspace) {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported"),
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
    let key = RoomKey { project: project_id, workspace, path: file_key(&req.path) };
    let Ok(mut shared) = shared.lock() else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    };
    shared.sweep();
    let client_key = (user.user_id, req.client_id);
    if req.leave {
        if let Some(room) = shared.0.get_mut(&key).filter(|room| Some(room.file_id) == req.file_id) {
            if let Some(client) = room.clients.get_mut(&client_key) {
                client.present = false;
            }
        }
        return StatusCode::NO_CONTENT.into_response();
    }

    let file_path = match harness::resolve_workspace_path(&key.workspace, &req.path) {
        Ok(path) => path,
        Err(_) => return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported"),
    };
    let mut disk = match disk::Snapshot::read(&file_path) {
        Ok(disk) => disk,
        Err(status) => return snapshot_error(status),
    };
    let existing = shared.0.get(&key);
    let same_disk = existing.is_some_and(|room| room.disk_id == disk.identity);
    if let Some(file_id) = req.file_id {
        if !same_disk || existing.map(|room| room.file_id) != Some(file_id) {
            return error(StatusCode::GONE, "changed_identity");
        }
    } else if !same_disk {
        if existing.is_none() && shared.0.len() >= MAX_ROOMS {
            return error(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
        }
        shared.0.insert(key.clone(), Room {
            file_id: Uuid::new_v4(), disk_id: disk.identity, clients: HashMap::new(), seen: Instant::now(),
        });
    }
    let Some(room) = shared.0.get_mut(&key) else {
        return error(StatusCode::GONE, "changed_identity");
    };
    let can_write = role >= ProjectRole::Developer && disk.writable;
    room.seen = Instant::now();
    room.clients.retain(|_, client| client.seen.elapsed() < REPLAY_TTL);
    if req.file_id.is_some() && !room.clients.contains_key(&client_key) {
        return error(StatusCode::GONE, "changed_identity");
    }
    if room.clients.len() >= MAX_CLIENTS && !room.clients.contains_key(&client_key) {
        return error(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    }
    let client = room.clients.entry(client_key).or_insert_with(|| Client {
        name: user.metadata.get("display_name").unwrap_or(&user.username)
            .chars().filter(|c| !c.is_control()).take(96).collect(),
        sequence: 0,
        present: true,
        writing: can_write,
        seen: Instant::now(),
    });
    client.present = true;
    client.writing = can_write;
    client.seen = Instant::now();
    if let Some(edit) = req.edit.as_ref().filter(|edit| {
        req.file_id.is_some() && client.accepts(edit, &disk.revision, req.revision.as_deref(), can_write)
    }) {
        let content = match disk::apply_edit(&disk.content, edit) {
            Some(content) => content,
            None => return error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_edit"),
        };
        if content != disk.content {
            match disk.replace(&file_path, content) {
                Ok(snapshot) => {
                    room.disk_id = snapshot.identity;
                    disk = snapshot;
                }
                Err(status) => return snapshot_error(status),
            }
        }
        client.sequence = edit.sequence;
    }
    let acknowledged = client.sequence;
    let participants = room.clients.iter().filter(|(_, client)| client.is_present())
        .map(|((user_id, _), client)| (&client.name, user_id))
        .collect::<BTreeSet<_>>().into_iter().map(|(name, _)| name.clone()).collect();
    let send_content = req.file_id.is_none() || req.revision.as_deref() != Some(disk.revision.as_str());
    (
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(SyncResponse {
            file_id: room.file_id,
            revision: disk.revision,
            content: send_content.then_some(disk.content),
            acknowledged,
            can_write,
            participants,
        }),
    ).into_response()
}

fn unique_workspace(registry: &ProjectRegistryRef, id: Uuid, key: &str) -> Result<bool, String> {
    #[derive(diesel::QueryableByName)]
    struct ProjectName {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
    }

    // Older workspaces are named by a normalized project name, although
    // the registry permits the same name on different branches. A shared
    // session needs exactly one project identity for this on-disk workspace.
    let mut conn = registry.conn()?;
    let other_names = diesel::sql_query("SELECT name FROM vibe_projects WHERE id <> $1")
        .bind::<diesel::sql_types::Uuid, _>(id)
        .load::<ProjectName>(&mut conn)
        .map_err(|err| err.to_string())?;
    Ok(!other_names.iter().any(|project| VmLifecycle::alm_repo(&project.name) == key))
}

fn snapshot_error(status: StatusCode) -> Response {
    error(status, match status {
        StatusCode::NOT_FOUND => "missing",
        StatusCode::UNSUPPORTED_MEDIA_TYPE => "unsupported",
        StatusCode::CONFLICT => "retry",
        _ => "unavailable",
    })
}

#[cfg(test)]
mod tests;
