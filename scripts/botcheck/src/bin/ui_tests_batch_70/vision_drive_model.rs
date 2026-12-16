//! Facade for the Rust port of the Vision -> Drive format and session modules.

pub use super::vision_drive_bytes::{base64_decode, bytes_to_base64, checksum, utf8_hex};
pub use super::vision_drive_core::{
    open_saved, save, FakeTransport, Opened, Receipt, SaveError, Session, WriteSnapshot,
};
pub use super::vision_drive_format::{
    exists_in, file_name_of, folder_of, formats_for, join_path, markdown_of, normalize_newlines,
    reviewed_text, safe_base, serialize, source_name, text_of, unique_file_name, with_extension,
    Output, Record,
};
