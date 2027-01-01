use super::support::OrAssert;
use super::support::{require_text, suite, url_encode};
use std::collections::{BTreeSet, VecDeque};

const BUCKET: &str = "acme.gborg";
const FOLDER_A: &str = "acme.gbai/users.gbdrive/ana";
const FOLDER_B: &str = "acme.gbai/shared.gbdrive";
const STATE_SOURCE: &str = "drive/modules/01_state.js";
const FILES_SOURCE: &str = "drive/modules/05_files.js";
const UPLOAD_FILES_SOURCE: &str = "drive/modules/05d_upload_files.js";
const UPLOAD_SOURCE: &str = "drive/modules/05_upload.js";

#[derive(Clone, Debug, PartialEq, Eq)]
struct UploadTarget {
    bucket: String,
    path: String,
    scope: String,
}

impl UploadTarget {
    fn key(&self) -> String {
        format!("{}\u{0}{}\u{0}{}", self.bucket, self.path, self.scope)
    }

    fn label(&self) -> &str {
        if !self.path.is_empty() {
            &self.path
        } else {
            &self.bucket
        }
    }
}

#[derive(Clone, Debug)]
struct WriteBody {
    bucket: String,
    path: String,
    content: String,
    scope: String,
}

#[derive(Clone, Debug)]
struct Notice {
    message: String,
    kind: String,
}

#[derive(Clone, Debug)]
struct RetryData {
    token: usize,
    target: UploadTarget,
    failed_files: Vec<String>,
}

#[derive(Clone, Debug)]
struct ProgressPanel {
    id: String,
    retry_button_class: String,
    retry: Option<RetryData>,
}

#[derive(Debug)]
struct PendingWave {
    token: usize,
    target: UploadTarget,
    entries: VecDeque<(String, String)>,
    waiting: Option<(String, String)>,
    uploaded: usize,
    failed: usize,
    failed_files: Vec<String>,
}

struct UploadWorld {
    current_bucket: String,
    current_path: String,
    current_scope: String,
    targets: Vec<(usize, UploadTarget)>,
    switch_notice_key: String,
    notifications: Vec<Notice>,
    writes: Vec<WriteBody>,
    lists: Vec<String>,
    console_errors: Vec<String>,
    deferred_names: BTreeSet<String>,
    write_failures: usize,
    progress: Option<ProgressPanel>,
    pending: Option<PendingWave>,
    next_token: usize,
}

impl UploadWorld {
    fn boot() -> Self {
        Self {
            current_bucket: BUCKET.to_string(),
            current_path: FOLDER_A.to_string(),
            current_scope: "user".to_string(),
            targets: Vec::new(),
            switch_notice_key: String::new(),
            notifications: Vec::new(),
            writes: Vec::new(),
            lists: Vec::new(),
            console_errors: Vec::new(),
            deferred_names: BTreeSet::new(),
            write_failures: 0,
            progress: None,
            pending: None,
            next_token: 1,
        }
    }

    fn begin_drive_upload_target(&mut self, target: UploadTarget) -> usize {
        let token = self.next_token;
        self.next_token += 1;
        self.targets.push((token, target));
        self.switch_notice_key.clear();
        token
    }

    fn end_drive_upload_target(&mut self, token: usize) {
        self.targets.retain(|(item_token, _)| *item_token != token);
        if self.targets.is_empty() {
            self.switch_notice_key.clear();
        }
    }

    fn current_key(&self) -> String {
        UploadTarget {
            bucket: self.current_bucket.clone(),
            path: self.current_path.clone(),
            scope: self.current_scope.clone(),
        }
        .key()
    }

    fn note_drive_upload_folder_switch(&mut self) {
        if self.targets.is_empty() {
            return;
        }
        let current_key = self.current_key();
        let interested = self
            .targets
            .iter()
            .any(|(_, target)| target.key() == current_key);
        if interested {
            self.switch_notice_key.clear();
            return;
        }
        if current_key == self.switch_notice_key {
            return;
        }
        self.switch_notice_key = current_key;
        let original = self.targets[0].1.clone();
        self.notifications.push(Notice {
            message: format!(
                "Upload continues to {}. Switching folders does not change the destination.",
                original.label()
            ),
            kind: "info".to_string(),
        });
    }

