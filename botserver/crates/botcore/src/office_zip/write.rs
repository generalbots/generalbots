//! Writing an OOXML package back without re-packing it (#3266, #2041).
//!
//! Every entry the caller did not change is handed to
//! [`ZipWriter::raw_copy_file`], which copies the stored compressed bytes and
//! their metadata as they are. Only a changed entry is re-emitted, and it is
//! written with the source entry's compression method, timestamp and unix mode.

use std::io::{Cursor, Read, Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::edits::PackageEdits;
use super::read::{entry_name, open};

/// Rebuilds `original`, giving `replace` a chance to rewrite the named parts.
///
/// `replace` returns `Ok(None)` to keep a part as it is. Every part that is not
/// a target is copied as raw compressed data.
pub fn rewrite_package<S: AsRef<str>>(
    original: &[u8],
    targets: &[S],
    mut replace: impl FnMut(&str, &[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<Vec<u8>, String> {
    let mut edits = PackageEdits::new();
    for target in targets {
        let target: &str = target.as_ref();
        let Some(content) = super::read::read_part_bytes(original, target)? else {
            continue;
        };
        if let Some(bytes) = replace(target, &content)? {
            if bytes != content {
                edits.put(target, bytes);
            }
        }
    }
    rewrite_package_editing(original, &edits)
}

/// Writes the package back with the given edits applied. Untouched entries are
/// raw-copied in their original order; new entries are appended. When the edits
/// cannot change any member, the original archive bytes are returned as is.
pub fn rewrite_package_editing(original: &[u8], edits: &PackageEdits) -> Result<Vec<u8>, String> {
    if edits.is_empty() {
        // Nothing changed, so the save must hand back the very same file.
        return Ok(original.to_vec());
    }

    let mut archive = open(original)?;
    if !edits_change_package(&mut archive, edits)? {
        // Every named replacement equals the source bytes and no member is
        // added or removed; keep the original archive, metadata included.
        return Ok(original.to_vec());
    }
    let comment = archive.comment().to_vec();
    let mut output = Cursor::new(Vec::new());

    {
        let mut writer = ZipWriter::new(&mut output);
        for index in 0..archive.len() {
            let name = {
                let entry = archive
                    .by_index(index)
                    .map_err(|error| format!("read entry {index}: {error}"))?;
                entry_name(&entry, index)
            };
            let Some(name) = name else {
                copy_raw(&mut archive, index, &mut writer)?;
                continue;
            };
            if edits.drops(&name) {
                continue;
            }
            let Some(replacement) = edits.replacement(&name) else {
                copy_raw(&mut archive, index, &mut writer)?;
                continue;
            };

            let options = entry_options(&mut archive, index)?;
            writer
                .start_file(&name, options)
                .map_err(|error| format!("start {name}: {error}"))?;
            writer
                .write_all(replacement)
                .map_err(|error| format!("write {name}: {error}"))?;
        }

        for (name, bytes) in edits.added() {
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            writer
                .start_file(name.as_str(), options)
                .map_err(|error| format!("start {name}: {error}"))?;
            writer
                .write_all(bytes)
                .map_err(|error| format!("write {name}: {error}"))?;
        }

        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|error| format!("comment: {error}"))?;
        writer
            .finish()
            .map_err(|error| format!("finish package: {error}"))?;
    }

    Ok(output.into_inner())
}

/// Writes `entries` back into the package, taking every entry whose bytes are
/// unchanged from `original` as a raw compressed copy.
///
/// `entries` is the whole target container: a name present in `original` but
/// missing from `entries` was deleted, and a name only in `entries` is new.
pub fn write_package(original: &[u8], entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut archive = open(original)?;
    if !entries_change_package(&mut archive, entries)? {
        // The model handed back the same parts; keep the original archive.
        return Ok(original.to_vec());
    }
    let comment = archive.comment().to_vec();
    let mut written = vec![false; entries.len()];
    let mut output = Cursor::new(Vec::new());

    {
        let mut writer = ZipWriter::new(&mut output);
        for index in 0..archive.len() {
            let name = {
                let entry = archive
                    .by_index(index)
                    .map_err(|error| format!("read entry {index}: {error}"))?;
                entry_name(&entry, index)
            };
            let Some(name) = name else {
                copy_raw(&mut archive, index, &mut writer)?;
                continue;
            };
            let Some(position) = entries
                .iter()
                .enumerate()
                .position(|(slot, (entry, _))| !written[slot] && entry == &name)
            else {
                // The model dropped this part (deleted sheet, stale rel).
                continue;
            };

            if unchanged(&mut archive, index, &entries[position].1)? {
                copy_raw(&mut archive, index, &mut writer)?;
            } else {
                let options = entry_options(&mut archive, index)?;
                writer
                    .start_file(&name, options)
                    .map_err(|error| format!("start {name}: {error}"))?;
                writer
                    .write_all(&entries[position].1)
                    .map_err(|error| format!("write {name}: {error}"))?;
            }
            written[position] = true;
        }

        // Parts the model added have no source entry, so there is no metadata
        // to carry: they are written with the writer defaults.
        for (position, (name, data)) in entries.iter().enumerate() {
            if written[position] {
                continue;
            }
            writer
                .start_file(name.as_str(), SimpleFileOptions::default())
                .map_err(|error| format!("start {name}: {error}"))?;
            writer
                .write_all(data)
                .map_err(|error| format!("write {name}: {error}"))?;
        }

        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|error| format!("comment: {error}"))?;
        writer
            .finish()
            .map_err(|error| format!("finish package: {error}"))?;
    }

    Ok(output.into_inner())
}

/// Whether any named replacement differs from the source, a removal targets an
/// existing entry, or an entry is appended.
fn edits_change_package<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    edits: &PackageEdits,
) -> Result<bool, String> {
    for index in 0..archive.len() {
        let name = {
            let entry = archive
                .by_index(index)
                .map_err(|error| format!("read entry {index}: {error}"))?;
            entry_name(&entry, index)
        };
        let Some(name) = name else {
            continue;
        };
        if edits.drops(&name) {
            return Ok(true);
        }
        if let Some(replacement) = edits.replacement(&name) {
            if !unchanged(archive, index, replacement)? {
                return Ok(true);
            }
        }
    }
    Ok(!edits.added().is_empty())
}

/// Whether the handed-back entry list differs from the source archive: a part
/// is missing, added, or its decompressed bytes changed.
fn entries_change_package<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entries: &[(String, Vec<u8>)],
) -> Result<bool, String> {
    let mut matched = vec![false; entries.len()];
    for index in 0..archive.len() {
        let name = {
            let entry = archive
                .by_index(index)
                .map_err(|error| format!("read entry {index}: {error}"))?;
            entry_name(&entry, index)
        };
        let Some(name) = name else {
            continue;
        };
        let Some(position) = entries
            .iter()
            .enumerate()
            .position(|(slot, (entry, _))| !matched[slot] && entry == &name)
        else {
            return Ok(true);
        };
        matched[position] = true;
        if !unchanged(archive, index, &entries[position].1)? {
            return Ok(true);
        }
    }
    Ok(matched.iter().any(|matched| !*matched))
}

