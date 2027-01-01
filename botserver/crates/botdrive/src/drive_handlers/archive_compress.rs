//! #4663 — Bounded single-stream and compressed-TAR codecs.
//!
//! Every decoder reads through a hard byte cap derived from the compressed
//! source size and the archive ratio budget. Decoded bytes are then handed to
//! the existing path-safe TAR scanner or emitted as one derived-name entry.

use super::archive_format::FormatSpec;
use super::archive_safe::*;
use super::archive_tar::{extract_tar_entries, list_tar};
use super::archive_types::*;
use std::io::{Cursor, Read};

// Standard xz -9 uses a 64 MiB dictionary plus ~104 KiB decoder overhead.
const XZ_MEM_LIMIT_KB: u32 = 64 * 1024 + 1024;
const ZSTD_WINDOW_LOG_MAX: u32 = 24;
const READ_CHUNK_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompressedCodec {
    Gzip,
    Bzip2,
    Xz,
    Zstd,
    Lz4,
}

impl CompressedCodec {
    pub(crate) fn label(self) -> &'static str {
        match self {
            CompressedCodec::Gzip => "gzip",
            CompressedCodec::Bzip2 => "bzip2",
            CompressedCodec::Xz => "xz",
            CompressedCodec::Zstd => "zstd",
            CompressedCodec::Lz4 => "lz4",
        }
    }
}

fn decode_issue(error: std::io::Error) -> ArchiveIssue {
    let code = if error.kind() == std::io::ErrorKind::UnexpectedEof {
        "truncated_archive"
    } else {
        "corrupt_archive"
    };
    ArchiveIssue::new(
        code,
        format!("Compressed archive could not be decoded: {error}"),
    )
}

fn decompression_limit(compressed_len: usize, max_output: u64) -> u64 {
    let ratio_limit = (compressed_len as u64).saturating_mul(ARCHIVE_MAX_RATIO as u64);
    ratio_limit.min(max_output)
}

fn read_bounded<R: Read>(mut reader: R, limit: u64) -> ArchiveResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = [0u8; READ_CHUNK_BYTES];
    loop {
        let read = reader.read(&mut buffer).map_err(decode_issue)?;
        if read == 0 {
            break;
        }
        let next = (out.len() as u64).saturating_add(read as u64);
        if next > limit {
            return Err(ArchiveIssue::new(
                "archive_bomb",
                format!(
                    "Compressed archive expands beyond the {} byte budget",
                    limit
                ),
            ));
        }
        out.extend_from_slice(&buffer[..read]);
    }
    Ok(out)
}

pub(crate) fn decompress(
    codec: CompressedCodec,
    data: &[u8],
    max_output: u64,
) -> ArchiveResult<Vec<u8>> {
    if data.is_empty() {
        return Err(ArchiveIssue::new(
            "truncated_archive",
            "Compressed archive is empty",
        ));
    }
    let limit = decompression_limit(data.len(), max_output);
    match codec {
        CompressedCodec::Gzip => {
            let decoder = flate2::read::MultiGzDecoder::new(Cursor::new(data));
            read_bounded(decoder, limit)
        }
        CompressedCodec::Bzip2 => {
            let decoder = bzip2::read::MultiBzDecoder::new(Cursor::new(data));
            read_bounded(decoder, limit)
        }
        CompressedCodec::Xz => {
            let decoder = lzma_rust2::XzReader::new_mem_limit(
                Cursor::new(data),
                true,
                XZ_MEM_LIMIT_KB,
            );
            read_bounded(decoder, limit)
        }
        CompressedCodec::Zstd => {
            let mut decoder =
                zstd::stream::read::Decoder::new(Cursor::new(data)).map_err(decode_issue)?;
            decoder
                .window_log_max(ZSTD_WINDOW_LOG_MAX)
                .map_err(decode_issue)?;
            read_bounded(decoder, limit)
        }
        CompressedCodec::Lz4 => {
            let frame_magic = data.starts_with(&[0x04, 0x22, 0x4d, 0x18]);
            let legacy_magic = data.starts_with(&[0x02, 0x21, 0x4c, 0x18]);
            if !frame_magic && !legacy_magic {
                return Err(ArchiveIssue::new(
                    "corrupt_archive",
                    "LZ4 stream does not start with a valid frame signature",
                ));
            }
            let decoder = lz4_flex::frame::FrameDecoder::new(Cursor::new(data));
            read_bounded(decoder, limit)
        }
    }
}

