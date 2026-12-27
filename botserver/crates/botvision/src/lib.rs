//! Computer vision for the platform (#3091 adds document layout parsing):
//! image analysis history, and the layout pipeline that turns a scan, a photo
//! or a born-digital PDF into blocks, tables, formulas, reading order and
//! bounding boxes, exported as markdown, structured JSON and searchable text.
//!
//! The knowledge-base ingestion path calls [`layout::parse_document`] directly;
//! the HTTP surface is the same pipeline behind a job queue.

pub mod db;
pub mod evidence;
pub mod handlers;
pub mod layout;
pub mod layout_handlers;
pub mod models;
pub mod queue;
pub mod routes;
pub mod sample;
pub mod storage;

pub use evidence::{decode_data_url, inspect, ImageEvidence, MAX_IMAGE_BYTES};
pub use layout::{
    parse_document, Block, BlockKind, BoundingBox, DocumentLayout, LayoutError, LayoutOcrEngine,
    LayoutSource, PageLayout, PageStatus, ParseOptions, ReviewWord, SourceKind, TableCell,
};
pub use queue::{JobStatus, LayoutJob, LayoutQueue};
pub use routes::configure;
