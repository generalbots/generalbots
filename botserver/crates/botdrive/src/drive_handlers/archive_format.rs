//! #4663 — Explicit archive format matrix and magic-first detection.
//! Magic bytes win over extension hints; every unsupported family carries a
//! typed reason instead of failing silently.

use super::archive_compress::CompressedCodec;
use super::archive_types::{ArchiveCapabilities, ArchiveSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArchiveKind {
    Zip,
    Tar,
    Ar,
    Cpio,
    CompressedStream(CompressedCodec),
    CompressedTar(CompressedCodec),
    Unsupported,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FormatSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    pub kind: ArchiveKind,
    pub can_list: bool,
    pub can_extract: bool,
    pub can_create: bool,
    pub encryption: bool,
    pub reason: Option<&'static str>,
}

impl FormatSpec {
    pub(crate) fn capabilities(&self) -> ArchiveCapabilities {
        ArchiveCapabilities {
            can_list: self.can_list,
            can_extract: self.can_extract,
            can_create: self.can_create,
            encryption: self.encryption,
        }
    }
}

const fn supported(
    id: &'static str,
    name: &'static str,
    extensions: &'static [&'static str],
    kind: ArchiveKind,
    can_create: bool,
) -> FormatSpec {
    FormatSpec {
        id,
        name,
        extensions,
        kind,
        can_list: true,
        can_extract: true,
        can_create,
        encryption: false,
        reason: None,
    }
}

const fn unsupported(
    id: &'static str,
    name: &'static str,
    extensions: &'static [&'static str],
    kind: ArchiveKind,
    encryption: bool,
    reason: &'static str,
) -> FormatSpec {
    FormatSpec {
        id,
        name,
        extensions,
        kind,
        can_list: false,
        can_extract: false,
        can_create: false,
        encryption,
        reason: Some(reason),
    }
}

const ZIP: FormatSpec = supported(
    "zip",
    "ZIP archive",
    &["zip", "jar", "war", "apk", "epub"],
    ArchiveKind::Zip,
    true,
);
const TAR: FormatSpec = supported(
    "tar",
    "TAR archive",
    &["tar"],
    ArchiveKind::Tar,
    false,
);
const AR: FormatSpec = supported(
    "ar",
    "Unix ar archive",
    &["ar", "deb"],
    ArchiveKind::Ar,
    false,
);
const CPIO: FormatSpec = supported(
    "cpio",
    "CPIO archive",
    &["cpio"],
    ArchiveKind::Cpio,
    false,
);
const SEVEN_Z: FormatSpec = unsupported(
    "7z",
    "7-Zip archive",
    &["7z"],
    ArchiveKind::Unsupported,
    true,
    "unsupported_format",
);
const RAR: FormatSpec = unsupported(
    "rar",
    "RAR archive",
    &["rar"],
    ArchiveKind::Unsupported,
    true,
    "unsupported_format",
);
const GZ: FormatSpec = supported(
    "gz",
    "Gzip compressed archive",
    &["gz"],
    ArchiveKind::CompressedStream(CompressedCodec::Gzip),
    false,
);
const TGZ: FormatSpec = supported(
    "tgz",
    "Gzip-compressed TAR archive",
    &["tgz", "tar.gz"],
    ArchiveKind::CompressedTar(CompressedCodec::Gzip),
    false,
);
const BZ2: FormatSpec = supported(
    "bz2",
    "Bzip2 compressed archive",
    &["bz2"],
    ArchiveKind::CompressedStream(CompressedCodec::Bzip2),
    false,
);
const TBZ2: FormatSpec = supported(
    "tbz2",
    "Bzip2-compressed TAR archive",
    &["tbz2", "tar.bz2"],
    ArchiveKind::CompressedTar(CompressedCodec::Bzip2),
    false,
);
const XZ: FormatSpec = supported(
    "xz",
    "XZ compressed archive",
    &["xz"],
    ArchiveKind::CompressedStream(CompressedCodec::Xz),
    false,
);
const TXZ: FormatSpec = supported(
    "txz",
    "XZ-compressed TAR archive",
    &["txz", "tar.xz"],
    ArchiveKind::CompressedTar(CompressedCodec::Xz),
    false,
);
const ZST: FormatSpec = supported(
    "zst",
    "Zstandard compressed archive",
    &["zst"],
    ArchiveKind::CompressedStream(CompressedCodec::Zstd),
    false,
);
const TAR_ZST: FormatSpec = supported(
    "tzst",
    "Zstandard-compressed TAR archive",
    &["tar.zst"],
    ArchiveKind::CompressedTar(CompressedCodec::Zstd),
    false,
);
const LZ4: FormatSpec = unsupported(
    "lz4",
    "LZ4 compressed archive",
    &["lz4", "tar.lz4"],
    ArchiveKind::Unsupported,
    false,
    "codec_unavailable",
);
const CAB: FormatSpec = unsupported(
    "cab",
    "Cabinet archive",
    &["cab"],
    ArchiveKind::Unsupported,
    true,
    "unsupported_format",
);
const ISO: FormatSpec = unsupported(
    "iso",
    "Disk image",
    &["iso"],
    ArchiveKind::Unsupported,
    false,
    "unsupported_format",
);
const RPM: FormatSpec = unsupported(
    "rpm",
    "RPM package",
    &["rpm"],
    ArchiveKind::Unsupported,
    false,
    "unsupported_format",
);
const MULTI_VOLUME: FormatSpec = unsupported(
    "multi-volume",
    "Multi-volume archive",
    &[],
    ArchiveKind::Unsupported,
    false,
    "multi_volume_archive",
);
const UNKNOWN: FormatSpec = unsupported(
    "unknown",
    "Archive",
    &[],
    ArchiveKind::Unsupported,
    false,
    "unsupported_format",
);
const OFFICE: FormatSpec = unsupported(
    "office-package",
    "Office package",
    &["docx", "xlsx", "pptx", "ods", "odt", "odp"],
    ArchiveKind::Unsupported,
    false,
    "document_container_not_archive",
);

