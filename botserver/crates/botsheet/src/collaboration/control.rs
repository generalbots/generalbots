//! Wire contract for per-user undo, stable anchors, structural row ops and
//! offline merge on the sheet collaboration socket (#3210, #3705).
//!
//! | client frame | effect | server reply |
//! |---|---|---|
//! | `undo` / `redo` | revert / re-apply the caller's latest operation | `undo_ack`, `undo_refused` |
//! | `anchor_create` / `anchor_list` / `anchor_shift` | comment anchors | `anchor_created`, `anchors` |
//! | `row_op` | insert/delete rows, shifting cells/formulas/anchors | `row_applied`, `refused`, `row_op` |
//! | `offline_replay` | buffered offline edits, with their Lamport claim | `offline_merged` |
//!
//! Every frame is validated here before it touches state; the actor is always
//! the verified socket identity. Replies are ordinary JSON objects addressed to
//! the requesting connection.

use serde::{Deserialize, Serialize};

use super::anchors::{AnchorStatus, Axis, GridPoint, StructuralOp};
use super::merge::CellKey;
use super::offline::ReplayOp;

/// Cell coordinates as they travel on the wire (0-based, like the grid).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireCell {
    #[serde(default)]
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
}

/// One replayed offline edit: a cell plus the client's Lamport claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEdit {
    #[serde(default)]
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    /// `None` clears the cell, exactly like an edit with empty content.
    #[serde(default)]
    pub value: Option<String>,
    /// Client claim computed by `collaboration::offline::reconcile`.
    #[serde(default)]
    pub clock: u64,
}

impl WireEdit {
    pub fn key(&self) -> CellKey {
        CellKey::new(self.worksheet_index, self.row, self.col)
    }

    pub fn replay_op(&self) -> ReplayOp {
        ReplayOp {
            cell: self.key(),
            value: self.value.clone(),
            clock: self.clock,
        }
    }
}

/// Inbound control frame. Parsed by [`parse_frame`] only, so an edit frame is
/// never mistaken for one of these.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "msg_type", rename_all = "snake_case")]
pub enum SheetCollabFrame {
    /// Revert the caller's latest operation.
    Undo {
        /// Optionally names the author to revert. Must be the caller; anything
        /// else is refused (authorization lives in the engine, not the UI).
        #[serde(default)]
        target: Option<String>,
    },
    /// Re-apply the caller's latest undone operation.
    Redo {
        #[serde(default)]
        target: Option<String>,
    },
    /// Bind a new stable anchor to a cell.
    AnchorCreate {
        #[serde(default)]
        worksheet_index: usize,
        row: u32,
        col: u32,
    },
    /// Current coordinates of every anchor of the document.
    AnchorList,
    /// A structural row/column insert or delete moved (or orphaned) anchors.
    AnchorShift {
        axis: Axis,
        op: StructuralOp,
        at: u32,
        #[serde(default)]
        count: Option<u32>,
        #[serde(default)]
        worksheet_index: usize,
    },
    /// Structural row insert/delete on a worksheet (#3705).
    RowOp {
        op: StructuralOp,
        at: u32,
        #[serde(default)]
        count: Option<u32>,
        #[serde(default)]
        worksheet_index: usize,
        #[serde(default, alias = "id")]
        control_id: Option<String>,
    },
    /// Buffered offline edits replayed after a reconnect.
    OfflineReplay {
        #[serde(default)]
        since: u64,
        #[serde(default)]
        ops: Vec<WireEdit>,
    },
}

impl SheetCollabFrame {
    /// The `msg_type` string of this frame.
    pub fn msg_type(&self) -> &'static str {
        match self {
            Self::Undo { .. } => "undo",
            Self::Redo { .. } => "redo",
            Self::AnchorCreate { .. } => "anchor_create",
            Self::AnchorList => "anchor_list",
            Self::AnchorShift { .. } => "anchor_shift",
            Self::RowOp { .. } => "row_op",
            Self::OfflineReplay { .. } => "offline_replay",
        }
    }
}

/// Largest accepted `offline_replay` batch. A reconnect replays one edit per
/// touched cell, so a cap well above any real paste keeps the frame bounded.
pub const MAX_REPLAY_OPS: usize = 4096;

/// Largest accepted cell text in a replayed edit, in bytes.
pub const MAX_REPLAY_VALUE_BYTES: usize = 32 * 1024;

/// Largest accepted structural shift, in rows/columns.
pub const MAX_SHIFT_COUNT: u32 = 1_048_576;

