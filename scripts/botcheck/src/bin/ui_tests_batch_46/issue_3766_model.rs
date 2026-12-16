use super::support::url_encode;
use std::collections::{BTreeMap, BTreeSet};

pub const ROOT_PATH: &str = "acme.gbai";
pub const MY_FILES_PATH: &str = "acme.gbai/users.gbdrive/ana";
pub const BUCKET: &str = "acme.gborg";
pub const GUARD_SOURCE: &str = "drive/modules/05a_listing_guard.js";
pub const FILES_SOURCE: &str = "drive/modules/05_files.js";
pub const LOADER_SOURCE: &str = "drive/drive-module-loader.js";
pub const TABS_SOURCE: &str = "drive/modules/05_files_tabs.js";
pub const EVENTS_SOURCE: &str = "drive/modules/07_events.js";
pub const RENDER_SOURCE: &str = "drive/modules/06_render.js";

#[derive(Clone, Debug)]
pub struct DriveRow {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

pub fn row(name: &str, base_path: &str) -> DriveRow {
    DriveRow {
        name: name.to_string(),
        path: format!("{base_path}/{name}"),
        is_dir: false,
    }
}

fn drive_listing_key(tab: &str, backend: &str, bucket: &str, path: &str, scope: &str) -> String {
    format!("{tab}\u{0}{backend}\u{0}{bucket}\u{0}{path}\u{0}{scope}")
}

#[derive(Clone, Debug)]
pub struct SearchRequest {
    query: String,
    all_buckets: bool,
    generation: u64,
    listing_generation: u64,
    mount_generation: u64,
    tab: String,
    backend: String,
    bucket: String,
    path: String,
    scope: String,
}

impl SearchRequest {
    fn key(&self) -> String {
        drive_listing_key(
            &self.tab,
            &self.backend,
            &self.bucket,
            &self.path,
            &self.scope,
        )
    }
}

#[derive(Clone, Debug)]
struct ListRequest {
    generation: u64,
    key: String,
}

#[derive(Clone, Debug)]
enum PendingKind {
    Search(SearchRequest),
    List(ListRequest),
}

#[derive(Clone, Debug)]
pub struct RequestMeta {
    pub id: usize,
    pub endpoint: String,
}

pub struct DriveApp {
    pub current_tab: String,
    pub current_path: String,
    pub current_bucket: String,
    pub current_scope: String,
    pub current_backend: String,
    pub listing_generation: u64,
    pub search_generation: u64,
    pub search_state: Option<SearchRequest>,
    pub selected: BTreeSet<String>,
    pub selected_count_text: String,
    pub selection_bar_display: String,
    drive_selection_location: Option<String>,
    pub content_text: String,
    pub breadcrumb_text: String,
    pub notifications: Vec<(String, String)>,
    pub request_log: Vec<RequestMeta>,
    pending: BTreeMap<usize, PendingKind>,
    next_id: usize,
}

impl DriveApp {
    pub fn boot() -> Self {
        Self {
            current_tab: "root".to_string(),
            current_path: ROOT_PATH.to_string(),
            current_bucket: BUCKET.to_string(),
            current_scope: "bot".to_string(),
            current_backend: "otterio".to_string(),
            listing_generation: 0,
            search_generation: 0,
            search_state: None,
            selected: BTreeSet::new(),
            selected_count_text: "0".to_string(),
            selection_bar_display: "none".to_string(),
            drive_selection_location: None,
            content_text: String::new(),
            breadcrumb_text: "Root".to_string(),
            notifications: Vec::new(),
            request_log: Vec::new(),
            pending: BTreeMap::new(),
            next_id: 1,
        }
    }

    fn current_key(&self) -> String {
        drive_listing_key(
            &self.current_tab,
            &self.current_backend,
            &self.current_bucket,
            &self.current_path,
            &self.current_scope,
        )
    }

    fn begin_listing_request(&mut self) -> u64 {
        self.listing_generation += 1;
        self.listing_generation
    }

    fn clear_search_state(&mut self) {
        self.search_generation += 1;
        self.search_state = None;
    }

    fn begin_search_request(&mut self, query: &str, all_buckets: bool) -> SearchRequest {
        self.search_generation += 1;
        let request = SearchRequest {
            query: query.to_string(),
            all_buckets,
            generation: self.search_generation,
            listing_generation: self.listing_generation,
            mount_generation: 0,
            tab: self.current_tab.clone(),
            backend: self.current_backend.clone(),
            bucket: self.current_bucket.clone(),
            path: self.current_path.clone(),
            scope: self.current_scope.clone(),
        };
        self.search_state = Some(request.clone());
        request
    }

    fn is_search_current(&self, request: &SearchRequest) -> bool {
        request.generation == self.search_generation
            && request.listing_generation == self.listing_generation
            && request.mount_generation == 0
            && self.current_key() == request.key()
    }

    fn is_listing_current(&self, request: &ListRequest) -> bool {
        request.generation == self.listing_generation && self.current_key() == request.key()
    }

