//! Offline Rust source guards for QA issue #4374:
//! Explorer (Drive) — My Files upload, rejected-upload recovery and download.
//!
//! Run with the Rust botcheck package:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4374_drive_my_files_transfer

use std::fs;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

macro_rules! has {
    ($source:expr, $needle:expr, $label:expr) => {
        assert!($source.contains($needle), "{}: missing `{}`", $label, $needle);
    };
}

macro_rules! lacks {
    ($source:expr, $needle:expr, $label:expr) => {
        assert!(!$source.contains($needle), "{}: unexpected `{}`", $label, $needle);
    };
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read_repo(relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .map_err(|error| Error::new(error.kind(), format!("{}: {error}", path.display())).into())
}

fn section<'a>(
    source: &'a str,
    start: &str,
    end: &str,
    label: &str,
) -> Result<&'a str, Box<dyn std::error::Error>> {
    let begin = source
        .find(start)
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, format!("{label}: missing start `{start}`")))?;
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, format!("{label}: missing end `{end}`")))?;
    Ok(&rest[..finish])
}

fn order(source: &str, first: &str, second: &str, label: &str) {
    let a = source.find(first).unwrap_or_else(|| panic!("{label}: missing `{first}`"));
    let b = source.find(second).unwrap_or_else(|| panic!("{label}: missing `{second}`"));
    assert!(a < b, "{label}: `{first}` must precede `{second}`");
}

