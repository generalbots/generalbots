//! Extension ↔ MIME tables for the upload policy (#2132).
//!
//! One table, two directions: the extension decides the stored type and the
//! declared `Content-Type` must agree with it. Keeping the pair here means a
//! handler cannot invent a type the validator does not know.

/// MIME type implied by an extension, or `None` when the extension is unknown.
#[must_use]
pub fn mime_for_extension(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "rar" => "application/vnd.rar",
        "7z" => "application/x-7z-compressed",
        "xz" => "application/x-xz",
        "bz2" => "application/x-bzip2",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsb" => "application/vnd.ms-excel.sheet.binary.macroenabled.12",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "csv" => "text/csv",
        "txt" | "log" | "bas" | "ast" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "json" => "application/json",
        "xml" => "application/xml",
        "mpp" => "application/vnd.ms-project",
        "rtf" => "application/rtf",
        "html" | "htm" => "text/html",
        "svg" => "image/svg+xml",
        "ics" | "ical" => "text/calendar",
        "yaml" | "yml" | "toml" | "ini" | "sql" | "rs" | "ts" | "css" | "py" => "text/plain",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "tsv" => "text/tab-separated-values",
        "tar" => "application/x-tar",
        "tgz" => "application/gzip",
        "tbz2" => "application/x-bzip2",
        "txz" => "application/x-xz",
        "tzst" => "application/zstd",
        "zst" => "application/zstd",
        "lz4" => "application/x-lz4",
        "tlz4" => "application/x-lz4",
        "cab" => "application/vnd.ms-cab-compressed",
        "iso" => "application/x-iso9660-image",
        "cpio" => "application/x-cpio",
        "ar" => "application/x-archive",
        "war" => "application/java-archive",
        "epub" => "application/epub+zip",
        "pages" => "application/vnd.apple.pages",
        "numbers" => "application/vnd.apple.numbers",
        "key" => "application/vnd.apple.keynote",
        "avif" => "image/avif",
        "heic" | "heif" => "image/heic",
        "ico" => "image/x-icon",
        "psd" => "image/vnd.adobe.photoshop",
        "cr2" => "image/x-canon-cr2",
        "nef" => "image/x-nikon-nef",
        "arw" => "image/x-sony-arw",
        "dng" => "image/x-adobe-dng",
        "raw" => "image/x-raw",
        "jp2" => "image/jp2",
        "aac" => "audio/aac",
        "opus" => "audio/ogg",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "m3u" => "audio/x-mpegurl",
        "m3u8" => "application/vnd.apple.mpegurl",
        "sqlite" | "db" => "application/vnd.sqlite3",
        "cs" => "text/plain",
        "go" => "text/plain",
        "java" => "text/x-java-source",
        "rb" => "text/plain",
        "c" | "h" => "text/x-c",
        "cpp" | "hpp" | "cc" | "cxx" => "text/x-c++",
        "eml" => "message/rfc822",
        "msg" => "application/vnd.ms-outlook",
        "vcf" => "text/vcard",
        "stl" => "model/stl",
        "obj" => "model/obj",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        "fbx" => "application/octet-stream",
        "step" | "stp" => "model/step",
        "dwg" => "image/vnd.dwg",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => return None,
    })
}

/// Extension a detected MIME type is stored under. Used by handlers that
/// receive raw bytes with no filename (the legacy `/api/files/upload-binary`).
#[must_use]
pub fn extension_for_mime(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "application/gzip" => "gz",
        "application/vnd.rar" => "rar",
        "application/x-7z-compressed" => "7z",
        "application/x-xz" => "xz",
        "application/x-bzip2" => "bz2",
        "application/x-tar" => "tar",
        "application/zstd" => "zst",
        "application/x-lz4" => "lz4",
        "application/x-iso9660-image" => "iso",
        "application/x-cpio" => "cpio",
        "application/x-archive" => "ar",
        "application/epub+zip" => "epub",
        "image/avif" => "avif",
        "image/heic" => "heic",
        "image/x-icon" => "ico",
        "image/vnd.adobe.photoshop" => "psd",
        "audio/aac" => "aac",
        "video/x-flv" => "flv",
        "application/vnd.sqlite3" => "sqlite",
        "message/rfc822" => "eml",
        "text/vcard" => "vcf",
        "font/ttf" => "ttf",
        "font/otf" => "otf",
        "font/woff" => "woff",
        "font/woff2" => "woff2",
        "application/x-ole-storage" => "doc",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/markdown" => "md",
        "text/html" => "html",
        "text/xml" | "application/xml" => "xml",
        "application/json" => "json",
        "application/rtf" => "rtf",
        "text/calendar" => "ics",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/x-matroska" => "mkv",
        "video/x-msvideo" => "avi",
        "video/quicktime" => "mov",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "audio/mp4" => "m4a",
        "audio/flac" => "flac",
        _ => return None,
    })
}

/// Client aliases for the same type. Browsers send `audio/x-wav`, `image/jpg`
/// and `application/x-zip-compressed`; the policy compares canonical names.
#[must_use]
pub fn canonical_mime(mime: &str) -> &str {
    match mime {
        "image/jpg" => "image/jpeg",
        "image/x-png" => "image/png",
        "audio/x-m4a" | "audio/m4a" => "audio/mp4",
        "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => "audio/wav",
        "audio/mp3" | "audio/x-mp3" => "audio/mpeg",
        "video/x-m4v" => "video/mp4",
        "application/x-pdf" => "application/pdf",
        "application/x-zip-compressed" => "application/zip",
        "application/x-rar-compressed" => "application/vnd.rar",
        "application/x-gzip" => "application/gzip",
        "image/svg" => "image/svg+xml",
        "application/x-vnd.oasis.opendocument.text" => "application/vnd.oasis.opendocument.text",
        "application/x-vnd.oasis.opendocument.spreadsheet" => {
            "application/vnd.oasis.opendocument.spreadsheet"
        }
        "application/x-vnd.oasis.opendocument.presentation" => {
            "application/vnd.oasis.opendocument.presentation"
        }
        "text/x-markdown" => "text/markdown",
        "text/x-csv" => "text/csv",
        "application/x-json" => "application/json",
        "application/x-7z-compressed" => "application/x-7z-compressed",
        "application/7z" => "application/x-7z-compressed",
        "application/x-compressed-tar" => "application/gzip",
        "application/x-gtar" => "application/gzip",
        "application/x-tgz" => "application/gzip",
        "audio/x-mpegurl" => "audio/x-mpegurl",
        "application/vnd.apple.mpegurl" => "application/vnd.apple.mpegurl",
        _ => mime,
    }
}

/// Text-ish types interchange freely between clients (a `.md` may arrive as
/// `text/plain`), so the declared type is compared as a family.
#[must_use]
pub fn is_text_mime(mime: &str) -> bool {
    mime.starts_with("text/")
        || matches!(
            mime,
            "application/json"
                | "application/xml"
                | "application/rtf"
                | "message/rfc822"
                | "audio/x-mpegurl"
                | "application/vnd.apple.mpegurl"
        )
}

/// OOXML and ODF documents are zip containers; legacy Office files are OLE2.
#[must_use]
pub fn is_zip_container(mime: &str) -> bool {
    mime == "application/zip"
        || mime == "application/vnd.ms-excel.sheet.binary.macroenabled.12"
        || mime == "application/epub+zip"
        || mime.starts_with("application/vnd.openxmlformats-officedocument.")
        || mime.starts_with("application/vnd.oasis.opendocument.")
        || mime.starts_with("application/vnd.apple.")
}
