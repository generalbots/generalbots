//! Reading the parts of an OOXML package (#3266).
//!
//! The office crates read a package part by part and hand back only what the
//! model changed; [`super::write`] then needs the container as a whole. These
//! helpers are the read half of that pair.

use std::io::{Cursor, Read};

use zip::ZipArchive;

/// Opens `bytes` as a zip container.
pub(crate) fn open(bytes: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, String> {
    ZipArchive::new(Cursor::new(bytes)).map_err(|error| format!("open package: {error}"))
}

/// The name of entry `index`, or `None` when it is not stored as UTF-8.
///
/// Such an entry cannot be targeted by name, but the writer still copies it as
/// raw compressed data, so it survives a save untouched.
pub(crate) fn entry_name(
    entry: &zip::read::ZipFile<'_, impl Read>,
    index: usize,
) -> Option<String> {
    match entry.name() {
        Ok(name) => Some(name.to_string()),
        Err(error) => {
            log::warn!("office zip: entry {index} has no readable name ({error}); copied as is");
            None
        }
    }
}

/// Every entry of `bytes` as `(name, decompressed bytes)`, in container order.
///
/// An entry whose name is not readable as UTF-8 is left out of the model: the
/// writer still copies it verbatim, it just cannot be targeted by name.
pub fn read_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive = open(bytes)?;
    let mut entries = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("read entry {index}: {error}"))?;
        let Some(name) = entry_name(&entry, index) else {
            continue;
        };
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|error| format!("read {name}: {error}"))?;
        entries.push((name, data));
    }
    Ok(entries)
}

/// Names of every entry, in container order, without decompressing any.
pub fn part_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    let mut archive = open(bytes)?;
    let mut names = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("read entry {index}: {error}"))?;
        if let Some(name) = entry_name(&entry, index) {
            names.push(name);
        }
    }
    Ok(names)
}

/// One entry's decompressed bytes, or `None` when the package lacks it.
pub fn read_part_bytes(bytes: &[u8], name: &str) -> Result<Option<Vec<u8>>, String> {
    let mut archive = open(bytes)?;
    let Ok(mut entry) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut content = Vec::new();
    entry
        .read_to_end(&mut content)
        .map_err(|error| format!("read {name}: {error}"))?;
    Ok(Some(content))
}

/// One XML entry as text, or `None` when the package lacks it.
pub fn read_part_text(bytes: &[u8], name: &str) -> Result<Option<String>, String> {
    Ok(read_part_bytes(bytes, name)?.map(|content| String::from_utf8_lossy(&content).into_owned()))
}
