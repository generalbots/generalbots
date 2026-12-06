//! Container-faithful zip rewrite for the xlsx passthrough (#3266).
//!
//! Adopts the raw-copy rewriter from the Slides crate (`botslides/src/ooxml/
//! patch.rs`, #2041): an entry whose bytes did not change is copied as **raw
//! compressed data**, so its payload, compression method, modification time,
//! unix mode, name encoding and position in the container all survive exactly.
//!
//! Only an entry the model actually changed is re-emitted, and that one keeps
//! the source entry's compression method, timestamp and mode. The archive
//! comment is carried over. Re-packing every part — the old behaviour — reset
//! every timestamp to the save moment and re-deflated stored entries, which
//! breaks DLP/AV heuristics and any tooling that diffs containers.

use std::io::{Cursor, Read, Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Every entry of `bytes` as `(name, decompressed bytes)`, in container order.
///
/// An entry whose name is not readable as UTF-8 is left out of the model: the
/// writer still copies it verbatim, it just cannot be targeted by name.
pub fn read_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|error| format!("open xlsx zip: {error}"))?;
    let mut entries = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("read zip entry {index}: {error}"))?;
        let name = match entry.name() {
            Ok(name) => name.to_string(),
            Err(error) => {
                log::warn!("xlsx rewrite: entry {index} has no readable name ({error}); copied as is");
                continue;
            }
        };
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|error| format!("read zip entry {name}: {error}"))?;
        entries.push((name, data));
    }
    Ok(entries)
}

/// Writes `entries` back into the package, taking every entry whose bytes are
/// unchanged from `original` as a raw compressed copy.
///
/// `entries` is the whole target container: a name present in `original` but
/// missing from `entries` was deleted, and a name only in `entries` is new.
pub fn write_package(original: &[u8], entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|error| format!("open xlsx zip: {error}"))?;
    let comment = archive.comment().to_vec();
    let mut written = vec![false; entries.len()];
    let mut output = Cursor::new(Vec::new());

    {
        let mut writer = ZipWriter::new(&mut output);
        for index in 0..archive.len() {
            let name = match archive.by_index(index) {
                Ok(entry) => match entry.name() {
                    Ok(name) => Some(name.to_string()),
                    Err(error) => {
                        log::warn!(
                            "xlsx rewrite: entry {index} has no readable name ({error}); copied as is"
                        );
                        None
                    }
                },
                Err(error) => return Err(format!("read zip entry {index}: {error}")),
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
                    .map_err(|error| format!("zip start {name}: {error}"))?;
                writer
                    .write_all(&entries[position].1)
                    .map_err(|error| format!("zip write {name}: {error}"))?;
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
                .map_err(|error| format!("zip start {name}: {error}"))?;
            writer
                .write_all(data)
                .map_err(|error| format!("zip write {name}: {error}"))?;
        }

        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|error| format!("zip comment: {error}"))?;
        writer
            .finish()
            .map_err(|error| format!("zip finish: {error}"))?;
    }

    Ok(output.into_inner())
}

/// Copies one archive entry without decompressing or re-deflating it.
fn copy_raw<W: Write + Seek>(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    index: usize,
    writer: &mut ZipWriter<W>,
) -> Result<(), String> {
    let entry = archive
        .by_index(index)
        .map_err(|error| format!("read zip entry {index}: {error}"))?;
    writer
        .raw_copy_file(entry)
        .map_err(|error| format!("zip copy entry {index}: {error}"))?;
    Ok(())
}

/// Whether the entry's decompressed bytes are the ones the model hands back.
fn unchanged(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    index: usize,
    expected: &[u8],
) -> Result<bool, String> {
    let mut entry = archive
        .by_index(index)
        .map_err(|error| format!("read zip entry {index}: {error}"))?;
    let mut data = Vec::with_capacity(expected.len());
    entry
        .read_to_end(&mut data)
        .map_err(|error| format!("read zip entry {index}: {error}"))?;
    Ok(data == expected)
}

/// Keeps the entry's compression method, timestamp and unix mode so a rewritten
/// part does not look like a different file to Excel.
fn entry_options(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    index: usize,
) -> Result<SimpleFileOptions, String> {
    let entry = archive
        .by_index(index)
        .map_err(|error| format!("read zip entry {index}: {error}"))?;
    let mut options = SimpleFileOptions::default().compression_method(entry.compression());
    if let Some(modified) = entry.last_modified() {
        options = options.last_modified_time(modified);
    }
    if let Some(mode) = entry.unix_mode() {
        options = options.unix_permissions(mode);
    }
    Ok(options)
}
