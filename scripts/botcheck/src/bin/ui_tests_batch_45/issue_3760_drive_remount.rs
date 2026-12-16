use super::support::{require_match, require_text, suite};

const MY_FILES_PATH: &str = "acme.gbai/users.gbdrive/ana";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Content {
    Loading,
    Rows(Vec<String>),
    Error {
        alert: bool,
        retry: bool,
        retry_onclick: String,
    },
}

#[derive(Clone, Debug)]
struct Root {
    content: Content,
}

#[derive(Clone, Debug)]
struct PendingList {
    endpoint: String,
    root_id: usize,
    listing_generation: u64,
    resolved: Option<Result<Vec<String>, String>>,
}

#[derive(Clone, Debug)]
struct DriveModel {
    roots: Vec<Root>,
    mount_root: Option<usize>,
    mount_generation: u64,
    listing_generation: u64,
    current_bucket: String,
    current_path: String,
    list_requests: Vec<PendingList>,
    fail_next_list: bool,
}

impl DriveModel {
    fn new() -> Self {
        Self {
            roots: Vec::new(),
            mount_root: None,
            mount_generation: 0,
            listing_generation: 0,
            current_bucket: String::new(),
            current_path: String::new(),
            list_requests: Vec::new(),
            fail_next_list: false,
        }
    }

    fn make_root(&mut self) -> usize {
        let id = self.roots.len();
        self.roots.push(Root {
            content: Content::Loading,
        });
        id
    }

    fn reset_discovery(&mut self) {
        self.current_bucket.clear();
        self.current_path.clear();
    }

    fn begin_listing_request(&mut self) {
        self.listing_generation += 1;
    }

    fn dispose_drive_mount(&mut self) {
        if self.mount_root.is_none() && self.mount_generation == 0 {
            return;
        }
        self.mount_root = None;
        self.mount_generation += 1;
        self.reset_discovery();
        self.begin_listing_request();
    }

    fn begin_mount(&mut self, root_id: usize) {
        if self.mount_root == Some(root_id) {
            return;
        }
        if self.mount_root.is_some() {
            self.dispose_drive_mount();
        }
        self.mount_root = Some(root_id);
        self.mount_generation += 1;
        self.reset_discovery();
        self.begin_listing_request();
    }

    fn list_endpoint(&self) -> String {
        format!(
            "/list?backend=otterio&bucket={}&path={}&scope=user",
            self.current_bucket,
            MY_FILES_PATH.replace('/', "%2F")
        )
    }

    fn load_files(&mut self, root_id: usize) {
        if let Some(root) = self.roots.get_mut(root_id) {
            root.content = Content::Loading;
        }
        if self.mount_root != Some(root_id) {
            return;
        }
        if !self.current_bucket.is_empty() && self.current_path.is_empty() {
            self.current_path = MY_FILES_PATH.to_string();
        }
        self.begin_listing_request();
        let generation = self.listing_generation;
        if self.fail_next_list {
            self.fail_next_list = false;
            if let Some(root) = self.roots.get_mut(root_id) {
                root.content = Content::Error {
                    alert: true,
                    retry: true,
                    retry_onclick: "DriveModule.loadFiles()".to_string(),
                };
            }
            return;
        }
        let endpoint = self.list_endpoint();
        self.list_requests.push(PendingList {
            endpoint,
            root_id,
            listing_generation: generation,
            resolved: None,
        });
    }

    fn open_root(&mut self, root_id: usize) {
        self.begin_mount(root_id);
        // fetchUserInfo resolves the org bucket from /api/auth/me.
        self.current_bucket = "acme.gborg".to_string();
        self.current_path = MY_FILES_PATH.to_string();
        self.load_files(root_id);
    }

    fn resolve_list(&mut self, index: usize, result: Result<Vec<String>, String>) {
        let Some(request) = self.list_requests.get_mut(index) else {
            return;
        };
        if request.resolved.is_some() {
            return;
        }
        request.resolved = Some(result.clone());
        let root_id = request.root_id;
        let generation = request.listing_generation;
        if generation != self.listing_generation || self.mount_root != Some(root_id) {
            return;
        }
        let Some(root) = self.roots.get_mut(root_id) else {
            return;
        };
        match result {
            Ok(rows) => root.content = Content::Rows(rows),
            Err(_) => {
                root.content = Content::Error {
                    alert: true,
                    retry: true,
                    retry_onclick: "DriveModule.loadFiles()".to_string(),
                };
            }
        }
    }

    fn content(&self, root_id: usize) -> Content {
        self.roots[root_id].content.clone()
    }

    fn rows(&self, root_id: usize) -> Vec<String> {
        match &self.roots[root_id].content {
            Content::Rows(rows) => rows.clone(),
            _ => Vec::new(),
        }
    }