/// Typed refusal: the frame is answerable with a stable `code`, never with raw
/// parser text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlError {
    /// The frame carries the control `msg_type` but does not deserialize.
    Malformed(String),
    /// A row/column outside the grid.
    OutOfBounds { row: u32, col: u32 },
    /// More replayed edits than [`MAX_REPLAY_OPS`].
    TooManyOps { count: usize, max: usize },
    /// An `offline_replay` with no edits.
    EmptyBatch,
    /// A replayed cell value over [`MAX_REPLAY_VALUE_BYTES`].
    ValueTooLarge { bytes: usize, max: usize },
    /// A shift with `count: 0` or above [`MAX_SHIFT_COUNT`].
    InvalidCount { count: u32 },
    /// The frame asked to revert another author's operation.
    ForeignActor { requested: String },
    /// The sheet could not be loaded for this user.
    UnknownSheet,
    /// The caller's grant is view-only (or comment-only) for a writing frame.
    NotPermitted,
    /// The frame named a worksheet the workbook does not have.
    UnknownWorksheet { index: usize },
    /// Worksheet protection forbids this structural edit.
    Protected,
}

impl ControlError {
    /// Stable machine code for the reply (`code` field and client i18n key).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed_frame",
            Self::OutOfBounds { .. } => "out_of_bounds",
            Self::TooManyOps { .. } => "too_many_ops",
            Self::EmptyBatch => "empty_batch",
            Self::ValueTooLarge { .. } => "value_too_large",
            Self::InvalidCount { .. } => "invalid_count",
            Self::ForeignActor { .. } => "foreign_actor",
            Self::UnknownSheet => "unknown_sheet",
            Self::NotPermitted => "not_permitted",
            Self::UnknownWorksheet { .. } => "unknown_worksheet",
            Self::Protected => "worksheet_protected",
        }
    }

    /// Human-readable, safe to show (no parser internals beyond a reason).
    pub fn message(&self) -> String {
        match self {
            Self::Malformed(reason) => format!("malformed collaboration frame: {reason}"),
            Self::OutOfBounds { row, col } => {
                format!("cell {row},{col} is outside the sheet grid")
            }
            Self::TooManyOps { count, max } => {
                format!("offline replay carries {count} edits, at most {max} are accepted")
            }
            Self::EmptyBatch => "offline replay carries no edits".to_string(),
            Self::ValueTooLarge { bytes, max } => {
                format!("a replayed cell value is {bytes} bytes, at most {max} are accepted")
            }
            Self::InvalidCount { count } => format!("structural shift count {count} is invalid"),
            Self::ForeignActor { requested } => {
                format!("cannot undo an operation authored by {requested}")
            }
            Self::UnknownSheet => "the workbook is not available to this user".to_string(),
            Self::NotPermitted => {
                "the caller's grant does not allow editing this workbook".to_string()
            }
            Self::UnknownWorksheet { index } => format!("worksheet {index} does not exist"),
            Self::Protected => "worksheet protection forbids this edit".to_string(),
        }
    }
}

/// Outbound reply. One variant per frame, tagged with `msg_type` so the client
/// can dispatch on the same key it sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "msg_type", rename_all = "snake_case")]
pub enum SheetCollabReply {
    /// The step was planned and its writes committed by the transport.
    UndoAck {
        ok: bool,
        actor: String,
        /// Cells the transport committed, with the `seq` peers advance to.
        applied: Vec<WireCellValue>,
        /// Cells a peer had overwritten; they were left untouched.
        skipped: usize,
        /// Operations still undoable by this author.
        remaining: usize,
        version: u64,
    },
    /// Nothing was written.
    UndoRefused {
        ok: bool,
        actor: String,
        /// `empty`, `overwritten` or `foreign_actor`.
        reason: &'static str,
        /// The cell that blocked the step, when there is one.
        #[serde(skip_serializing_if = "Option::is_none")]
        cell: Option<WireCell>,
    },
    /// A row insert/delete committed; `version` is the shared seq of the group.
    RowApplied {
        ok: bool,
        control_id: Option<String>,
        op: StructuralOp,
        worksheet_index: usize,
        at: u32,
        count: u32,
        changed: usize,
        version: u64,
    },
    AnchorCreated {
        anchor_id: u64,
        worksheet_index: usize,
        row: u32,
        col: u32,
    },
    Anchors {
        anchors: Vec<WireAnchor>,
    },
    /// The batch was ranked and merged; `applied` is what the workbook holds.
    OfflineMerged {
        actor: String,
        applied: Vec<WireCellValue>,
        /// Local edits the client itself superseded (older edit to same cell).
        superseded: usize,
        /// Claims ranked below the current winner; the client takes the winner.
        lost: usize,
        version: u64,
    },
    /// The frame was rejected before touching state. Validation refusals
    /// carry the worksheet/address of the first failing cell and the last
    /// committed value so the writer can reconcile its optimistic UI.
    Refused {
        code: &'static str,
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        worksheet: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        worksheet_index: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        row: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        col: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        address: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        current_value: Option<String>,
    },
}

