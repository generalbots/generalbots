use std::collections::{BTreeMap, BTreeSet};

use super::{check_positive_finite, ViewportError, MAX_AXIS_OVERRIDES};

#[derive(Debug, Clone, PartialEq)]
pub struct AxisSpec {
    pub count: u32,
    pub default_size_css_px: f64,
    pub overrides_css_px: BTreeMap<u32, f64>,
    pub hidden: BTreeSet<u32>,
}

impl AxisSpec {
    pub fn validate(&self) -> Result<(), ViewportError> {
        if self.count == 0 {
            return Err(ViewportError::InvalidDimensions("axis count"));
        }
        check_positive_finite(self.default_size_css_px, "axis default size")?;
        if self.overrides_css_px.len() > MAX_AXIS_OVERRIDES || self.hidden.len() > MAX_AXIS_OVERRIDES {
            return Err(ViewportError::TooManyOverrides);
        }
        for (index, size) in &self.overrides_css_px {
            if *index >= self.count {
                return Err(ViewportError::UnknownCoordinate { row: *index, col: *index });
            }
            check_positive_finite(*size, "axis override")?;
        }
        for index in &self.hidden {
            if *index >= self.count {
                return Err(ViewportError::UnknownCoordinate { row: *index, col: *index });
            }
        }
        Ok(())
    }

    pub fn is_hidden(&self, index: u32) -> bool {
        self.hidden.contains(&index)
    }

    pub fn size(&self, index: u32) -> f64 {
        self.overrides_css_px
            .get(&index)
            .copied()
            .unwrap_or(self.default_size_css_px)
    }

    /// Unzoomed offset of the axis cell `index`, skipping hidden cells.
    pub fn offset_before(&self, index: u32) -> f64 {
        let bounded = index.min(self.count);
        let mut offset = self.default_size_css_px * f64::from(bounded);
        for (override_index, size) in self.overrides_css_px.range(..bounded) {
            if !self.hidden.contains(override_index) {
                offset += *size - self.default_size_css_px;
            }
        }
        for hidden_index in self.hidden.range(..bounded) {
            if !self.overrides_css_px.contains_key(hidden_index) {
                offset -= self.default_size_css_px;
            }
        }
        offset
    }

    /// First visible cell whose top is at or after swapping to `offset`.
    pub fn index_at_offset(&self, offset: f64) -> u32 {
        if !offset.is_finite() || offset <= 0.0 {
            return self.first_visible_from(0);
        }
        let mut low = 0u32;
        let mut high = self.count;
        while low < high {
            let mid = low + (high - low) / 2;
            if self.offset_before(mid + 1) <= offset {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        self.first_visible_from(low.min(self.count.saturating_sub(1)))
    }

    pub fn first_visible_from(&self, index: u32) -> u32 {
        let mut cursor = index.min(self.count);
        while cursor < self.count && self.is_hidden(cursor) {
            cursor += 1;
        }
        cursor.min(self.count.saturating_sub(1))
    }

    pub fn prev_visible(&self, index: u32, floor: u32) -> Option<u32> {
        if index <= floor {
            return None;
        }
        let mut cursor = index - 1;
        loop {
            if !self.is_hidden(cursor) {
                return Some(cursor);
            }
            if cursor <= floor {
                return None;
            }
            cursor -= 1;
        }
    }
}