    fn load_files(&mut self, path: &str, bucket: &str) {
        if !path.is_empty() {
            self.current_path = path.to_string();
        }
        if !bucket.is_empty() {
            self.current_bucket = bucket.to_string();
        }
        self.lists.push(format!(
            "/list?bucket={}&path={}&scope={}",
            url_encode(&self.current_bucket),
            url_encode(&self.current_path),
            url_encode(&self.current_scope)
        ));
        self.note_drive_upload_folder_switch();
    }

    fn switch_to(&mut self, folder: &str) {
        let bucket = self.current_bucket.clone();
        self.load_files(folder, &bucket);
    }

    fn show_notification(&mut self, message: &str, kind: &str) {
        self.notifications.push(Notice {
            message: message.to_string(),
            kind: kind.to_string(),
        });
    }

    fn process_write(&mut self, wave: &mut PendingWave, name: &str, rel_path: &str) {
        let file_path = if wave.target.path.is_empty() {
            rel_path.to_string()
        } else {
            format!("{}/{}", wave.target.path, rel_path)
        };
        self.writes.push(WriteBody {
            bucket: wave.target.bucket.clone(),
            path: file_path,
            content: "YQ==".to_string(),
            scope: wave.target.scope.clone(),
        });
        if self.write_failures > 0 {
            self.write_failures -= 1;
            wave.failed += 1;
            wave.failed_files.push(name.to_string());
            self.console_errors
                .push(format!("Upload failed for {name}: HTTP 500: write failed"));
        } else {
            wave.uploaded += 1;
        }
    }

    fn consume_entries(&mut self, wave: &mut PendingWave) -> bool {
        while let Some((name, rel_path)) = wave.entries.pop_front() {
            if self.deferred_names.contains(&name) {
                wave.waiting = Some((name, rel_path));
                return true;
            }
            self.process_write(wave, &name, &rel_path);
        }
        false
    }

    fn finish_wave(&mut self, wave: PendingWave) {
        if wave.failed == 0 {
            self.progress = None;
            self.show_notification(&format!("Uploaded {} file(s)", wave.uploaded), "success");
            self.end_drive_upload_target(wave.token);
        } else {
            self.progress = Some(ProgressPanel {
                id: "gb-upload-progress".to_string(),
                retry_button_class: "gb-upload-retry".to_string(),
                retry: Some(RetryData {
                    token: wave.token,
                    target: wave.target.clone(),
                    failed_files: wave.failed_files.clone(),
                }),
            });
            self.show_notification(
                &format!("{} uploaded, {} failed", wave.uploaded, wave.failed),
                "warning",
            );
        }
        let path = self.current_path.clone();
        let bucket = self.current_bucket.clone();
        self.load_files(&path, &bucket);
    }

    fn start_upload_with_target(&mut self, files: Vec<(String, String)>, target: UploadTarget) {
        let token = self.begin_drive_upload_target(target.clone());
        let mut wave = PendingWave {
            token,
            target,
            entries: files.into_iter().collect(),
            waiting: None,
            uploaded: 0,
            failed: 0,
            failed_files: Vec::new(),
        };
        if self.consume_entries(&mut wave) {
            self.pending = Some(wave);
        } else {
            self.finish_wave(wave);
        }
    }

    fn start_upload_files(&mut self, names: &[&str]) {
        let target = UploadTarget {
            bucket: self.current_bucket.clone(),
            path: self.current_path.clone(),
            scope: self.current_scope.clone(),
        };
        let files = names
            .iter()
            .map(|name| (name.to_string(), name.to_string()))
            .collect();
        self.start_upload_with_target(files, target);
    }

