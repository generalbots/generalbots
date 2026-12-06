//! Container-faithful zip rewrite for the DOCX patchers (#3266).
//!
//! Adopts the raw-copy rewriter from the Slides crate (`botslides/src/ooxml/
//! patch.rs`, #2041): a part the caller does not replace is copied as **raw
//! compressed data**, so its payload, compression method, modification time,
//! unix mode, name encoding and position in the container all survive exactly.
//! Only a target part is decompressed, edited and re-emitted, and that one
//! keeps the source entry's compression method, timestamp and mode. The
//! archive comment is carried over.
//!
//! Re-packing every part — the old behaviour — reset every timestamp to the
//! save moment and re-deflated stored entries, which matters for DLP/AV
//! heuristics and any tooling that diffs containers.

use std::io::{Cursor, Read, Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Rewrites `original`, giving `replace` a chance to rewrite the named parts.
///
/// `replace` returns `Ok(None)` to keep a part as it is; every part that is not
/// a target is copied as raw compressed data.
pub(crate) fn rewrite_package(
    original: &[u8],
    targets: &[&str],
    mut replace: impl FnMut(&str, &[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<Vec<u8>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|error| format!("open docx: {error}"))?;
    let comment = archive.comment().to_vec();
    let mut output = Cursor::new(Vec::new());

    {
        let mut writer = ZipWriter::new(&mut output);
        for index in 0..archive.len() {
            let name = match archive.by_index(index) {
                Ok(entry) => match entry.name() {
                    Ok(name) => Some(name.to_string()),
                    Err(error) => {
                        log::warn!(
                            "docx rewrite: entry {index} has no readable name ({error}); copied as is"
                        );
                        None
                    }
                },
                Err(error) => return Err(format!("read entry {index}: {error}")),
            };
            let Some(name) = name else {
                copy_raw(&mut archive, index, &mut writer)?;
                continue;
            };
            if !targets.iter().any(|target| target == &name) {
                copy_raw(&mut archive, index, &mut writer)?;
                continue;
            }

            let content = {
                let mut entry = archive
                    .by_index(index)
                    .map_err(|error| format!("read {name}: {error}"))?;
                let mut content = Vec::new();
                entry
                    .read_to_end(&mut content)
                    .map_err(|error| format!("read {name}: {error}"))?;
                content
            };
            let Some(replacement) = replace(&name, &content)? else {
                copy_raw(&mut archive, index, &mut writer)?;
                continue;
            };

            let options = entry_options(&mut archive, index)?;
            writer
                .start_file(&name, options)
                .map_err(|error| format!("start {name}: {error}"))?;
            writer
                .write_all(&replacement)
                .map_err(|error| format!("write {name}: {error}"))?;
        }

        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|error| format!("comment: {error}"))?;
        writer
            .finish()
            .map_err(|error| format!("finish archive: {error}"))?;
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
        .map_err(|error| format!("read entry {index}: {error}"))?;
    writer
        .raw_copy_file(entry)
        .map_err(|error| format!("copy entry {index}: {error}"))?;
    Ok(())
}

/// Keeps the entry's compression method, timestamp and unix mode so a rewritten
/// part does not look like a different file to Word.
fn entry_options(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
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
