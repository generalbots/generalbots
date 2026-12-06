//! Package-level ZIP surgery for `.pptx` (#2041, #3268).
//!
//! Every entry that is not edited is copied as raw compressed data, so its
//! bytes — compression method, timestamps and permissions included — survive
//! exactly. Only a targeted part is decompressed, edited and re-deflated, and a
//! slide add/delete is expressed by adding/removing entries, never by rewriting
//! the package from the model.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Rebuilds a package, giving `replace` a chance to rewrite the named parts.
///
/// `replace` returns `None` to keep a part as it is. Every part that is not a
/// target is copied as raw compressed data.
pub fn rewrite_package(
    original: &[u8],
    targets: &[String],
    mut replace: impl FnMut(&str, &[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<Vec<u8>, String> {
    let mut edits = PackageEdits::new();
    for name in part_names(original)? {
        if !targets.iter().any(|target| target == &name) {
            continue;
        }
        let Some(content) = read_part_bytes(original, &name)? else {
            continue;
        };
        if let Some(bytes) = replace(&name, &content)? {
            edits.put(&name, bytes);
        }
    }
    rewrite_package_editing(original, &edits)
}

/// The entries a package rebuild may touch: replace, drop or add.
#[derive(Debug, Default)]
pub struct PackageEdits {
    replace: Vec<(String, Vec<u8>)>,
    remove: Vec<String>,
    add: Vec<(String, Vec<u8>)>,
}

impl PackageEdits {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rewrites one existing entry, keeping its compression, timestamp and mode.
    pub fn put(&mut self, part: &str, bytes: Vec<u8>) {
        self.replace.push((part.to_string(), bytes));
    }

    /// Drops one entry (and, for a slide, its relationship part).
    pub fn remove(&mut self, part: &str) {
        self.remove.push(part.to_string());
    }

    /// Appends an entry the package did not have (a fresh slide part).
    pub fn add(&mut self, part: &str, bytes: Vec<u8>) {
        self.add.push((part.to_string(), bytes));
    }

    pub fn is_empty(&self) -> bool {
        self.replace.is_empty() && self.remove.is_empty() && self.add.is_empty()
    }

    fn replacement(&self, name: &str) -> Option<&[u8]> {
        self.replace
            .iter()
            .find(|(part, _)| part == name)
            .map(|(_, bytes)| bytes.as_slice())
    }

    fn drops(&self, name: &str) -> bool {
        self.remove.iter().any(|part| part == name)
    }
}

/// Writes the package back with the given edits applied. Untouched entries are
/// raw-copied in their original order; new entries are appended.
pub fn rewrite_package_editing(original: &[u8], edits: &PackageEdits) -> Result<Vec<u8>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|e| format!("open pptx: {e}"))?;
    let comment = archive.comment().to_vec();

    let mut output = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut output);

        for index in 0..archive.len() {
            let file = archive
                .by_index(index)
                .map_err(|e| format!("read archive entry: {e}"))?;
            let name = match file.name() {
                Ok(name) => name.to_string(),
                Err(error) => {
                    log::warn!("slides rewrite: archive entry {index} has no readable name ({error}); copying unnamed");
                    String::new()
                }
            };
            if edits.drops(&name) {
                continue;
            }

            let Some(replacement) = edits.replacement(&name) else {
                writer
                    .raw_copy_file(file)
                    .map_err(|e| format!("copy {name}: {e}"))?;
                continue;
            };

            let options = entry_options(&file);
            drop(file);
            writer
                .start_file(&name, options)
                .map_err(|e| format!("start {name}: {e}"))?;
            writer
                .write_all(replacement)
                .map_err(|e| format!("write {name}: {e}"))?;
        }

        for (name, bytes) in &edits.add {
            let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            writer
                .start_file(name, options)
                .map_err(|e| format!("start {name}: {e}"))?;
            writer
                .write_all(bytes)
                .map_err(|e| format!("write {name}: {e}"))?;
        }

        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|e| format!("comment: {e}"))?;
        writer.finish().map_err(|e| format!("finish zip: {e}"))?;
    }

    Ok(output.into_inner())
}

/// Names of every entry in the package, in archive order.
pub fn part_names(original: &[u8]) -> Result<Vec<String>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|e| format!("open pptx: {e}"))?;
    let mut names = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|e| format!("read archive entry: {e}"))?;
        if let Ok(name) = file.name() {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

/// One entry's bytes, or `None` when the package does not have it.
pub fn read_part_bytes(original: &[u8], name: &str) -> Result<Option<Vec<u8>>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|e| format!("open pptx: {e}"))?;
    let Ok(mut file) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut content = Vec::new();
    file.read_to_end(&mut content)
        .map_err(|e| format!("read {name}: {e}"))?;
    Ok(Some(content))
}

/// One XML entry as text, or `None` when the package does not have it.
pub fn read_part_text(original: &[u8], name: &str) -> Result<Option<String>, String> {
    Ok(read_part_bytes(original, name)?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}

/// Keeps the entry's compression method, timestamp and unix mode so a rewritten
/// slide does not look like a different file to PowerPoint.
fn entry_options(file: &zip::read::ZipFile<'_, impl Read>) -> SimpleFileOptions {
    let mut options = SimpleFileOptions::default().compression_method(file.compression());
    if let Some(modified) = file.last_modified() {
        options = options.last_modified_time(modified);
    }
    if let Some(mode) = file.unix_mode() {
        options = options.unix_permissions(mode);
    }
    options
}