/// A cell write the transport committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WireCellValue {
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Raw formula text when the restored/committed cell is a formula (#3705).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// Cached evaluated display text paired with `formula` (#3705).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_value: Option<String>,
    pub seq: u64,
}

impl WireCellValue {
    pub fn of(cell: CellKey, value: Option<String>, seq: u64) -> Self {
        Self {
            worksheet_index: cell.worksheet,
            row: cell.row,
            col: cell.col,
            value,
            formula: None,
            display_value: None,
            seq,
        }
    }

    pub fn with_evaluated(
        mut self,
        formula: Option<String>,
        display_value: Option<String>,
    ) -> Self {
        self.formula = formula;
        self.display_value = display_value;
        self
    }
}

/// A stable anchor as the client needs to render it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WireAnchor {
    pub anchor_id: u64,
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    /// `live` or `orphaned` (its cell was deleted).
    pub status: &'static str,
}

impl WireAnchor {
    pub fn of(id: u64, point: GridPoint, status: AnchorStatus) -> Self {
        Self {
            anchor_id: id,
            worksheet_index: point.worksheet,
            row: point.row,
            col: point.col,
            status: status.as_str(),
        }
    }
}

/// `msg_type` values this module owns.
pub const CONTROL_TYPES: [&str; 7] = [
    "undo",
    "redo",
    "anchor_create",
    "anchor_list",
    "anchor_shift",
    "row_op",
    "offline_replay",
];

pub fn is_control_type(msg_type: &str) -> bool {
    CONTROL_TYPES.contains(&msg_type)
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    msg_type: String,
}

/// Parses one inbound text frame.
///
/// `None` means "not a control frame, handle it as a normal collaboration
/// message". `Some(Err(..))` means "this *is* a control frame but it is
/// invalid", which the caller answers with a typed refusal instead of dropping
/// the frame silently.
pub fn parse_frame(text: &str) -> Option<Result<SheetCollabFrame, ControlError>> {
    let probe: Probe = serde_json::from_str(text).ok()?;
    if !is_control_type(&probe.msg_type) {
        return None;
    }
    Some(
        serde_json::from_str::<SheetCollabFrame>(text)
            .map_err(|error| ControlError::Malformed(error.to_string())),
    )
}

/// Validates a frame against the grid limits and batch caps.
pub fn validate(frame: &SheetCollabFrame) -> Result<(), ControlError> {
    let (max_rows, max_cols) = (
        crate::handlers::cell_ops::MAX_ROWS,
        crate::handlers::cell_ops::MAX_COLS,
    );
    match frame {
        SheetCollabFrame::Undo { .. }
        | SheetCollabFrame::Redo { .. }
        | SheetCollabFrame::AnchorList => Ok(()),
        SheetCollabFrame::AnchorCreate { row, col, .. } => {
            in_bounds(*row, *col, max_rows, max_cols)
        }
        SheetCollabFrame::AnchorShift {
            axis, at, count, ..
        } => validate_shift(*at, *count, match axis {
            Axis::Row => max_rows,
            Axis::Column => max_cols,
        }),
        SheetCollabFrame::RowOp { at, count, .. } => {
            validate_shift(*at, *count, max_rows)
        }
        SheetCollabFrame::OfflineReplay { ops, .. } => {
            if ops.is_empty() {
                return Err(ControlError::EmptyBatch);
            }
            if ops.len() > MAX_REPLAY_OPS {
                return Err(ControlError::TooManyOps {
                    count: ops.len(),
                    max: MAX_REPLAY_OPS,
                });
            }
            for op in ops {
                in_bounds(op.row, op.col, max_rows, max_cols)?;
                if let Some(value) = &op.value {
                    if value.len() > MAX_REPLAY_VALUE_BYTES {
                        return Err(ControlError::ValueTooLarge {
                            bytes: value.len(),
                            max: MAX_REPLAY_VALUE_BYTES,
                        });
                    }
                }
            }
            Ok(())
        }
    }
}

fn validate_shift(at: u32, count: Option<u32>, limit: u32) -> Result<(), ControlError> {
    let count = count.unwrap_or(1);
    if count == 0 || count > MAX_SHIFT_COUNT {
        return Err(ControlError::InvalidCount { count });
    }
    if at > limit {
        return Err(ControlError::OutOfBounds { row: at, col: 0 });
    }
    Ok(())
}

fn in_bounds(row: u32, col: u32, max_rows: u32, max_cols: u32) -> Result<(), ControlError> {
    if row >= max_rows || col >= max_cols {
        return Err(ControlError::OutOfBounds { row, col });
    }
    Ok(())
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