    fn start_upload_plan(&mut self, files: &[(&str, &str)]) {
        let target = UploadTarget {
            bucket: self.current_bucket.clone(),
            path: self.current_path.clone(),
            scope: self.current_scope.clone(),
        };
        let entries = files
            .iter()
            .map(|(read_name, rel_path)| (read_name.to_string(), rel_path.to_string()))
            .collect();
        self.start_upload_with_target(entries, target);
    }

    fn resolve_read(&mut self, name: &str) {
        let mut wave = self.pending.take().unwrap_or_else(|| { assert!(false, "no pending upload"); loop {} });
        let waiting = wave.waiting.take().unwrap_or_else(|| { assert!(false, "upload not waiting"); loop {} });
        assert_eq!(waiting.0, name, "upload waiting on {name}");
        self.process_write(&mut wave, &waiting.0, &waiting.1);
        if self.consume_entries(&mut wave) {
            self.pending = Some(wave);
        } else {
            self.finish_wave(wave);
        }
    }

    fn retry_click(&mut self) {
        let progress = match self.progress.take() {
            Some(progress) => progress,
            None => return,
        };
        if let Some(retry) = progress.retry {
            self.end_drive_upload_target(retry.token);
            let files = retry
                .failed_files
                .iter()
                .map(|name| (name.clone(), name.clone()))
                .collect();
            self.start_upload_with_target(files, retry.target);
        }
    }

    fn switch_notices(&self) -> Vec<&Notice> {
        self.notifications
            .iter()
            .filter(|notice| notice.message.contains("Upload continues to"))
            .collect()
    }

    fn progress_retry_button(&self) -> bool {
        self.progress
            .as_ref()
            .map(|panel| panel.id == "gb-upload-progress" && !panel.retry_button_class.is_empty())
            .unwrap_or(false)
    }
}

#[test]
fn source_binds_each_wave_to_its_starting_folder() {
    let state = suite(STATE_SOURCE);
    let files = suite(FILES_SOURCE);
    let upload_files = suite(UPLOAD_FILES_SOURCE);
    let upload = suite(UPLOAD_SOURCE);

    require_text(&state, "let driveUploadTargets = [];", "active target list");
    require_text(&files, "function driveUploadTargetKey(target)", "target key helper");
    require_text(&files, "function beginDriveUploadTarget(target)", "begin target");
    require_text(&files, "function endDriveUploadTarget(target)", "end target");
    require_text(&files, "function noteDriveUploadFolderSwitch()", "switch notice");
    require_text(&files, "\"Upload continues to {path}. Switching folders does not change the destination.\"", "switch notice copy");
    require_text(&files, "showNotification(gbT(", "switch notice uses notification");
    require_text(&files, "noteDriveUploadFolderSwitch();", "listing triggers switch notice");

    require_text(&upload_files, "async function uploadFiles(files, target) {", "file upload entry");
    require_text(&upload_files, "var uploadTarget = target || {", "upload captures target");
    require_text(&upload_files, "path: currentPath || \"\",", "upload captures current path");
    require_text(&upload_files, "beginDriveUploadTarget(uploadTarget);", "upload registers target");
    require_text(&upload_files, "var plannedPath = basePath ? basePath + \"/\" + fileName : fileName;", "planned path uses bound base");
    require_text(&upload_files, "var filePath = basePath ? basePath + \"/\" + file.name : file.name;", "write path uses bound base");
    require_text(&upload_files, "bucket: bucket, path: filePath, content: content, scope: scope,", "write body keeps bound bucket");
    require_text(&upload_files, "if (!keepTarget) endDriveUploadTarget(uploadTarget);", "success releases target");
    require_text(&upload_files, "keepTarget = true;", "failure keeps target for Retry");
    require_text(&upload_files, "retry.className = \"gb-upload-retry\";", "retry button class");
    require_text(&upload_files, "var retryTarget = {", "Retry captures original target");
    require_text(&upload_files, "uploadFiles(failedFiles.slice(), retryTarget);", "Retry repeats original folder");

    require_text(&upload, "async function uploadPlan(plan) {", "folder upload entry");
    require_text(&upload, "path: currentPath || \"\",", "folder upload captures current path");
    require_text(&upload, "beginDriveUploadTarget(uploadTarget);", "folder upload registers target");
    require_text(&upload, "var targetPath = basePath ? basePath + \"/\" + item.relPath : item.relPath;", "folder target path uses bound base");
    require_text(&upload, "endDriveUploadTarget(uploadTarget);", "folder upload ends target");
}