pub(crate) const FORMAT_MATRIX: &[FormatSpec] = &[
    ZIP,
    TAR,
    AR,
    CPIO,
    GZ,
    TGZ,
    BZ2,
    TBZ2,
    XZ,
    TXZ,
    ZST,
    TAR_ZST,
    SEVEN_Z,
    RAR,
    LZ4,
    CAB,
    ISO,
    RPM,
];

fn starts_with(data: &[u8], offset: usize, needle: &[u8]) -> bool {
    match data.get(offset..offset.saturating_add(needle.len())) {
        Some(window) => window == needle,
        None => false,
    }
}

fn lower_name(name: &str) -> String {
    name.rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase()
}

fn extension_of(lower: &str) -> &str {
    if lower.ends_with(".tar.gz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.zst")
        || lower.ends_with(".tar.lz4")
    {
        let index = lower.rfind(".tar.").unwrap_or(0);
        return &lower[index + 1..];
    }
    lower.rsplit('.').next().unwrap_or("")
}

fn is_multi_volume(lower: &str) -> bool {
    lower.ends_with(".001")
        || lower.ends_with(".part1.rar")
        || lower.ends_with(".part01.rar")
        || (lower.len() > 4
            && lower.as_bytes()[lower.len() - 4] == b'.'
            && lower.as_bytes()[lower.len() - 3] == b'r'
            && lower.as_bytes()[lower.len() - 2].is_ascii_digit()
            && lower.as_bytes()[lower.len() - 1].is_ascii_digit())
}

fn spec_by_extension(ext: &str) -> Option<&'static FormatSpec> {
    match ext {
        "zip" | "jar" | "war" | "apk" | "epub" => Some(&ZIP),
        "tar" => Some(&TAR),
        "ar" | "deb" => Some(&AR),
        "cpio" => Some(&CPIO),
        "gz" => Some(&GZ),
        "tgz" | "tar.gz" => Some(&TGZ),
        "bz2" => Some(&BZ2),
        "tbz2" | "tar.bz2" => Some(&TBZ2),
        "xz" => Some(&XZ),
        "txz" | "tar.xz" => Some(&TXZ),
        "zst" => Some(&ZST),
        "tar.zst" | "tzst" => Some(&TAR_ZST),
        "lz4" | "tar.lz4" => Some(&LZ4),
        "7z" => Some(&SEVEN_Z),
        "rar" => Some(&RAR),
        "cab" => Some(&CAB),
        "iso" => Some(&ISO),
        "rpm" => Some(&RPM),
        "docx" | "xlsx" | "pptx" | "ods" | "odt" | "odp" => Some(&OFFICE),
        _ => None,
    }
}

