# Drive format metadata and previews

Drive uses the browser-side format registry `gb.drive.format-registry.v1`
(version **1.0.0**, 128 catalog entries). Its definitions are in
`botui/ui/suite/drive/format_registry.v1.json`. A registry entry describes
format identity, category, extensions, MIME hints, signatures/sniffing rules,
metadata fields and the selected renderer. Available fields depend on the bytes in each file.

## How availability is reported

Opening a file shows its format badge/category, a metadata card, and an explicit
status. Download and Open actions remain available where the caller provides a
file path/blob and access permits. Detection uses signatures and content
sniffing before extension-only fallback. Extensions and declared MIME are not
trusted as proof. A mismatch is shown as a warning. Unknown formats receive
generic file facts and a “not catalogued” status.

The same registry and bounds drive the browser extractor and the server
`GET/POST /api/files/metadata` contract. The endpoint reads bounded bytes from
the requested Drive object and returns the same `status`/`status_code`,
`format`, `detection`, `file`, `facts`, `warnings` and `limits` fields. The
browser may use its locally extracted card or refresh the server metadata panel.
SHA-256, created/modified time and ETag are shown when computed or supplied.
No metadata extraction or preview runs an external program.

### Registry renderer classes

| Registry renderer | What Drive currently does |
| --- | --- |
| `image` | Browser image preview for PNG, JPEG, GIF, WebP, BMP, SVG, ICO and AVIF. Dimensions and selected header facts where recognized. TIFF, HEIC/HEIF, PSD and camera RAW formats are metadata-only. |
| `pdf` | Browser PDF preview. Limited PDF header/object scanning may report title, author, page count and encryption. These facts are not a full document parser. |
| `video` / `audio` | Native browser media element for the listed media types. Codec, duration and other facts depend on format headers and browser support. |
| `text` / `rich-text` | Bounded text display. CSV and JSON have richer renderers, Markdown is rendered, and code/config/log text is displayed as text. This is not execution or semantic validation of source/config files. |
| `office` | Office preview path for DOCX, XLS/XLSX/ODS and PPTX. Rendering depends on the Office preview service/library being available. Legacy DOC/PPT, ODT/ODP and Apple Pages/Numbers/Key are metadata-only. |
| `archive-list` | ZIP central-directory listing plus server-backed listing for TAR, AR-family, CPIO, compressed single streams and compressed TARs. EPUB, JAR, WAR and APK use ZIP-like entry listing. The listing displays entry names and sizes. Entry actions may include preview, download and guarded extraction. |
| `archive-metadata` | Metadata card only. This renderer does not provide archive entry listing or extraction (used by formats such as 7z, RAR, CAB and RPM that do not have a bounded reader). |
| `metadata` | Metadata card only. No full-content renderer. |

## Archive support

“Metadata” and “listing” are distinct. The following table reflects the current
registry and extractor. Declared fields are possible facts, and `—` means that
the current extractor does not parse that fact for the format.

