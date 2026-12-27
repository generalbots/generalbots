//! Checked MS-XLSB BrtRowHdr and BrtColInfo decoding shared by server and WASM.
//! The caller owns the sheet identity and one expansion budget per worksheet.

pub const ROW_HEADER: u16 = 0x0000;
pub const COLUMN_INFO: u16 = 0x003c;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    Truncated,
    InvalidRecord,
    ReversedSpan,
    OutOfBounds,
    OverLimit,
}

/// Zero-based inclusive span. Size uses whole points (rows) or character
/// widths (columns), matching the legacy workbook model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dimension {
    pub first: u32,
    pub last: u32,
    pub size: Option<u32>,
    pub hidden: bool,
}

fn word(bytes: &[u8], offset: usize) -> Result<u32, LayoutError> {
    let field = bytes
        .get(offset..offset + 4)
        .ok_or(LayoutError::Truncated)?;
    Ok(u32::from_le_bytes(
        field.try_into().map_err(|_| LayoutError::Truncated)?,
    ))
}

/// Validate the complete record before charging any budget or expanding a span.
/// Overlapping column ranges are charged again to bound work as well as space.
pub fn decode_xlsb_layout(
    kind: u16,
    bytes: &[u8],
    max_rows: u64,
    remaining: &mut usize,
) -> Result<Dimension, LayoutError> {
    let first = word(bytes, 0)?;
    let dimension = match kind {
        ROW_HEADER => {
            let spans = word(bytes, 13)?;
            if spans > 16 {
                return Err(LayoutError::InvalidRecord);
            }
            if bytes.len() < 17 + spans as usize * 8 {
                return Err(LayoutError::Truncated);
            }
            if first >= 1_048_576 || u64::from(first) >= max_rows {
                return Err(LayoutError::OutOfBounds);
            }
            let flags = bytes[11];
            let height = u16::from_le_bytes([bytes[8], bytes[9]]);
            // fUnsynced is independent of fDyZero. A hidden row can still
            // have a custom size to restore when it is made visible.
            Dimension {
                first,
                last: first,
                size: (flags & 0x20 != 0).then_some(u32::from(height) / 20),
                hidden: flags & 0x10 != 0,
            }
        }
        COLUMN_INFO => {
            if bytes.len() < 18 {
                return Err(LayoutError::Truncated);
            }
            let last = word(bytes, 4)?;
            let width = word(bytes, 8)?;
            if first > last {
                return Err(LayoutError::ReversedSpan);
            }
            if last >= 16_384 || width > 255 * 256 {
                return Err(LayoutError::OutOfBounds);
            }
            let flags = bytes[16];
            Dimension {
                first,
                last,
                size: (flags & 2 != 0).then_some(width / 256),
                hidden: flags & 1 != 0,
            }
        }
        _ => return Err(LayoutError::InvalidRecord),
    };
    let count = (dimension.last - first + 1) as usize;
    *remaining = remaining.checked_sub(count).ok_or(LayoutError::OverLimit)?;
    Ok(dimension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_zero_and_hidden_are_independent() {
        let mut bytes = [0; 17];
        let mut budget = 4;
        for (flags, size, hidden) in [
            (0, None, false),
            (16, None, true),
            (32, Some(0), false),
            (48, Some(0), true),
        ] {
            bytes[11] = flags;
            let result = decode_xlsb_layout(ROW_HEADER, &bytes, 1, &mut budget);
            assert_eq!(
                result,
                Ok(Dimension {
                    first: 0,
                    last: 0,
                    size,
                    hidden
                })
            );
        }
        bytes[13] = 1;
        assert_eq!(
            decode_xlsb_layout(ROW_HEADER, &bytes, 1, &mut budget),
            Err(LayoutError::Truncated)
        );
    }

    #[test]
    fn invalid_spans_never_consume_budget() {
        let mut bytes = [0; 18];
        let mut budget = 2;
        bytes[0] = 1;
        for (last, error) in [
            (0u32, LayoutError::ReversedSpan),
            (u32::MAX, LayoutError::OutOfBounds),
            (3, LayoutError::OverLimit),
        ] {
            bytes[4..8].copy_from_slice(&last.to_le_bytes());
            assert_eq!(
                decode_xlsb_layout(COLUMN_INFO, &bytes, 1, &mut budget),
                Err(error)
            );
        }
        assert_eq!(budget, 2);
        bytes[4..8].copy_from_slice(&2u32.to_le_bytes());
        assert!(decode_xlsb_layout(COLUMN_INFO, &bytes, 1, &mut budget).is_ok());
        assert_eq!(
            decode_xlsb_layout(COLUMN_INFO, &bytes, 1, &mut budget),
            Err(LayoutError::OverLimit)
        );
    }
}