    fn inner_html(&self, root_id: usize) -> String {
        match &self.roots[root_id].content {
            Content::Loading => "loading-state".to_string(),
            Content::Rows(rows) => format!("rows:{}", rows.join(",")),
            Content::Error {
                alert,
                retry,
                retry_onclick,
            } => {
                let mut html = String::new();
                if *alert {
                    html.push_str("role=\"alert\" ");
                }
                if *retry {
                    html.push_str("Retry ");
                }
                html.push_str(retry_onclick);
                html
            }
        }
    }
}

#[test]
fn drive_remount_sources_reset_generation_and_keep_retry_in_place() {
    let state = suite("drive/modules/01_state.js");
    let discover = suite("drive/modules/04_discover.js");
    let guard = suite("drive/modules/05a_listing_guard.js");
    let files = suite("drive/modules/05_files.js");
    let init = suite("drive/modules/99_init.js");

    require_text(&state, "let driveMountRoot = null;", "mounted root is module state");
    require_text(&init, "function beginDriveMount()", "begin mount helper");
    require_text(
        &init,
        "if (driveMountRoot === root) return null;",
        "same root is not remounted",
    );
    require_text(&init, "driveMountRoot = root;", "new root replaces mount");
    require_text(&init, "driveMountRoot = null;", "unmount releases root");
    require_text(&init, "currentBucket = \"\";", "remount resets bucket");
    require_text(&init, "currentPath = \"\";", "remount resets path");
    require_text(&init, "resetDriveDiscovery();", "remount resets discovery");
    require_text(
        &init,
        "checkDriveMount: mountDriveIfNeeded",
        "DriveModule exposes checkDriveMount",
    );
    require_text(
        &init,
        "unmountDriveApp: disposeDriveMount",
        "DriveModule exposes unmountDriveApp",
    );
    require_match(
        &discover,
        r"(?s)async function resolveDriveBucket.*?mountGeneration !== driveMountGeneration",
        "discovery drops stale mount resolutions",
    );
    require_text(
        &guard,
        "function beginDriveListingRequest()",
        "listing generation helper",
    );
    require_text(
        &guard,
        "if (!target || target.generation !== driveListingGeneration) return false;",
        "stale listing target is rejected",
    );
    require_match(
        &files,
        r"(?s)async function loadFiles.*?showDriveListingLoading\(content\)",
        "load starts with loading placeholder",
    );
    require_text(
        &files,
        "if (!isDriveListingCurrent(target)) return;",
        "late list response cannot paint",
    );
    require_text(&files, "role=\"alert\"", "failure announces alert");
    require_text(
        &files,
        "DriveModule.loadFiles()",
        "failure Retry reloads the list",
    );
    require_text(&files, "content.innerHTML = failureHtml;", "failure replaces loading");
}

#[test]
fn remount_uses_fresh_root_generation_and_ignores_closed_window_response() {
    let mut drive = DriveModel::new();
    let first = drive.make_root();
    drive.open_root(first);
    assert_eq!(drive.list_requests.len(), 1, "first mount issues one list request");
    assert!(
        drive.list_requests[0]
            .endpoint
            .contains("path=acme.gbai%2Fusers.gbdrive%2Fana"),
        "first mount lists the My Files path"
    );
    assert_eq!(drive.content(first), Content::Loading);

    drive.dispose_drive_mount();
    assert_eq!(drive.mount_root, None, "closing window releases mounted root");
    assert_eq!(drive.mount_generation, 2, "closing bumps mount generation");

    let second = drive.make_root();
    drive.begin_mount(second);
    drive.current_bucket = "acme.gborg".to_string();
    drive.current_path = MY_FILES_PATH.to_string();
    drive.load_files(second);
    assert_eq!(drive.list_requests.len(), 2, "reopening issues a fresh list request");
    assert_eq!(
        drive.list_requests[1].endpoint, drive.list_requests[0].endpoint,
        "remount resolves discovery before building My Files path"
    );
    assert_eq!(drive.content(second), Content::Loading);

    drive.resolve_list(1, Ok(vec!["fresh.txt".to_string()]));
    assert_eq!(drive.rows(second), vec!["fresh.txt"]);
    assert!(!drive.inner_html(second).contains("loading-state"));
    assert!(!drive.inner_html(second).contains("stale.txt"));

    drive.resolve_list(0, Ok(vec!["stale.txt".to_string()]));
    assert!(!drive.inner_html(second).contains("stale.txt"));
    assert!(drive.inner_html(second).contains("fresh.txt"));
}

#[test]
fn failed_remount_clears_loading_and_shows_in_place_retry() {
    let mut drive = DriveModel::new();
    let root = drive.make_root();
    drive.fail_next_list = true;
    drive.open_root(root);
    let html = drive.inner_html(root);
    assert!(!html.contains("loading-state"), "loading placeholder cleared");
    assert!(html.contains("role=\"alert\""), "failure is announced");
    assert!(html.contains("Retry"), "failure shows in-place Retry");
    assert!(
        html.contains("DriveModule.loadFiles()"),
        "Retry reloads the list instead of desktop"
    );
}
