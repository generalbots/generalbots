use super::support::{
    find_index, forbid_match, forbid_text, line_count, locale_catalog, read, require_match,
    require_text, suite, LOCALES,
};
use regex::Regex;
use serde_json::{json, Value};

const BASE64: &str = "SGVsbG8=";

fn file(name: &str, size: u64) -> FileEntry {
    FileEntry { name: name.to_string(), size }
}

#[test]
fn drive_upload_source_contracts_and_decorator() {
    let picker = suite("chat/chat-drive-picker.js");
    let upload = suite("chat/chat-drive-upload.js");
    let assistant = read("botui/ui/suite/assistant/modules/06b_drive_shell.js");

    require_match(&picker, r"return \{ open: open, state: state, reload: reload, write: write \};",
        "picker exposes open/state/reload/write");
    let write_at = find_index(&picker, "function write(body)", "picker write function");
    let write = &picker[write_at..];
    require_text(write, "request(\"/api/files/write\"", "write uses picker request wrapper");
    require_match(write, r"body: JSON\.stringify\(body \|\| \{\}\)", "write sends JSON body");
    forbid_text(&upload, "window.fetch", "decorator never bypasses picker auth");
    forbid_match(&upload, r#"scope: "bot""#, "no hardcoded bot scope in decorator");
    require_text(&upload, "scope: folder.scope", "body uses frozen picker scope");
    require_text(&upload, "body.bucket = folder.bucket", "upload forwards bucket");
    require_text(&upload, "if (sameFolder(selection))", "picker keeps the native selection owner");
    require_text(&upload, "folder.generation === now.generation", "reject replaced folders");
    require_text(&upload, "if (!sameFolder(folder) || activeBatch !== folder)", "recheck after file read");
    require_text(&picker, "if (!current(token) || !blob)", "reject late downloads");
    require_text(&picker, "if (limit && blob.size > limit)", "check actual file size");
    for field in ["path:", "content:", "scope:"] {
        require_text(&upload, field, &format!("chat upload carries {field}"));
    }

    let assistant_at = find_index(&assistant, "return D.req(\"/write\"", "assistant posts /write");
    let budget_end = (assistant_at + 400).min(assistant.len());
    let body = &assistant[assistant_at..budget_end];
    for field in ["bucket", "path", "content", "scope"] {
        require_match(body, &format!(r"\b{field}:"), &format!("assistant sends {field}"));
    }

    // Decoration contract from the DOM-stub checks: fail closed on a picker
    // without write/state, then add named button, hidden multi-file input,
    // polite status region and hidden progress track.
    let guard_at = find_index(&upload,
        "typeof api.write !== \"function\" || typeof api.state !== \"function\"",
        "old picker fail-closed guard");
    let button_at = find_index(&upload, "document.createElement(\"button\")", "upload button creation");
    assert!(guard_at < button_at, "fail-closed guard runs before adding controls");
    require_text(&upload, "button.className = \"gb-drive-upload-btn\"", "upload button class");
    require_text(&upload, "button.textContent = t(\"chat-drive-upload\", \"Upload\")",
        "button label from catalog");
    require_text(&upload, "button.setAttribute(\"aria-label\"", "button accessible name");
    require_text(&upload, "input.type = \"file\"", "file input created");
    require_text(&upload, "input.multiple = true", "file input accepts several files");
    require_text(&upload, "input.hidden = true", "file input hidden");
    require_text(&upload, "status.setAttribute(\"role\", \"status\")", "status live role");
    require_text(&upload, "status.setAttribute(\"aria-live\", \"polite\")", "status polite live");
    require_text(&upload, "status.hidden = true", "status starts hidden");
    require_text(&upload, "bar.hidden = true", "progress track starts hidden");
}

fn placeholders(value: &str) -> Vec<String> {
    let rx = match Regex::new(r"\{\s*\$?([^{}]+?)\s*\}") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad placeholder regex: {error}");
            return Vec::new();
        }
    };
    let mut found: Vec<String> = rx
        .captures_iter(value)
        .filter_map(|caps| caps.get(1))
        .map(|m| {
            m.as_str()
                .chars()
                .filter(|ch| !matches!(ch, '{' | '}' | '$') && !ch.is_whitespace())
                .collect::<String>()
        })
        .collect();
    found.sort();
    found
}

