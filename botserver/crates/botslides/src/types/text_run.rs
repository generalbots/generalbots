//! Explicit run addressing carried by the editor model (#4694 S02).

use serde::{Deserialize, Serialize};

/// Selects one plain `<a:r>` run inside one modelled paragraph. `paragraph`
/// indexes the shape's non-empty model paragraphs and `run` indexes the
/// paragraph's `<a:r>` runs. The patch still verifies the changed span lies in
/// that run and refuses out-of-range or mismatched selections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRunSelection {
    pub paragraph: usize,
    pub run: usize,
}
