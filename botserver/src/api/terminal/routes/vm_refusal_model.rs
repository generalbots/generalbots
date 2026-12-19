//! Pure Terminal refusal classification shared with offline regressions (#4473).
//!
//! Maps a reconciled VM lifecycle status to a distinct refusal category.
//! Kept dependency-free so botcheck can include it directly and verify that
//! missing, stopped, failed and unavailable instances stay distinguishable.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalRefusalKind {
    None,
    Stopped,
    Missing,
    Failed,
    Unavailable,
    NotRunning,
    Other,
}

pub fn terminal_refusal_kind(status: &str) -> TerminalRefusalKind {
    match status {
        "running" => TerminalRefusalKind::None,
        "stopped" => TerminalRefusalKind::Stopped,
        "missing" => TerminalRefusalKind::Missing,
        "failed" => TerminalRefusalKind::Failed,
        "unavailable" => TerminalRefusalKind::Unavailable,
        "created" => TerminalRefusalKind::NotRunning,
        _ => TerminalRefusalKind::Other,
    }
}