#[test]
fn drive_upload_catalogs_and_size_budget() {
    let upload = suite("chat/chat-drive-upload.js");
    let rx = match Regex::new(r#"(chat-drive-upload[-a-z]*)"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    let mut keys: Vec<String> = Vec::new();
    for caps in rx.captures_iter(&upload) {
        if let Some(key) = caps.get(1) {
            let key = key.as_str().to_string();
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    assert_eq!(keys.len(), 13, "every upload string goes through catalog: {keys:?}");

    for key in &keys {
        let line_rx = match Regex::new(&format!(r"(?m)^{key} = (.+)$")) {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad catalog regex for {key}: {error}");
                continue;
            }
        };
        let mut wanted: Option<Vec<String>> = None;
        for locale in LOCALES {
            let catalog = locale_catalog(locale, "ui-chat.ftl");
            let value = match line_rx.captures(&catalog).and_then(|c| c.get(1)) {
                Some(m) => m.as_str().trim().to_string(),
                None => String::new(),
            };
            assert!(!value.is_empty(), "{locale} has no value for {key}");
            let found = placeholders(&value);
            match &wanted {
                None => wanted = Some(found),
                Some(known) => assert_eq!(&found, known, "{key} placeholders differ in {locale}"),
            }
        }
    }

    for relative in ["chat/chat-drive-upload.js", "chat/chat-drive-picker.js"] {
        let lines = line_count(&suite(relative));
        assert!(lines < 450, "{relative} is {lines} lines (limit 450)");
    }
}

#[derive(Clone, Debug)]
struct FileEntry {
    name: String,
    size: u64,
}

#[derive(Clone, Debug)]
struct PickerState {
    scope: String,
    bucket: String,
    path: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Folder {
    path: String,
    scope: String,
    bucket: String,
}

#[derive(Clone, Debug)]
enum SimResponse {
    Ok,
    Http(u16, Option<Value>),
    Network,
}

#[derive(Clone, Debug)]
struct SimResult {
    bodies: Vec<Value>,
    reloads: usize,
    status_text: String,
    is_error: bool,
}

const DRIVE_BODY_MAX: u64 = 100 * 1024 * 1024;
const MAX_UPLOAD_MB: u64 = 75;
const REPORTED_LIMIT: usize = 3;

fn target_of(state: &PickerState) -> Folder {
    Folder {
        path: if state.path.is_empty() {
            String::new()
        } else {
            state.path.clone()
        },
        scope: if state.scope.is_empty() {
            "bot".to_string()
        } else {
            state.scope.clone()
        },
        bucket: if state.bucket.is_empty() {
            String::new()
        } else {
            state.bucket.clone()
        },
    }
}

fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        let kb = ((bytes as f64) / 1024.0).round() as u64;
        return format!("{kb} KB");
    }
    format!("{:.1} MB", (bytes as f64) / (1024.0 * 1024.0))
}

fn over_limit(entry: &FileEntry, folder_path: &str) -> bool {
    let path = if folder_path.is_empty() {
        entry.name.clone()
    } else {
        format!("{folder_path}/{}", entry.name)
    };
    let size_term = ((entry.size as f64) / 3.0).ceil() as u64 * 4;
    size_term + (path.len() as u64) * 4 + 1024 > DRIVE_BODY_MAX
}

fn body_for(entry: &FileEntry, folder: &Folder, content: &str) -> Value {
    let path = if folder.path.is_empty() {
        entry.name.clone()
    } else {
        format!("{}/{}", folder.path, entry.name)
    };
    let mut body = serde_json::Map::new();
    body.insert("path".to_string(), Value::String(path));
    body.insert("content".to_string(), Value::String(content.to_string()));
    body.insert("scope".to_string(), Value::String(folder.scope.clone()));
    if !folder.bucket.is_empty() {
        body.insert("bucket".to_string(), Value::String(folder.bucket.clone()));
    }
    Value::Object(body)
}

fn reason_for(status: u16, body: Option<&Value>) -> String {
    match status {
        401 => return "Your session has expired. Sign in again to upload files.".to_string(),
        403 => return "You cannot write to this folder. Ask its owner for edit access.".to_string(),
        413 => return "The server refused the file: it is larger than the Drive upload limit.".to_string(),
        _ => {}
    }
    let detail = match body.and_then(|value| {
        value.get("message").or_else(|| value.get("error"))
    }) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    };
    if status == 400 && !detail.is_empty() {
        return format!("The server refused the file: {detail}");
    }
    "The server could not save the file. Try again in a moment.".to_string()
}

fn outcome(done: usize, total: usize, failures: &[(String, String)]) -> String {
    if failures.is_empty() {
        return format!("Uploaded {done} file(s) to Drive.");
    }
    let head = if done > 0 {
        format!("{done} of {total} uploaded. Not uploaded:")
    } else {
        format!("Could not upload {total} file(s):")
    };
    let mut shown: Vec<String> = failures
        .iter()
        .take(REPORTED_LIMIT)
        .map(|(name, reason)| format!("{name} \u{2014} {reason}"))
        .collect();
    if failures.len() > REPORTED_LIMIT {
        shown.push(format!("+{}", failures.len() - REPORTED_LIMIT));
    }
    format!("{head} {}", shown.join("; "))
}

