//! Offline Rust source guards for QA issue #4374:
//! Explorer (Drive) — My Files folder creation, cancelled prompt and breadcrumb.
//!
//! Run with the Rust botcheck package:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4374_drive_my_files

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
fn my_files_folder_creation_cancel_and_breadcrumb_contract(
) -> Result<(), Box<dyn std::error::Error>> {
    let html = read_repo("botui/ui/suite/drive/drive.html")?;
    let tabs = read_repo("botui/ui/suite/drive/modules/05_files_tabs.js")?;
    let files = read_repo("botui/ui/suite/drive/modules/05_files.js")?;
    let render = read_repo("botui/ui/suite/drive/modules/06_render.js")?;
    let modal = read_repo("botui/ui/suite/js/gb-modal.js")?;

    has!(&html, "id=\"tab-myfiles\"", "My Files tab");
    has!(&html, "id=\"new-folder-btn\"", "New Folder action");
    has!(&html, "id=\"file-input\"", "upload input");
    has!(&html, "id=\"drive-content\"", "file listing mount");
    has!(&html, "class=\"drive-breadcrumb\"", "breadcrumb mount");

    // My Files discovers the bucket before building its per-user path and
    // never targets Shared or another customer's tree.
    let load_my_files = section(&tabs, "async function loadMyFilesTab()", "async function loadHomeTab()", "loadMyFilesTab")?;
    order(
        load_my_files,
        "if (!currentBucket) await discoverBuckets();",
        "var path = buildPathMyFiles();",
        "My Files discovers the bucket before building its path",
    );
    has!(load_my_files, "currentPath = path;", "My Files opens its own path");
    order(load_my_files, "currentPath = path;", "currentScope = \"bot\";", "My Files sets path before loading");
    let my_files_path = section(&tabs, "function buildPathMyFiles()", "function buildPathRoot()", "buildPathMyFiles")?;
    has!(
        my_files_path,
        "var login = (userInfo ? (userInfo.username || \"unknown\") : \"unknown\").toLowerCase();",
        "My Files path is derived from the signed-in user"
    );
    has!(
        my_files_path,
        "return currentGborgBranch + \".gbai/users.gbdrive/\" + login;",
        "My Files org path stays under users.gbdrive"
    );
    lacks!(my_files_path, "shared.gbdrive", "My Files path never targets Shared");

    // Folder creation posts the active bucket/path/scope and trims the name;
    // cancel/blank returns before any request and leaves the list unchanged.
    let create = section(&files, "async function createFolder()", "async function fetchRecentEntries()", "createFolder")?;
    order(
        create,
        "if (!name || !String(name).trim()) return;",
        "apiRequest(\"/createFolder\"",
        "cancel or blank prompt never posts",
    );
    for needle in [
        "bucket: getEffectiveBucket(),",
        "path: currentPath,",
        "name: String(name).trim(),",
        "scope: currentScope,",
    ] {
        has!(create, needle, "createFolder request carries the active folder");
    }
    let create_try = section(create, "try {", "} catch (err) {", "createFolder try")?;
    order(
        create_try,
        "await apiRequest(\"/createFolder\"",
        "loadFiles(currentPath, currentBucket);",
        "folder list refreshes only after create succeeds",
    );
    let catch_at = create.find("} catch (err) {").unwrap_or_else(|| panic!("createFolder: missing catch branch"));
    lacks!(&create[catch_at..], "loadFiles(", "failed or cancelled create leaves the list unchanged");
    has!(&modal, "var cancelLabel = options.cancelLabel || tr(\"modal-cancel\", \"Cancel\");", "New Folder dialog has Cancel");
    has!(
        &modal,
        "return settle(dialog, dialog.kind === \"alert\" ? undefined : (dialog.kind === \"prompt\" ? null : false));",
        "Cancel settles a prompt with null"
    );
    has!(
        &modal,
        "else if (typeof options.onOk === \"function\" && kind === \"prompt\") options.onOk(result);",
        "prompt onOk receives the cancelled null result"
    );
    has!(&modal, "if (event.key === \"Escape\") {", "Escape cancels the dialog");

    // The My Files breadcrumb root names My Files and returns to its own root;
    // opening a folder paints that folder as the current breadcrumb segment.
    let breadcrumb = section(&render, "function driveBreadcrumbRootTarget()", "function basename(path)", "breadcrumb")?;
    has!(breadcrumb, "currentTab === \"myfiles\"", "breadcrumb detects My Files");
    has!(breadcrumb, "gbT(\"drive-my-files\", \"My Files\")", "My Files root label is localized");
    has!(
        breadcrumb,
        "var myFilesPath = typeof buildPathMyFiles === \"function\" ? buildPathMyFiles() : \"\";",
        "breadcrumb root targets the My Files folder"
    );
    has!(
        breadcrumb,
        "onclick=\"DriveModule.loadFiles(\\'' + escapeJs(root.path) + '\\', \\'' + escapeJs(currentBucket) + '\\')\"",
        "breadcrumb root loads its own folder and bucket"
    );
    has!(
        breadcrumb,
        "'<span class=\"breadcrumb-current\">' + escapeHtml(part) + '</span>'",
        "selected folder is named as the current breadcrumb"
    );
    has!(
        breadcrumb,
        "cumulativePath += (cumulativePath ? \"/\" : \"\") + part;",
        "ancestor crumbs build their cumulative folder path"
    );
    Ok(())
}

#[test]
fn my_files_catalog_keys_exist_in_all_locales() -> Result<(), Box<dyn std::error::Error>> {
    const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    for locale in LOCALES {
        let drive_catalog = read_repo(&format!("botlib/locales/{locale}/ui-drive.ftl"))?;
        has!(&drive_catalog, "drive-my-files =", "My Files root label");
        has!(&drive_catalog, "drive-my-drive =", "My Drive root label");
        let shell_catalog = read_repo(&format!("botlib/locales/{locale}/ui-shell.ftl"))?;
        has!(&shell_catalog, "nav-home =", "Home root label");
    }
    Ok(())
}
