use super::support::OrAssert;
use super::support::{require_text, suite};

const ROOT_PATH: &str = "acme.gbai";
const MY_FILES_PATH: &str = "acme.gbai/users.gbdrive/ana";

#[derive(Clone)]
struct PendingRequest {
    generation: usize,
    target_key: String,
    bucket: String,
    path: String,
    scope: String,
}

struct RaceModel {
    current_tab: String,
    current_gborg_bucket: Option<String>,
    current_gborg_branch: Option<String>,
    current_bucket: String,
    current_path: String,
    current_scope: String,
    current_backend: String,
    listing_generation: usize,
    listing_scope_key: String,
    calls: Vec<(String, String, String)>,
    pending: Vec<PendingRequest>,
    rendered: Vec<Vec<String>>,
    content_text: String,
}

impl RaceModel {
    fn new() -> Self {
        Self {
            current_tab: "myfiles".to_string(),
            current_gborg_bucket: Some("acme.gborg".to_string()),
            current_gborg_branch: Some("acme".to_string()),
            current_bucket: "acme.gborg".to_string(),
            current_path: String::new(),
            current_scope: "user".to_string(),
            current_backend: "otterio".to_string(),
            listing_generation: 0,
            listing_scope_key: String::new(),
            calls: Vec::new(),
            pending: Vec::new(),
            rendered: Vec::new(),
            content_text: String::new(),
        }
    }

    fn listing_key(
        tab: &str,
        backend: &str,
        bucket: &str,
        path: &str,
        scope: &str,
    ) -> String {
        [tab, backend, bucket, path, scope].join("\u{0}")
    }

    fn begin_listing_request(&mut self) -> usize {
        self.listing_generation += 1;
        self.listing_generation
    }

    fn effective_bucket(&self) -> String {
        self.current_gborg_bucket
            .clone()
            .unwrap_or_else(|| self.current_bucket.clone())
    }

    fn current_key(&self) -> String {
        Self::listing_key(
            &self.current_tab,
            &self.current_backend,
            &self.effective_bucket(),
            &self.current_path,
            &self.current_scope,
        )
    }

    fn is_current(&self, request: &PendingRequest) -> bool {
        request.generation == self.listing_generation
            && self.current_key() == self.listing_scope_key
            && request.target_key == self.listing_scope_key
    }

    fn load_files(&mut self, path: &str, bucket: &str) -> usize {
        self.current_path = path.to_string();
        self.current_bucket = bucket.to_string();
        let generation = self.begin_listing_request();
        let target_key = self.current_key();
        self.listing_scope_key = target_key.clone();
        let effective = self.effective_bucket();
        let scope = self.current_scope.clone();
        let params = [
            ("bucket", effective.clone()),
            ("path", self.current_path.clone()),
            ("scope", scope.clone()),
            ("limit", "200".to_string()),
        ];
        let query = params
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("&");
        self.calls
            .push((format!("/api/files/list?{query}"), effective.clone(), self.current_path.clone()));
        self.pending.push(PendingRequest {
            generation,
            target_key,
            bucket: effective,
            path: self.current_path.clone(),
            scope,
        });
        self.pending.len() - 1
    }

    fn load_root_tab(&mut self) -> usize {
        let path = self
            .current_gborg_branch
            .as_ref()
            .map(|branch| format!("{branch}.gbai"))
            .unwrap_or_default();
        if let Some(bucket) = self.current_gborg_bucket.clone() {
            self.current_path = path.clone();
            self.current_scope = "bot".to_string();
            return self.load_files(&path, &bucket);
        }
        self.pending.len()
    }

    fn load_my_files_tab(&mut self) -> usize {
        let path = match &self.current_gborg_branch {
            Some(branch) => format!("{branch}.gbai/users.gbdrive/ana"),
            None => format!(
                "{}/users.gbdrive/ana",
                self.current_bucket.replace(".gbai", ".gbdrive")
            ),
        };
        let bucket = self
            .current_gborg_bucket
            .clone()
            .unwrap_or_else(|| self.current_bucket.clone());
        self.current_path = path.clone();
        self.current_scope = "bot".to_string();
        self.load_files(&path, &bucket)
    }

    fn resolve(&mut self, index: usize, names: &[&str]) {
        let request = self.pending[index].clone();
        if !self.is_current(&request) {
            return;
        }
        let row_names: Vec<String> = names.iter().map(|name| (*name).to_string()).collect();
        self.rendered.push(row_names.clone());
        self.content_text = row_names.join("\n");
    }
}

#[test]
fn slow_root_response_is_dropped_after_my_files_paints() {
    let loader = suite("drive/drive-module-loader.js");
    let guard = suite("drive/modules/05a_listing_guard.js");
    let files = suite("drive/modules/05_files.js");
    let tabs = suite("drive/modules/05_files_tabs.js");

    let guard_pos = loader
        .find("05a_listing_guard.js")
        .or_assert("fresh start loads listing guard module");
    let files_pos = loader.find("05_files.js").or_assert("listing code module");
    assert!(
        guard_pos < files_pos,
        "listing guard loads before listing code"
    );
    require_text(&guard, "function driveListingKey(state) {", "listing key builder");
    require_text(&guard, "function beginDriveListingRequest() {", "listing generation bump");
    require_text(&guard, "function currentDriveListingTarget(generation, path, scope) {", "listing target capture");
    require_text(&guard, "function isDriveListingCurrent(target) {", "listing current check");
    require_text(&guard, "if (!target || target.generation !== driveListingGeneration) return false;", "generation guard");
    require_text(&files, "var generation = beginDriveListingRequest();", "loadFiles bumps generation");
    require_text(&files, "if (!isDriveListingCurrent(target)) return;", "stale response dropped");
    require_text(&tabs, "async function loadRootTab() {", "root tab loader");
    require_text(&tabs, "async function loadMyFilesTab() {", "my files tab loader");

    let mut model = RaceModel::new();
    model.current_tab = "root".to_string();
    let root_load = model.load_root_tab();
    assert_eq!(model.pending.len(), 1, "Root issued a listing request");
    assert_eq!(model.pending[0].path, ROOT_PATH, "first request is Root listing");
    assert_eq!(root_load, 0);

    model.current_tab = "myfiles".to_string();
    let my_files_load = model.load_my_files_tab();
    assert_eq!(model.pending.len(), 2, "My Files issued second listing request");
    assert_eq!(model.pending[1].path, MY_FILES_PATH, "second request is My Files listing");
    assert_eq!(my_files_load, 1);

    model.resolve(my_files_load, &["myfile.txt"]);
    assert!(model.content_text.contains("myfile.txt"), "My Files rows painted first");
    assert!(
        !model.content_text.contains("root-only.txt"),
        "My Files pane starts without Root rows"
    );

    model.resolve(root_load, &["root-only.txt"]);
    assert!(
        !model.content_text.contains("root-only.txt"),
        "slow Root response does not paint Root rows under My Files"
    );
    assert!(model.content_text.contains("myfile.txt"), "My Files rows survive stale Root response");
    assert_eq!(model.current_path, MY_FILES_PATH, "current folder stays My Files");
    assert_eq!(model.current_tab, "myfiles", "current tab stays My Files");

    let request = &model.pending[root_load];
    assert_eq!(request.generation, 1);
    assert_ne!(request.generation, model.listing_generation);
    assert_eq!(model.rendered.len(), 1);
    assert_eq!(model.rendered[0], vec!["myfile.txt"]);
    assert_eq!(model.calls.len(), 2);
    assert_eq!(model.calls[0].1, "acme.gborg");
    assert_eq!(model.calls[1].2, MY_FILES_PATH);
}