| Formats | Current availability | Current limits and gaps |
| --- | --- | --- |
| ZIP | Entry listing. Count, compressed/uncompressed sizes, ratio, encryption, bounded names and timestamps where present | Central-directory parsing only. No decompression for listing. Multi-volume/unsupported ZIP64 cases can be reported as unsupported/corrupt. |
| TAR | Entry listing and bounded entry facts | Scan is bounded. No decompression. |
| AR, DEB | Entry listing and entry sizes/names where parseable | No package installation or execution. |
| JAR, WAR, APK, EPUB | ZIP-like entry listing and archive facts | Contents are not rendered as a document or application. |
| GZ, TGZ | Server-backed listing and extraction (single derived entry or TAR entries); GZIP header facts and bounded DEFLATE/TAR metadata inspection up to 4 MiB for `.tar.gz` entry count/names/sizes/timestamps | Bounded decode capped by ratio/entry/total budgets; TAR traversal/symlink entries refused; streams beyond the metadata window report truncated/corrupt without full extraction. |
| BZ2, TBZ2 | Server-backed listing and extraction (single derived entry or TAR entries); header validation, compression level, block size and compressed size | Bounded bzip2 decode and TAR path safety; metadata does not decompress streams, so uncompressed size/entry count stay unavailable on the metadata card. |
| XZ, TXZ | Server-backed listing and extraction (single derived entry or TAR entries); footer/index exposes block count, total uncompressed size, ratio and integrity check (`CRC32`, `CRC64`, `SHA-256`) | Bounded XZ decode with decoder-memory cap and TAR path safety; metadata does not decompress blocks, so TAR entry names remain unavailable. |
| ZST, TZST/TAR.ZST | Server-backed listing and extraction (single derived entry or TAR entries); frame header exposes frame count, declared content size when present, ratio, checksum indicator/dictionary id | Bounded zstd decode with window-log cap and TAR path safety; frames without declared content size leave size null. |
| LZ4, TAR.LZ4 | Server-backed listing and extraction (single derived entry or TAR entries); frame header exposes declared content size when present, block max size, checksum indicator and ratio | Bounded LZ4 frame decode and TAR path safety; missing content size leaves metadata size null. |
| 7Z | Bounded 7z header metadata (entry count, uncompressed/compressed sizes, ratio, encryption, bounded names/timestamps/top-level names, encoded headers via bounded raw LZMA1 metadata decoder); extraction returns typed `encrypted_archive`/`unsupported_format` | Entry payloads never decompressed; AES-encrypted headers report `metadata-encrypted` and stop; no general 7z extraction. |
| RAR/RAR5 | RAR4/RAR5 header walk metadata (entry count, packed/unpacked sizes, ratio, encrypted headers/entries, bounded names/timestamps/top-level names); extraction returns typed `encrypted_archive`/`unsupported_format` | Never extracts entries; multi-volume sets report `multi_volume_archive`; broken/truncated headers return typed partial/corrupt statuses. |
| CAB, CPIO, RPM | CPIO has server-backed bounded path-safe listing/extraction and header-walk metadata (entry names/sizes); CAB exposes version/folder/file counts; RPM exposes header version/facts | No extraction/installation for CAB/RPM (typed `unsupported_format`); CAB file names and RPM payload contents not enumerated. || ISO | Disk-image identity and limited volume facts when found | Not an archive listing. No mount or extraction. |
| DMG | Disk-image/footer facts when available | No mount or content listing. |

The server archive workflow provides guarded listing/extraction for the supported
formats above, including compressed single streams and compressed TARs. It does
not make every registry archive renderer listable: 7z/RAR and CAB/ISO/RPM keep
explicit typed reasons. Encrypted, truncated, corrupt and unsupported cases may
return explicit status/reason codes and partial facts. Metadata failure does not
imply the file is safe or valid.

## Catalogued formats

Extensions below are registry aliases. Full preview labels refer to the
renderer paths above. Metadata-only entries still receive the format card.

