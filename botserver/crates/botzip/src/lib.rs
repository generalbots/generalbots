//! Shared helpers for preserving ZIP package entries across office file types.

use std::io::{Read, Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Copies one archive entry without decompressing or re-deflating it.
pub fn copy_raw<W: Write + Seek, R: Read + Seek>(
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

/// Carries the compression method, timestamp, and unix mode to a rewritten
/// entry so changing one package part does not reset the other metadata.
pub fn entry_options<R: Read + Seek>(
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
