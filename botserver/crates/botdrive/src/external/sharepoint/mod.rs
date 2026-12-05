//! SharePoint lists and libraries as an explicit, one-way transfer surface
//! (#3144).
//!
//! SharePoint is not only files. A customer may keep contacts, assets or
//! requests in a **list** and documents in a **library**, and the Integrations
//! window must browse both, read rows with their typed columns, and move a CSV
//! between a General Bots bucket and a list — once, on purpose.
//!
//! Split by responsibility:
//!
//! * [`types`] — sites, libraries, lists, columns, rows and mapping errors;
//! * [`graph`] — pure URL builders and parsers;
//! * [`request`] — the paged GETs and the two writes, with bounded backoff;
//! * [`columns`] — mapping validation, typed cell conversion and the row
//!   fingerprint that makes a re-import idempotent;
//! * [`csv_io`] — capped, deterministic CSV in and out;
//! * [`job`] — the small pieces both transfer runners share.
//!
//! Tokens come from the branch's `sharepoint` connection ([`super::access`]),
//! never from the request. A missing grant, an expired consent and a read-only
//! connection answer `not_connected`, `reconnect_required` and
//! `missing_write_scope` — the same codes as OneDrive and Google Drive, because
//! the Integrations window and the transfer poll are one contract.

pub mod columns;
pub mod csv_io;
pub mod graph;
pub mod job;
pub mod parse;
pub mod request;
pub mod types;

/// The provider slug used by the connection row, the job row and the ledger.
pub const PROVIDER: &str = "sharepoint";

pub use columns::{
    auto_mapping, build_fields, errors_json, row_fingerprint, validate_mapping, validate_selection,
};
pub use csv_io::{CsvError, CsvTable};
pub use graph::{
    build_columns_url, build_create_item_url, build_item_fields_url, build_items_url,
    build_libraries_url, build_library_url, build_lists_url, build_sites_url, next_page_token,
    page_limit, safe_id, safe_page_token, DEFAULT_PAGE_SIZE, MAX_COLUMNS, MAX_PAGE_SIZE,
};
pub use parse::{
    column_kind, parse_columns, parse_libraries, parse_library_items, parse_lists, parse_rows,
    parse_sites,
};
pub use request::{
    create_row, fetch_columns, fetch_libraries, fetch_library_items, fetch_lists, fetch_rows,
    fetch_sites, retry_delay, update_row_fields, MAX_ATTEMPTS, MAX_BACKOFF_SECS,
};
pub use types::{
    ColumnInfo, ColumnKind, ColumnMapping, GraphPage, Library, LibraryItem, ListInfo, ListRow,
    MappingError, MappingReason, PageQuery, Site,
};

#[cfg(test)]
#[path = "graph_tests.rs"]
mod graph_tests;

#[cfg(test)]
#[path = "columns_tests.rs"]
mod column_tests;

#[cfg(test)]
#[path = "csv_tests.rs"]
mod csv_tests;

#[cfg(test)]
#[path = "../sharepoint_transfer_tests.rs"]
mod transfer_tests;