pub(crate) fn format_matrix() -> &'static [FormatSpec] {
    FORMAT_MATRIX
}

pub(crate) fn detect_format(file_name: &str, data: &[u8]) -> &'static FormatSpec {
    let lower = lower_name(file_name);
    let ext = extension_of(&lower);
    if is_multi_volume(&lower) {
        return &MULTI_VOLUME;
    }
    if starts_with(data, 0, b"PK\x03\x04")
        || starts_with(data, 0, b"PK\x05\x06")
        || starts_with(data, 0, b"PK\x07\x08")
    {
        if matches!(ext, "docx" | "xlsx" | "pptx" | "ods" | "odt" | "odp") {
            return &OFFICE;
        }
        return spec_by_extension(ext).unwrap_or(&ZIP);
    }
    if starts_with(data, 0, &[0x1f, 0x8b]) {
        return if ext == "tgz" || ext == "tar.gz" {
            &TGZ
        } else {
            &GZ
        };
    }
    if starts_with(data, 0, b"7z\xbc\xaf'\x1c") {
        return &SEVEN_Z;
    }
    if starts_with(data, 0, b"Rar!\x1a\x07") {
        return &RAR;
    }
    if starts_with(data, 0, b"BZh") {
        return if ext == "tbz2" || ext == "tar.bz2" {
            &TBZ2
        } else {
            &BZ2
        };
    }
    if starts_with(data, 0, &[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00]) {
        return if ext == "txz" || ext == "tar.xz" {
            &TXZ
        } else {
            &XZ
        };
    }
    if starts_with(data, 0, &[0x28, 0xb5, 0x2f, 0xfd]) {
        return if ext == "tar.zst" || ext == "tzst" {
            &TAR_ZST
        } else {
            &ZST
        };
    }
    if starts_with(data, 0, &[0x04, 0x22, 0x4d, 0x18]) {
        return &LZ4;
    }
    if starts_with(data, 0, b"MSCF") {
        return &CAB;
    }
    if starts_with(data, 0, b"070701") || starts_with(data, 0, b"070702") {
        return &CPIO;
    }
    if starts_with(data, 0, b"!<arch>\n") {
        return &AR;
    }
    if starts_with(data, 32769, b"CD001") {
        return &ISO;
    }
    if starts_with(data, 0, &[0xed, 0xab, 0xee, 0xdb]) {
        return &RPM;
    }
    if starts_with(data, 257, b"ustar") || ext == "tar" {
        return &TAR;
    }
    if data.is_empty() {
        return spec_by_extension(ext).unwrap_or(&UNKNOWN);
    }
    &UNKNOWN
}

pub(crate) fn unsupported_summary(spec: &FormatSpec, data: &[u8]) -> ArchiveSummary {
    let mut summary = ArchiveSummary::base(
        spec.id,
        spec.name,
        spec.extensions,
        spec.capabilities(),
        data.len() as u64,
    );
    let reason = spec.reason.unwrap_or("unsupported_format");
    summary.set_status("unsupported", Some(reason), Some(reason));
    if spec.id == "gz" || spec.id == "tgz" {
        apply_gzip_header_facts(&mut summary, data);
    }
    summary
}

fn apply_gzip_header_facts(summary: &mut ArchiveSummary, data: &[u8]) {
    if data.len() < 18 {
        summary.truncated = true;
        summary.warning = Some("gzip-too-small".to_string());
        return;
    }
    let flags = data[3];
    let mut pos = 10usize;
    if flags & 4 != 0 && pos + 2 <= data.len() {
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos = pos.saturating_add(2).saturating_add(xlen);
    }
    if flags & 8 != 0 {
        let start = pos;
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos >= data.len() {
            summary.truncated = true;
        } else if pos > start {
            summary.original_name =
                Some(String::from_utf8_lossy(&data[start..pos]).to_string());
        }
    }
    let end = data.len();
    let isize = u32::from_le_bytes([
        data[end - 4],
        data[end - 3],
        data[end - 2],
        data[end - 1],
    ]) as u64;
    summary.total_uncompressed = isize;
    summary.ratio = super::archive_types::safe_ratio(data.len() as u64, isize);
}
