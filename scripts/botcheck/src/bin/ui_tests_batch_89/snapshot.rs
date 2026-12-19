use super::support::{count_matches, file_exists, require_match, require_text, suite};

struct SnapshotBoot {
    initialized: bool,
    listeners: Vec<String>,
}

impl SnapshotBoot {
    fn new() -> Self {
        Self {
            initialized: false,
            listeners: Vec::new(),
        }
    }
    fn boot(&mut self, has_root: bool, has_controls: bool) {
        if !has_root || self.initialized {
            return;
        }
        if !has_controls {
            return;
        }
        self.initialized = true;
        self.listeners.push("capture:click".to_string());
        self.listeners.push("copy:click".to_string());
        self.listeners.push("download:click".to_string());
    }
    fn count(&self, target: &str) -> usize {
        self.listeners.iter().filter(|entry| *entry == target).count()
    }
}

#[test]
fn snapshot_files_exist() {
    assert!(file_exists("botui/ui/suite/snapshot/snapshot.js"), "snapshot.js missing");
    assert!(file_exists("botui/ui/suite/snapshot/snapshot.html"), "snapshot.html missing");
}

#[test]
fn snapshot_mounts_after_load_ready_state_complete() {
    let src = suite("snapshot/snapshot.js");
    let html = suite("snapshot/snapshot.html");
    require_match(&src, r"readyState", "snapshot.js missing readyState guard");
    require_text(&src, "if (document.readyState === \"loading\") document.addEventListener(\"DOMContentLoaded\", boot, { once: true });", "loading guard");
    require_text(&src, "else boot();", "immediate boot when complete");
    for id in [
        "gb-snap-root", "gb-snap-capture", "gb-snap-copy", "gb-snap-download",
        "gb-snap-preview",
    ] {
        require_text(&html, &format!("id=\"{id}\""), "snapshot html id");
    }
    require_text(&html, "id=\"gb-snap-capture\"", "snapshot capture marker present");
    require_text(&src, "function boot()", "boot function");
    require_text(&src, "var box = root();", "root lookup");
    require_text(&src, "if (!box || box.dataset.snapInit === \"1\") return;", "root init guard");
    require_text(&src, "box.dataset.snapInit = \"1\";", "init marker");
}

#[test]
fn snapshot_one_listener_per_control_capture() {
    let src = suite("snapshot/snapshot.js");
    for (id, handler) in [
        ("gb-snap-capture", "capture"),
        ("gb-snap-copy", "copyBtn"),
        ("gb-snap-download", "dlBtn"),
    ] {
        let lookup = format!("box.querySelector(\"#{id}\")");
        assert_eq!(
            count_matches(&src, &lookup),
            1,
            "expected single lookup for {id}"
        );
        assert_eq!(
            count_matches(&src, &format!("{handler}.addEventListener(\"click\"")),
            1,
            "expected <=1 click listener on {id}"
        );
    }
    let mut first = SnapshotBoot::new();
    first.boot(true, true);
    assert_eq!(first.count("capture:click"), 1);
    let mut second = SnapshotBoot::new();
    second.boot(true, true);
    second.boot(true, true);
    assert_eq!(second.count("capture:click"), 1);
    let mut incomplete = SnapshotBoot::new();
    incomplete.boot(true, false);
    assert!(!incomplete.initialized);
}

#[test]
fn snapshot_hostile_input_as_text_no_unsafe_html_rendering_path() {
    let src = suite("snapshot/snapshot.js");
    assert!(
        !src.contains("innerHTML") || src.contains("escape"),
        "snapshot should avoid unescaped innerHTML for hostile values"
    );
    assert!(
        !src.contains("innerHTML"),
        "snapshot source should not use innerHTML"
    );
    require_text(&src, "img.src = dataUrl;", "preview uses image src");
    require_text(&src, "a.href = dataUrl;", "download uses href");
    require_text(&src, "a.download = \"snapshot-\" + Date.now() + \".png\";", "download filename");
}
