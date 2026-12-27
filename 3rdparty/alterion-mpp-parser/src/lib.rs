//! A reader and writer for Microsoft Project's `.mpp` files.
//!
//! The outer container is an OLE Compound File, which is documented and handled
//! by the `cfb` crate. Everything inside it is Microsoft's own layout, worked
//! out from the bytes on disk: a set of parallel streams per table, described
//! in [`blocks`].
//!
//! Only MPP14 (Project 2010 and later) is read. Earlier generations are
//! recognised and reported by name, so the caller can tell the user what to do
//! rather than failing vaguely. Writing produces MPP14 too; see [`write`] for
//! what it covers.
//!
//! ```no_run
//! let plan = alterion_mpp_parser::read("plan.mpp")?;
//! for task in plan.ordered_tasks() {
//!     println!("{:?}", task.name);
//! }
//! alterion_mpp_parser::write(&plan, "copy.mpp")?;
//! # Ok::<(), alterion_mpp_parser::MppError>(())
//! ```

pub mod blocks;
mod calendar_data;
pub mod container;
mod layout;
pub mod model;
pub mod reader;
mod rtf;
mod writer;

pub use container::Generation;
pub use model::{
    Accrual, Baseline, Booking, Calendar, CalendarDay, CalendarException, Constraint,
    CustomField, CustomKind, CustomValue, Hyperlink, LinkKind, Plan, Predecessor, Properties,
    Resource, Shift, Task, WorkWeek, BASELINE_COUNT,
};

use std::io::{Read, Seek};
use std::path::Path;

#[derive(Debug)]
pub enum MppError {
    Io(std::io::Error),
    /// Not an OLE compound file at all.
    NotCompound(String),
    /// A Project file, but of a generation this reader does not cover.
    UnsupportedGeneration { found: String },
    /// The file needs a password to be read.
    PasswordProtected,
    /// A stream the reader expected is not there.
    MissingStream(String),
    /// The container is intact but its contents do not add up.
    Malformed(String),
}

impl std::fmt::Display for MppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MppError::Io(e) => write!(f, "{e}"),
            MppError::NotCompound(detail) => {
                write!(f, "This is not a Microsoft Project file ({detail}).")
            }
            MppError::UnsupportedGeneration { found } => write!(
                f,
                "This file is {found}. Only Project 2010 and later can be read directly. \
                 Open it in Project and use File, Save As, XML Format (*.xml) instead."
            ),
            MppError::PasswordProtected => write!(
                f,
                "This plan is password protected, so its contents cannot be read."
            ),
            MppError::MissingStream(name) => {
                write!(f, "The file is missing the {name} section.")
            }
            MppError::Malformed(detail) => write!(f, "The file could not be read: {detail}"),
        }
    }
}

impl std::error::Error for MppError {}

impl From<std::io::Error> for MppError {
    fn from(e: std::io::Error) -> Self {
        MppError::Io(e)
    }
}

/// Read a plan from a path.
pub fn read(path: impl AsRef<Path>) -> Result<Plan, MppError> {
    let file = std::fs::File::open(path)?;
    read_from(file)
}

/// Read a plan from anything seekable, which is what the container needs.
pub fn read_from<F: Read + Seek>(source: F) -> Result<Plan, MppError> {
    let mut container = container::Container::open(source)?;
    reader::read_plan(&mut container)
}

/// Read a plan already in memory.
pub fn read_bytes(bytes: &[u8]) -> Result<Plan, MppError> {
    read_from(std::io::Cursor::new(bytes.to_vec()))
}

fn custom_field_for_index(index: u16, task_table: bool) -> Option<CustomField> {
    for kind in CustomKind::ALL {
        for number in 1..=kind.count() {
            let field = CustomField { kind, number };
            let slot = if task_table {
                crate::layout::custom::task(field)
            } else {
                crate::layout::custom::resource(field)
            };
            if slot == Some(index) {
                return Some(field);
            }
        }
    }
    None
}

/// Resolve a Microsoft Project task custom-field id (`PjField`, for example
/// `188743731` for Text1) to its model field. Used to carry preserved MSPDI
/// `ExtendedAttribute` values into a native candidate.
pub fn task_custom_field_from_field_id(field_id: u32) -> Option<CustomField> {
    let index = u16::try_from(field_id.checked_sub(0x0B40_0000)?).ok()?;
    custom_field_for_index(index, true)
}

/// Resolve a Microsoft Project resource custom-field id to its model field.
pub fn resource_custom_field_from_field_id(field_id: u32) -> Option<CustomField> {
    let index = u16::try_from(field_id.checked_sub(0x0C40_0000)?).ok()?;
    custom_field_for_index(index, false)
}

/// Write a plan to a path as an MPP14 file.
///
/// The file has the storages, streams, record widths, field offsets and field
/// maps of a file written by Project 2016, filled with what [`Plan`] carries:
/// project properties, calendars, tasks, links, resources and assignments,
/// with their work, costs, rates, baselines and spare fields. Views and other
/// display settings are not written, nor are hyperlinks, whose layout is only
/// known well enough to read, nor anything the model does not hold. The whole file is built before anything is written,
/// so a plan that cannot be stored leaves no partial file behind.
pub fn write(plan: &Plan, path: impl AsRef<Path>) -> Result<(), MppError> {
    let bytes = to_bytes(plan)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Build an MPP14 file in memory. See [`write`].
pub fn to_bytes(plan: &Plan) -> Result<Vec<u8>, MppError> {
    writer::to_bytes(plan)
}
