//! #4661 — Compressed-archive metadata parsers.

#[path = "file_metadata_gzip.rs"]
mod gzip;
#[path = "file_metadata_xz_zstd.rs"]
mod xz_zstd;
#[path = "file_metadata_containers.rs"]
mod containers;

pub(crate) use containers::{parse_bzip2, parse_cab, parse_cpio, parse_lz4};
pub(crate) use gzip::parse_gzip;
pub(crate) use xz_zstd::{parse_xz, parse_zstd};