    fn update_selection_bar(&mut self) {
        self.selected_count_text = self.selected.len().to_string();
        self.selection_bar_display = if self.selected.is_empty() {
            "none".to_string()
        } else {
            "flex".to_string()
        };
    }

    fn update_breadcrumb(&mut self) {
        let parts: Vec<&str> = self
            .current_path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        self.breadcrumb_text = format!("My Drive / {}", parts.join(" / "));
    }

    fn push_request(&mut self, endpoint: String, kind: PendingKind) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.request_log.push(RequestMeta { id, endpoint });
        self.pending.insert(id, kind);
        id
    }

    pub fn search_files(&mut self, query: &str, all_buckets: bool) -> usize {
        let request = self.begin_search_request(query, all_buckets);
        self.content_text = format!(
            "Searching {}...",
            if all_buckets {
                "every folder and bucket"
            } else {
                "this folder"
            }
        );
        let mut endpoint = format!(
            "/search?query={}&all_buckets={}&content=true",
            url_encode(&request.query),
            if request.all_buckets { "true" } else { "false" }
        );
        if request.backend == "local" {
            endpoint.push_str("&backend=local&root=home");
        } else {
            if !request.bucket.is_empty() {
                endpoint.push_str(&format!("&bucket={}", url_encode(&request.bucket)));
            }
            endpoint.push_str(&format!("&scope={}", url_encode(&request.scope)));
        }
        self.push_request(endpoint, PendingKind::Search(request))
    }

    pub fn load_files(&mut self, path: &str, bucket: &str) -> usize {
        if !path.is_empty() {
            self.current_path = path.to_string();
        }
        if !bucket.is_empty() {
            self.current_bucket = bucket.to_string();
        }
        let selection_location = format!(
            "{}\u{0}{}\u{0}{}",
            self.current_bucket, self.current_path, self.current_scope
        );
        if self.drive_selection_location.as_deref() != Some(selection_location.as_str()) {
            self.selected.clear();
            self.update_selection_bar();
            self.drive_selection_location = Some(selection_location);
        }
        let generation = self.begin_listing_request();
        self.content_text = "Loading files...".to_string();
        self.update_breadcrumb();
        let key = self.current_key();
        let endpoint = format!(
            "/list?bucket={}&path={}&scope={}&limit=200",
            url_encode(&self.current_bucket),
            url_encode(&self.current_path),
            url_encode(&self.current_scope)
        );
        let request = ListRequest { generation, key };
        self.push_request(endpoint, PendingKind::List(request))
    }

    pub fn switch_to_my_files(&mut self) {
        self.current_tab = "myfiles".to_string();
        self.selected.clear();
        self.update_selection_bar();
        self.current_path.clear();
        self.begin_listing_request();
        self.clear_search_state();
        self.current_path = MY_FILES_PATH.to_string();
        self.current_scope = "bot".to_string();
        let bucket = self.current_bucket.clone();
        let path = self.current_path.clone();
        self.load_files(&path, &bucket);
    }

    fn resolve_request(&mut self, id: usize, result: Result<Vec<DriveRow>, String>) {
        let kind = match self.pending.remove(&id) {
            Some(kind) => kind,
            None => return,
        };
        match kind {
            PendingKind::Search(request) => {
                if !self.is_search_current(&request) {
                    return;
                }
                match result {
                    Err(error) => {
                        self.content_text = format!("Search unavailable: {error}");
                    }
                    Ok(files) => {
                        if files.is_empty() {
                            self.content_text = format!(
                                "No matches for \"{}\". Search covers file names and text inside files.",
                                request.query
                            );
                            return;
                        }
                        self.content_text = files
                            .iter()
                            .map(|item| item.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        self.notifications.push((
                            format!("Found {} result(s)", files.len()),
                            "success".to_string(),
                        ));
                    }
                }
            }
            PendingKind::List(request) => {
                if !self.is_listing_current(&request) {
                    return;
                }
                match result {
                    Ok(files) => {
                        if files.is_empty() {
                            self.content_text = "No files".to_string();
                        } else {
                            self.content_text = files
                                .iter()
                                .map(|item| {
                                    if item.is_dir {
                                        format!("{} (folder)", item.name)
                                    } else {
                                        item.name.clone()
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(" ");
                        }
                    }
                    Err(error) => {
                        self.content_text = format!("This list could not be loaded: {error}");
                    }
                }
            }
        }
    }

    pub fn resolve(&mut self, id: usize, files: Vec<DriveRow>) {
        self.resolve_request(id, Ok(files));
    }

    pub fn reject(&mut self, id: usize, error: &str) {
        self.resolve_request(id, Err(error.to_string()));
    }

    pub fn toggle_selection(&mut self, path: &str) {
        if self.selected.contains(path) {
            self.selected.remove(path);
        } else {
            self.selected.insert(path.to_string());
        }
        self.update_selection_bar();
    }

    pub fn last_endpoint(&self) -> &str {
        self.request_log
            .last()
            .map(|meta| meta.endpoint.as_str())
            .unwrap_or("")
    }

    pub fn request_count(&self) -> usize {
        self.request_log.len()
    }
}