fn derived_stream_name(file_name: &str, spec: &FormatSpec) -> String {
    let base = file_name
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or(file_name);
    let lower = base.to_ascii_lowercase();
    let suffix = match spec.id {
        "gz" => Some(".gz"),
        "bz2" => Some(".bz2"),
        "xz" => Some(".xz"),
        "zst" => Some(".zst"),
        "lz4" => Some(".lz4"),
        _ => None,
    };
    let derived = match suffix {
        Some(suffix) if lower.ends_with(suffix) && base.len() > suffix.len() => {
            base[..base.len() - suffix.len()].to_string()
        }
        _ => base.to_string(),
    };
    match safe_entry_path(&derived, false) {
        Ok(name) if !name.is_empty() => name,
        _ => "data".to_string(),
    }
}

fn stream_selected(name: &str, selected: Option<&[String]>) -> bool {
    let Some(selected) = selected else {
        return true;
    };
    let trimmed = name.trim_matches('/');
    selected
        .iter()
        .any(|wanted| wanted.trim_matches('/') == trimmed)
}

pub(crate) fn list_compressed_stream(
    file_name: &str,
    spec: &FormatSpec,
    codec: CompressedCodec,
    data: &[u8],
) -> ArchiveResult<ArchiveSummary> {
    let decompressed = decompress(codec, data, ARCHIVE_MAX_ENTRY_BYTES)?;
    let compressed = data.len() as u64;
    let uncompressed = decompressed.len() as u64;
    let entry_name = derived_stream_name(file_name, spec);
    let mut summary = ArchiveSummary::base(
        spec.id,
        spec.name,
        spec.extensions,
        spec.capabilities(),
        compressed,
    );
    summary.original_name = Some(entry_name.clone());
    summary.entries = vec![ArchiveEntry::file(
        entry_name,
        uncompressed,
        compressed,
        None,
        false,
        Some(codec.label().to_string()),
    )];
    summary.refresh_totals();
    Ok(summary)
}

pub(crate) fn extract_compressed_stream(
    file_name: &str,
    spec: &FormatSpec,
    codec: CompressedCodec,
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let decompressed = decompress(codec, data, ARCHIVE_MAX_ENTRY_BYTES)?;
    let entry_name = derived_stream_name(file_name, spec);
    if !stream_selected(&entry_name, selected) {
        return Err(ArchiveIssue::new(
            "no_entries",
            "None of the selected archive entries exist",
        ));
    }
    let mut budget = ExtractionBudget::new();
    let safe_name = budget.accept_name(&entry_name, false)?;
    let compressed = data.len() as u64;
    let uncompressed = decompressed.len() as u64;
    budget.charge(uncompressed, compressed)?;
    budget.charge_total_ratio(compressed)?;
    Ok(vec![ExtractedEntry {
        name: safe_name,
        directory: false,
        size: uncompressed,
        data: decompressed,
    }])
}

pub(crate) fn list_compressed_tar(
    spec: &FormatSpec,
    codec: CompressedCodec,
    data: &[u8],
) -> ArchiveResult<ArchiveSummary> {
    let decompressed = decompress(codec, data, ARCHIVE_MAX_TOTAL_BYTES)?;
    let mut summary = list_tar(&decompressed, spec)?;
    let compressed = data.len() as u64;
    summary.total_compressed = compressed;
    summary.ratio = safe_ratio(compressed, summary.total_uncompressed);
    Ok(summary)
}

pub(crate) fn extract_compressed_tar(
    codec: CompressedCodec,
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let decompressed = decompress(codec, data, ARCHIVE_MAX_TOTAL_BYTES)?;
    extract_tar_entries(&decompressed, selected)
}
