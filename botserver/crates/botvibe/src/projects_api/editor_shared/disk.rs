use super::{Edit, StatusCode, Uuid};
use sha2::{Digest, Sha256};
use std::fs::{self, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::path::Path;

const MAX_BYTES: usize = 256 * 1024;

#[cfg(unix)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct FileIdentity(u64, u64);

#[cfg(not(unix))]
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct FileIdentity(std::time::SystemTime);

impl FileIdentity {
    #[cfg(unix)]
    fn from_metadata(value: &Metadata) -> Result<Self, StatusCode> {
        use std::os::unix::fs::MetadataExt;
        Ok(Self(value.dev(), value.ino()))
    }

    #[cfg(not(unix))]
    fn from_metadata(value: &Metadata) -> Result<Self, StatusCode> {
        value.created().map(Self).map_err(io_status)
    }
}

pub(super) struct Snapshot {
    pub identity: FileIdentity,
    pub revision: String,
    pub content: String,
    pub writable: bool,
    permissions: Permissions,
    crlf: bool,
}

impl Snapshot {
    pub fn read(path: &Path) -> Result<Self, StatusCode> {
        if !fs::symlink_metadata(path).map_err(io_status)?.is_file() {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let handle = File::open(path).map_err(io_status)?;
        let metadata = handle.metadata().map_err(io_status)?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let identity = FileIdentity::from_metadata(&metadata)?;
        let mut bytes = Vec::new();
        handle.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(io_status)?;
        if bytes.len() > MAX_BYTES {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let byte_count = bytes.len();
        let revision = digest(&bytes);
        let text = String::from_utf8(bytes).map_err(|_| StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
        let crlf = text.contains("\r\n");
        let content = if crlf { text.replace("\r\n", "\n") } else { text };
        if !is_text(&content) || (crlf && content.matches('\n').count() != byte_count - content.len()) {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let permissions = metadata.permissions();
        Ok(Self { identity, revision, content, writable: !permissions.readonly(), permissions, crlf })
    }

    pub fn replace(&self, path: &Path, content: String) -> Result<Self, StatusCode> {
        if !is_text(&content) || !self.writable {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let bytes = if self.crlf { content.replace('\n', "\r\n").into_bytes() } else { content.as_bytes().to_vec() };
        if bytes.len() > MAX_BYTES {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        // Stage beside the target so readers see an intact revision even when a write fails.
        let temp = path.with_file_name(format!(".gb-editor-{}", Uuid::new_v4()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut handle = options.open(&temp).map_err(io_status)?;
        let staged = (|| {
            handle.write_all(&bytes).map_err(io_status)?;
            handle.set_permissions(self.permissions.clone()).map_err(io_status)?;
            handle.sync_all().map_err(io_status)?;
            FileIdentity::from_metadata(&handle.metadata().map_err(io_status)?)
        })();
        drop(handle);
        let result = staged.and_then(|identity| {
            let current = Self::read(path)?;
            if current.identity != self.identity || current.revision != self.revision || !current.writable {
                return Err(StatusCode::CONFLICT);
            }
            fs::rename(&temp, path).map_err(io_status)?;
            Ok(Self {
                identity, content, revision: digest(&bytes), writable: true,
                permissions: self.permissions.clone(), crlf: self.crlf,
            })
        });
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

fn is_text(text: &str) -> bool {
    text.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\t'))
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn io_status(error: io::Error) -> StatusCode {
    match error.kind() {
        io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}

// Browser offsets are UTF-16 units. Reject offsets that split a scalar rather
// than rounding the edit onto another character.
fn byte_offset(text: &str, target: usize) -> Option<usize> {
    let mut units = 0;
    for (offset, ch) in text.char_indices() {
        if units == target {
            return Some(offset);
        }
        units += ch.len_utf16();
        if units > target {
            return None;
        }
    }
    (units == target).then_some(text.len())
}

pub(super) fn apply_edit(base: &str, edit: &Edit) -> Option<String> {
    let start = byte_offset(base, edit.start)?;
    let end = byte_offset(base, edit.end)?;
    if start > end || !is_text(&edit.insert) || base.len() - (end - start) + edit.insert.len() > MAX_BYTES {
        return None;
    }
    let mut text = String::with_capacity(base.len() - (end - start) + edit.insert.len());
    text.push_str(&base[..start]);
    text.push_str(&edit.insert);
    text.push_str(&base[end..]);
    Some(text)
}