| Family | Catalogued formats (extensions) | Full-content preview class |
| --- | --- | --- |
| Archives / packages | ZIP (`zip`), TAR (`tar`), AR (`ar`), DEB (`deb`), JAR (`jar`), WAR (`war`), EPUB (`epub`), APK (`apk`), GZ/TGZ, BZ2/TBZ2, XZ/TXZ, ZST/TAR.ZST, LZ4/TAR.LZ4, CPIO. Metadata-only: 7Z, RAR, CAB, ISO, RPM | Entry listing for listed formats; compressed streams/TARs use server-backed listing/extraction. EPUB/APK listing does not render contents. |
| Documents | DOC, DOCX, ODT, RTF, PDF, EPUB, Pages | PDF, RTF, EPUB listing, DOCX Office path. DOC/ODT/Pages metadata only |
| Spreadsheets | XLS, XLSX, ODS, CSV, TSV, Numbers | XLS/XLSX/ODS Office path. CSV/TSV text/table. Numbers metadata only |
| Presentations | PPT, PPTX, ODP, Key | PPTX Office path. PPT/ODP/Key metadata only |
| Images | PNG, JPG/JPEG/JPE, GIF, WebP, BMP, TIFF/TIF, SVG, ICO, AVIF, HEIC/HEIF, PSD, CR2, NEF, ARW, DNG, RAW, JP2 | PNG/JPEG/GIF/WebP/BMP/SVG/ICO/AVIF. Others metadata only |
| Audio / playlists | MP3, WAV, FLAC, AAC, OGG/OGA, M4A, OPUS, M3U, M3U8 | MP3/WAV/FLAC/OGG/M4A/OPUS audio. Playlists text. AAC metadata only |
| Video | MP4, M4V, MOV, WebM, MKV, AVI, OGV, WMV, FLV, TS/M2TS/MTS | MP4/M4V/MOV/WebM/OGV. MKV/AVI/WMV/FLV/TS metadata only |
| Code / data / config | JSON, XML, YAML/YML, TOML, INI, CFG, CONF, HTML/HTM, CSS, JS/MJS/CJS, TS/TSX, JSX, PY, RS, GO, JAVA, C/H, CPP/HPP/CC/CXX, CS, PHP, RB, SH/BASH, BAT, PS1, SQL, LOG/OUT/ERR, ENV | Bounded text. JSON validity check. XML/HTML/SVG use a shallow structural check. No code execution. |
| Database | SQLite/DB | Metadata may include page size, encoding, page count/version where header permits. No table enumeration or query execution. |
| Fonts | TTF, OTF, WOFF, WOFF2 | Metadata only. Family/style values may remain unavailable, while table count/version may be read. |
| Executables / installers / disk images | EXE, DLL, SO, DYLIB, MSI, APK, DMG, BIN, ELF, DEX, ISO | Metadata only, except APK entry listing. No execution, install, mount or signature verification. |
| Email / calendar / contacts | EML, MSG, ICS/ICAL, VCF | EML/ICS/VCF bounded text. MSG metadata only. Header fields may be absent. |
| 3D / CAD | STL, OBJ, GLB, GLTF, FBX, STEP/STP, DWG | OBJ/GLTF/STEP text. Other formats metadata only. No 3D scene renderer. |

## Metadata fields and bounds

Drive displays available facts such as file size, detected format and MIME type,
detection method and a supplied SHA-256 digest. Depending on the file, it may
also show media dimensions, archive sizes, document counts, encoding, line counts,
font table information or architecture. Missing values can be `null`.

Registry limits include an 8 MiB metadata input, 2,000 archive entries, 100
top-level names, 1 MiB text-fact input and 16 MiB TAR scan. Text preview itself
is capped separately at 400,000 characters. These caps bound parsing. They do
not make all formats fully parseable. The current font extractor does not
populate family/style, the SQLite extractor does not enumerate tables, and
binary “signed” is a header/certificate-presence hint. Drive does not verify the signature. Image facts do not expose EXIF GPS coordinates.

## Status and handling

| Status | Meaning |
| --- | --- |
| `ok` | Recognized and extraction completed for the facts available to that format. It does not certify the whole file. |
| `partial` | Extension-only detection or bounded/partial metadata. |
| `encrypted` | An encrypted container/document or archive entry was detected. Content may be unavailable. |
| `truncated` / `corrupt` | Parser found incomplete or malformed content. Facts may be partial. |
| `empty` | No content bytes were available. |
| `not_catalogued` | No registry format matched. Generic file facts remain. |
| `failed` | Metadata extraction failed. Generic facts and retry/download handling are used where available. |

These statuses are not malware or authenticity verdicts. Preview success is
also subject to browser codec support, Office preview availability, permissions,
and the file bytes actually being delivered.