#[test]
fn two_file_wave_keeps_folder_a_when_view_moves_to_b() {
    let mut world = UploadWorld::boot();
    world.deferred_names.insert("first.txt".to_string());
    world.start_upload_files(&["first.txt", "second.txt"]);
    assert!(world.writes.is_empty(), "first file still being read");
    world.switch_to(FOLDER_B);
    let notices = world.switch_notices();
    assert_eq!(notices.len(), 1, "switching folders announces bound upload");
    assert_eq!(notices[0].kind, "info", "switch notice is informational");
    assert!(notices[0].message.contains(FOLDER_A), "switch message names upload start folder");

    world.resolve_read("first.txt");
    assert_eq!(world.writes.len(), 2, "both files written after switch");
    assert_eq!(world.writes[0].path, format!("{FOLDER_A}/first.txt"), "held file stayed in folder A");
    assert_eq!(world.writes[1].path, format!("{FOLDER_A}/second.txt"), "later file landed in folder A");
    assert!(
        world.writes.iter().all(|body| body.bucket == BUCKET),
        "both writes kept original bucket"
    );
    assert!(
        world.lists.iter().all(|endpoint| !endpoint.contains("/write")),
        "listing refresh never became an upload"
    );
}

#[test]
fn switch_before_retry_retry_repeats_folder_a() {
    let mut world = UploadWorld::boot();
    world.deferred_names.insert("first.txt".to_string());
    world.start_upload_files(&["first.txt", "second.txt"]);
    world.switch_to(FOLDER_B);
    world.resolve_read("first.txt");

    world.switch_to(FOLDER_A);
    world.write_failures = 1;
    world.start_upload_files(&["retry.txt"]);
    assert!(
        world.console_errors.iter().any(|line| line.contains("retry.txt")),
        "first attempt failed as intended"
    );
    assert!(world.progress_retry_button(), "failed upload keeps progress panel and Retry");

    world.switch_to(FOLDER_B);
    let notices = world.switch_notices();
    assert_eq!(notices.len(), 2, "switch before Retry announces bound destination");
    assert!(notices[1].message.contains(FOLDER_A), "pre-Retry message names folder A, not visible B");

    world.retry_click();
    let retried = world.writes.last().or_assert("retried write");
    assert_eq!(retried.path, format!("{FOLDER_A}/retry.txt"), "Retry writes to folder A while B on screen");
    assert_eq!(retried.bucket, BUCKET, "Retry keeps original bucket");
}

#[test]
fn folder_upload_also_keeps_folder_it_started_in() {
    let mut world = UploadWorld::boot();
    world.deferred_names.insert("first.txt".to_string());
    world.start_upload_files(&["first.txt", "second.txt"]);
    world.switch_to(FOLDER_B);
    world.resolve_read("first.txt");
    world.switch_to(FOLDER_A);

    world.deferred_names.insert("folder-a.txt".to_string());
    world.start_upload_plan(&[("folder-a.txt", "folder-a.txt")]);
    world.switch_to(FOLDER_B);
    let notices = world.switch_notices();
    assert_eq!(notices.len(), 2, "folder upload announces bound destination on switch");
    world.resolve_read("folder-a.txt");
    let folder_write = world.writes.last().or_assert("folder write");
    assert_eq!(folder_write.path, format!("{FOLDER_A}/folder-a.txt"), "folder upload writes to folder A");
    assert_eq!(folder_write.bucket, BUCKET, "folder upload keeps original bucket");
}
