//! Offline Rust source guards for QA issue #4374:
//! Explorer (Drive) — backend folder/upload/download keys stay per-folder.
//!
//! Run with the Rust botcheck package:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4374_drive_my_files_backend

use std::fs;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

macro_rules! has {
    ($source:expr, $needle:expr, $label:expr) => {
        assert!($source.contains($needle), "{}: missing `{}`", $label, $needle);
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
fn my_files_backend_keeps_folders_and_bytes_isolated(
) -> Result<(), Box<dyn std::error::Error>> {
    let list_files = read_repo("botserver/crates/botdrive/src/drive_handlers/list_files.rs")?;
    let transfer = read_repo("botserver/crates/botdrive/src/drive_handlers/transfer.rs")?;
    let read_scope = read_repo("botserver/crates/botdrive/src/drive_handlers/read_scope.rs")?;
    let list_page = read_repo("botserver/crates/botdrive/src/drive_handlers/list_page.rs")?;
    let shared = read_repo("botserver/crates/botdrive/src/drive_handlers/cached_quota.rs")?;

    // Folder creation keeps the parent folder and stores an empty marker there.
    let create = section(&list_files, "pub async fn create_folder(", "pub async fn copy_file(", "create_folder")?;
    has!(create, "let parent = normalize_path(&req.path);", "folder create normalizes parent");
    has!(create, "let folder_name = normalize_path(&req.name);", "folder create normalizes name");
    has!(
        create,
        "scoped_key(&prefix, &format!(\"{parent}/{folder_name}\"))",
        "folder create joins the parent folder and name"
    );
    has!(create, ".put_object(&bucket, &key, vec![], None)", "folder marker is written at the key");

    // Listing/children use the exact folder prefix, isolating siblings.
    has!(
        &list_files,
        "format!(\"{}/\", scoped_key(&prefix, &sub_path).trim_end_matches('/'))",
        "listing prefix is the selected folder"
    );
    has!(
        &list_files,
        "build_children_page_items(&full_prefix, &page.objects, &page.common_prefixes)",
        "paged listing returns immediate children of the prefix"
    );
    has!(&list_page, "path: child_path(prefix_trimmed, name),", "folder child path stays under the listed prefix");
    has!(&list_page, "path: child_path(prefix_trimmed, relative),", "file child path stays under the listed prefix");

    // Upload validation refuses before touching live storage; accepted bytes
    // are stored under parent/filename, preserving the chosen folder.
    let upload = section(
        &transfer,
        "pub async fn upload_file_to_drive(",
        "/// `POST /api/files/read`",
        "upload_file_to_drive",
    )?;
    let validate = "upload_policy::validate_upload(UploadClass::Drive, &req.path, \"\", effective)";
    order(upload, validate, "let key = scoped_key(&prefix, &stored_path);", "rejected upload is refused before the key is written");
    let validate_at = upload.find(validate).unwrap_or_else(|| panic!("missing upload validation"));
    let put_at = upload
        .find("drive.put_object(&bucket, &key, stored.clone(), None)")
        .unwrap_or_else(|| panic!("missing drive put"));
    assert!(validate_at < put_at, "upload policy runs before put_object");
    has!(upload, "let parent = normalized", "upload derives the parent folder");
    has!(upload, "format!(\"{parent}/{}\", upload.filename)", "upload stores under its parent folder");
    has!(upload, "let key = scoped_key(&prefix, &stored_path);", "upload key includes the folder path");
    has!(upload, "drive.put_object(&bucket, &key, stored.clone(), None)", "upload writes the keyed object");

    // Downloads read the same resolved key the listing addressed.
    let read_bytes = section(
        &transfer,
        "async fn read_request_bytes(",
        "pub async fn upload_file_to_drive(",
        "read_request_bytes",
    )?;
    has!(read_bytes, "let target = resolve_read_source(", "reads resolve owner/bucket/path");
    has!(read_bytes, ".get_object(&target.bucket, &target.key)", "download reads exact resolved key");
    has!(&transfer, "pub async fn download_file_binary(", "binary download handler exists");
    let binary = section(&transfer, "pub async fn download_file_binary(", "/// #1306", "download_file_binary")?;
    has!(binary, "let data = read_request_bytes(&state, &user, &req).await?;", "binary download reads exact bytes");
    has!(binary, "attachment_disposition(&file_name)", "binary download keeps the file name");
    has!(&read_scope, "let key = scoped_key(&prefix, path);", "bot-scope read resolves the full path key");
    has!(&shared, "format!(\"{prefix}{relative}\")", "scoped_key keeps the prefix + path once");
    Ok(())
}