#[test]
fn my_files_upload_download_and_rejected_retry_contract(
) -> Result<(), Box<dyn std::error::Error>> {
    let upload_files = read_repo("botui/ui/suite/drive/modules/05d_upload_files.js")?;
    let upload_plan = read_repo("botui/ui/suite/drive/modules/05_upload.js")?;
    let queue = read_repo("botui/ui/suite/drive/modules/05c_upload_queue.js")?;
    let api = read_repo("botui/ui/suite/drive/modules/02_api.js")?;
    let render = read_repo("botui/ui/suite/drive/modules/06_render.js")?;
    let loader = read_repo("botui/ui/suite/drive/drive-module-loader.js")?;

    for module in ["05_files_tabs.js", "05c_upload_queue.js", "05d_upload_files.js", "06_render.js"] {
        has!(&loader, module, "Drive loader ships the My Files modules");
    }

    // Uploads bind to the folder open at start, write under that full path
    // and remember the same destination for recovery.
    let upload = section(&upload_files, "async function uploadFiles(files, target)", "function showUploadFailures", "uploadFiles")?;
    has!(upload, "var uploadTarget = target || {", "upload accepts a retry target");
    has!(upload, "path: currentPath || \"\",", "upload captures the open folder");
    has!(upload, "var bucket = uploadTarget.bucket;", "upload uses the bound bucket");
    has!(upload, "var basePath = uploadTarget.path || \"\";", "upload uses the bound path");
    has!(upload, "var scope = uploadTarget.scope || \"user\";", "upload uses the bound scope");
    has!(
        upload,
        "var filePath = basePath ? basePath + \"/\" + file.name : file.name;",
        "upload path includes the chosen folder"
    );
    has!(upload, "var queueId = bucket + \":\" + filePath;", "queue id is per folder/file");
    order(upload, "await gbcQueueRemember({", "await apiRequest(\"/write\"", "queue remembers before the write attempt");
    has!(
        upload,
        "bucket: bucket, path: filePath, content: content, scope: scope,",
        "write body carries folder path and scope"
    );
    order(upload, "await apiRequest(\"/write\"", "await gbcQueueForget(queueId);", "queue forgets only after write succeeds");
    order(
        upload,
        "await gbcQueueForget(queueId);",
        "} catch (err) {",
        "failed write keeps its queue entry for recovery",
    );
    let success_branch = section(upload, "if (failed === 0) {", "} else {", "upload success branch")?;
    has!(
        success_branch,
        "showNotification(\"Uploaded \" + uploaded + \" file(s)\", \"success\");",
        "success is announced only when nothing failed"
    );
    let failure_at = upload.find("} else {").unwrap_or_else(|| panic!("uploadFiles: missing failure branch"));
    let failure_branch = &upload[failure_at..];
    has!(
        failure_branch,
        "showUploadFailures(progressEl, uploaded, total, failures, failedFiles, uploadTarget);",
        "failed upload shows the failure panel"
    );
    lacks!(failure_branch, "Upload complete", "rejected upload never reports completion");

    let failures = section(&upload_files, "function showUploadFailures", "function showUploadProgress", "showUploadFailures")?;
    has!(
        failures,
        "label.textContent = gbT(\"drive-upload-not-completed\", \"Upload not completed\");",
        "failure panel is labelled not completed"
    );
    has!(failures, "retry.className = \"gb-upload-retry\";", "failure panel offers Retry");
    has!(failures, "var retryTarget = {", "Retry captures the original target");
    for needle in [
        "bucket: uploadTarget.bucket,",
        "path: uploadTarget.path,",
        "scope: uploadTarget.scope,",
    ] {
        has!(failures, needle, "Retry keeps the intended folder binding");
    }
    has!(
        failures,
        "uploadFiles(failedFiles.slice(), retryTarget);",
        "Retry repeats only failed files in the intended folder"
    );

    // Folder uploads also bind to the folder active when the drop starts.
    let plan = section(&upload_plan, "async function uploadPlan(plan)", "async function uploadEntries(entries)", "uploadPlan")?;
    has!(plan, "path: currentPath || \"\",", "folder upload captures the open folder");
    has!(
        plan,
        "var targetPath = basePath ? basePath + \"/\" + item.relPath : item.relPath;",
        "folder upload writes under the bound path"
    );
    lacks!(&upload_files, "shared.gbdrive", "My Files upload never targets Shared");

    // Recovery retries the stored folder path and drops rows only after a
    // successful write, so a rejected upload cannot become a completed file.
    let queue_retry = section(&queue, "async function gbcQueueRetry(rows)", "function gbcQueuePanel(rows)", "gbcQueueRetry")?;
    has!(queue_retry, "bucket: row.bucket,", "queue retry uses the stored bucket");
    has!(queue_retry, "path: row.path,", "queue retry uses the intended folder path");
    has!(queue_retry, "content: row.content,", "queue retry keeps the original content");
    has!(queue_retry, "scope: row.scope,", "queue retry keeps the stored scope");
    order(
        queue_retry,
        "await apiRequest(\"/write\"",
        "await gbcQueueForget(row.id);",
        "queue forgets a row only after recovery succeeds",
    );
    order(
        queue_retry,
        "await gbcQueueForget(row.id);",
        "} catch (err) {",
        "failed recovery keeps the row pending",
    );
    has!(&queue, "panel.id = \"gbc-upload-queue-panel\";", "recovery panel is stable");
    has!(
        &queue,
        "if (typeof loadFiles === \"function\") loadFiles(currentPath, currentBucket);",
        "recovered upload refreshes the visible folder"
    );

    // Row/context-menu Download fetches the exact path and saves original bytes.
    let download = section(&api, "async function downloadFile(path, bucket)", "var PREVIEWABLE_EXT", "downloadFile")?;
    has!(
        download,
        "const res = await fetch(API_BASE + \"/download-binary\", {",
        "download uses the binary endpoint"
    );
    has!(
        download,
        "body: JSON.stringify({ bucket: bucket || getEffectiveBucket(), path: path, scope: currentScope })",
        "download sends the row bucket, path and scope"
    );
    has!(
        download,
        "const fileName = path.split(\"/\").pop() || \"download\";",
        "download filename comes from the selected path"
    );
    has!(
        download,
        "const saved = await window.GBShared.saveBlob(blob, fileName);",
        "download saves the exact returned blob"
    );
    has!(
        &render,
        "DriveModule.downloadFile(\\'' + escapeJs(file.path) + '\\', \\'' + escapeJs(file.bucket || '') + '\\')",
        "row download passes the file path and bucket"
    );
    has!(
        download,
        "showNotification(\"Download failed: \" + err.message, \"error\");",
        "failed download is reported as an error"
    );
    Ok(())
}
