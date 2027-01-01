//! #4661 — Compressed-archive metadata parsers.

#[path = "file_metadata_gzip.rs"]
mod gzip;
#[path = "file_metadata_xz_zstd.rs"]
mod xz_zstd;
#[path = "file_metadata_containers.rs"]
mod containers;

pub(super) use containers::{parse_bzip2, parse_cab, parse_cpio, parse_lz4};
pub(super) use gzip::parse_gzip;
pub(super) use xz_zstd::{parse_xz, parse_zstd};