fn simulate(
    files: &[FileEntry],
    folder: &Folder,
    responses: &[SimResponse],
) -> SimResult {
    let mut accepted: Vec<&FileEntry> = Vec::new();
    let mut failures: Vec<(String, String)> = Vec::new();
    for entry in files {
        if !over_limit(entry, &folder.path) {
            accepted.push(entry);
        } else {
            failures.push((
                entry.name.clone(),
                format!(
                    "{} is {}; the Drive limit is {MAX_UPLOAD_MB} MB per file.",
                    entry.name,
                    human_size(entry.size)
                ),
            ));
        }
    }
    let total = files.len();
    let mut done = 0usize;
    let mut bodies: Vec<Value> = Vec::new();
    for (index, entry) in accepted.iter().enumerate() {
        let response = match responses.get(index) {
            Some(response) => response.clone(),
            None => SimResponse::Ok,
        };
        bodies.push(body_for(entry, folder, BASE64));
        match &response {
            SimResponse::Ok => done += 1,
            SimResponse::Http(status, body) => {
                failures.push((entry.name.clone(), reason_for(*status, body.as_ref())));
            }
            SimResponse::Network => failures.push((
                entry.name.clone(),
                "Could not reach the server. Check the connection and try again.".to_string(),
            )),
        }
    }
    let status_text = outcome(done, total, &failures);
    SimResult {
        bodies,
        reloads: if done > 0 { 1 } else { 0 },
        is_error: !failures.is_empty(),
        status_text,
    }
}

fn default_state() -> PickerState {
    PickerState {
        scope: "bot".to_string(),
        bucket: String::new(),
        path: String::new(),
    }
}

#[test]
fn drive_upload_batch_behavior_model_matches_js_checks() {
    let default_folder = target_of(&default_state());
    let default_run = simulate(&[file("a.txt", 5)], &default_folder, &[]);
    assert_eq!(default_run.bodies.len(), 1);
    assert_eq!(
        default_run.bodies[0],
        json!({ "path": "a.txt", "content": BASE64, "scope": "bot" })
    );
    assert_eq!(default_run.reloads, 1);
    require_match(&default_run.status_text, r"Uploaded 1 file", "default upload announced");

    let user_state = PickerState {
        scope: "user".to_string(),
        bucket: "beiner.gbai".to_string(),
        path: "docs/2026".to_string(),
    };
    let user_folder = target_of(&user_state);
    let user_run = simulate(&[file("notes.txt", 5)], &user_folder, &[]);
    assert_eq!(user_run.bodies.len(), 1);
    assert_eq!(
        user_run.bodies[0],
        json!({
            "path": "docs/2026/notes.txt",
            "content": BASE64,
            "scope": "user",
            "bucket": "beiner.gbai"
        })
    );
    assert_eq!(user_run.reloads, 1);
    require_match(&user_run.status_text, r"Uploaded 1 file", "user upload announced");

    let huge = 90 * 1024 * 1024;
    let oversize = simulate(&[file("huge.bin", huge)], &default_folder, &[]);
    assert_eq!(oversize.bodies.len(), 0, "no request above Drive limit");
    require_match(&oversize.status_text, r"75 MB", "refusal names limit");
    require_match(&oversize.status_text, r"huge\.bin", "refusal names file");
    assert!(oversize.is_error, "refusal marked as error");

    let partial = simulate(
        &[file("ok.txt", 5), file("bad.txt", 5), file("huge.bin", huge)],
        &default_folder,
        &[SimResponse::Ok, SimResponse::Http(500, None)],
    );
    assert_eq!(partial.bodies.len(), 2, "only accepted files reach server");
    require_match(&partial.status_text, r"1 of 3 uploaded", "partial counts whole batch");
    require_match(&partial.status_text, r"bad\.txt", "partial lists bad file");
    require_match(&partial.status_text, r"huge\.bin", "partial lists oversize file");
    assert_eq!(partial.reloads, 1, "successes still refresh list");

    let typed_cases: &[(u16, &str)] = &[
        (401, r"session has expired"),
        (403, r"cannot write to this folder"),
        (413, r"larger than the Drive upload limit"),
        (500, r"Try again in a moment"),
    ];
    for (status, pattern) in typed_cases {
        let run = simulate(
            &[file("x.txt", 5)],
            &default_folder,
            &[SimResponse::Http(*status, None)],
        );
        require_match(
            &run.status_text,
            pattern,
            &format!("status {status} reads as its own sentence"),
        );
        assert_eq!(run.reloads, 0, "failed batch does not refresh list");
    }

    let rejected = simulate(
        &[file("virus.exe", 5)],
        &default_folder,
        &[SimResponse::Http(
            400,
            Some(json!({ "message": "extension .exe is not accepted" })),
        )],
    );
    require_match(
        &rejected.status_text,
        r"extension \.exe is not accepted",
        "400 shows server reason",
    );

    let network = simulate(
        &[file("x.txt", 5)],
        &default_folder,
        &[SimResponse::Network],
    );
    require_match(&network.status_text, r"Could not reach the server", "network failure typed");
    forbid_match(&network.status_text, r"Failed to fetch", "raw fetch error never shown");

    let mut state = PickerState {
        scope: "user".to_string(),
        bucket: "b1".to_string(),
        path: "one".to_string(),
    };
    let frozen = target_of(&state);
    state.path = "two".to_string();
    state.scope = "bot".to_string();
    let batch = simulate(
        &[file("first.txt", 5), file("second.txt", 5)],
        &frozen,
        &[],
    );
    assert_eq!(batch.bodies.len(), 2, "both files are sent");
    assert_eq!(batch.bodies[0]["path"], json!("one/first.txt"));
    assert_eq!(batch.bodies[1]["path"], json!("one/second.txt"));
    assert_eq!(batch.bodies[1]["scope"], json!("user"));
}
