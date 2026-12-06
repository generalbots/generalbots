/// A conversation "turn" is stored as two `message_history` rows (the user
/// message and the answer), which is the unit both `history-limit` and the
/// `offset` of the "show more" control are expressed in.
const ROWS_PER_TURN: i64 = 2;

/// `history-limit` default, unchanged from the pre-#3280 code.
const DEFAULT_TURNS: i64 = 50;

/// SQL window for one bounded history request.
///
/// Rows are read newest-first with `LIMIT rows OFFSET skip_rows` and reversed
/// by the caller, so a history request touches exactly the page the UI shows
/// instead of transferring the whole conversation and slicing it in Rust.
/// The window is anchored at the end of the conversation: `skip_rows = 0` is
/// the most recent page, and page *n* starts where page *n-1* ended, so pages
/// tile the conversation without duplicates or gaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryPage {
    pub rows: i64,
    pub skip_rows: i64,
}

impl HistoryPage {
    /// The page a request for `limit` turns, skipping `offset` most-recent
    /// turns, asks the database for. Negative or absurd values are clamped:
    /// `LIMIT 0` returns an empty page, and the multiplication saturates
    /// instead of overflowing.
    pub fn new(limit_turns: Option<i64>, offset_turns: Option<i64>) -> Self {
        let turns = limit_turns.unwrap_or(DEFAULT_TURNS).max(0);
        let skipped = offset_turns.unwrap_or(0).max(0);
        Self {
            rows: turns.saturating_mul(ROWS_PER_TURN),
            skip_rows: skipped.saturating_mul(ROWS_PER_TURN),
        }
    }
}