/// Copies one archive entry without decompressing or re-deflating it.
fn copy_raw<R: Read + Seek, W: Write + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
    writer: &mut ZipWriter<W>,
) -> Result<(), String> {
    let entry = archive
        .by_index(index)
        .map_err(|error| format!("read entry {index}: {error}"))?;
    writer
        .raw_copy_file(entry)
        .map_err(|error| format!("copy entry {index}: {error}"))?;
    Ok(())
}

/// Whether the entry's decompressed bytes are the ones the model hands back.
fn unchanged<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
    expected: &[u8],
) -> Result<bool, String> {
    let mut entry = archive
        .by_index(index)
        .map_err(|error| format!("read entry {index}: {error}"))?;
    let mut data = Vec::with_capacity(expected.len());
    entry
        .read_to_end(&mut data)
        .map_err(|error| format!("read entry {index}: {error}"))?;
    Ok(data == expected)
}

/// Keeps the entry's compression method, timestamp and unix mode so a rewritten
/// part does not look like a different file to the office application.
fn entry_options<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
) -> Result<SimpleFileOptions, String> {
    let entry = archive
        .by_index(index)
        .map_err(|error| format!("read entry {index}: {error}"))?;
    let mut options = SimpleFileOptions::default().compression_method(entry.compression());
    if let Some(modified) = entry.last_modified() {
        options = options.last_modified_time(modified);
    }
    if let Some(mode) = entry.unix_mode() {
        options = options.unix_permissions(mode);
    }
    Ok(options)
}
