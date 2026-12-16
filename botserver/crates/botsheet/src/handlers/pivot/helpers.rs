use std::collections::HashMap;

pub(super) fn col_letter_to_index(s: &str) -> Option<u32> {
    let mut n: u32 = 0;
    for c in s.chars() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        let up = c.to_ascii_uppercase() as u32 - 'A' as u32 + 1;
        n = n.saturating_mul(26).saturating_add(up);
    }
    if n == 0 {
        None
    } else {
        Some(n - 1)
    }
}

pub(super) fn parse_range(range: &str) -> Option<(u32, u32, u32, u32)> {
    let s = range.replace('$', "");
    let parts: Vec<&str> = s.split(':').collect();
    if parts.is_empty() || parts.len() > 2 {
        return None;
    }
    let (start_ref, end_ref) = if parts.len() == 1 {
        (parts[0], parts[0])
    } else {
        (parts[0], parts[1])
    };
    let split_ref = |r: &str| -> Option<(u32, u32)> {
        let p = r.find(|c: char| c.is_ascii_digit())?;
        if p == 0 || p == r.len() {
            return None;
        }
        let col = col_letter_to_index(&r[..p])?;
        // Spreadsheet refs are 1-based; the sheet cell map is 0-based. Without
        // this conversion the header row was read as the first data row and
        // every pivot was shifted by one.
        let row: u32 = r[p..].parse::<u32>().ok()?.checked_sub(1)?;
        Some((row, col))
    };
    let (r1, c1) = split_ref(start_ref)?;
    let (r2, c2) = split_ref(end_ref)?;
    let (rr1, rr2) = if r1 <= r2 { (r1, r2) } else { (r2, r1) };
    let (cc1, cc2) = if c1 <= c2 { (c1, c2) } else { (c2, c1) };
    Some((rr1, cc1, rr2, cc2))
}

pub(super) fn cell_to_string(v: Option<&crate::types::CellData>) -> String {
    match v.and_then(|c| c.value.as_ref()) {
        Some(val) => val.clone(),
        None => String::new(),
    }
}

/// Grouping key for a row/column dimension. Whitespace-only cells are blank
/// members of an assigned dimension, matching the COUNT blank rule (#4213).
pub(super) fn cell_to_key(v: Option<&crate::types::CellData>) -> String {
    let text = cell_to_string(v);
    if text.trim().is_empty() {
        String::new()
    } else {
        text
    }
}

pub(super) fn cell_to_number(v: Option<&crate::types::CellData>) -> Option<f64> {
    // Only typed Numbers aggregate; text that merely looks numeric (`0123`)
    // must not be summed. Untyped cells (CSV/ODS) keep the parse fallback.
    match v.and_then(|c| c.typed.as_ref()) {
        Some(botsheet_core::engine::value::CellValue::Number(n)) => Some(*n),
        Some(_) => None,
        None => cell_to_string(v).trim().parse::<f64>().ok(),
    }
}

/// Build one measure observation for a cell (#4213).
///
/// COUNT cares whether a value is present, not whether it is numeric:
/// - a typed `Number` (including zero and date serials) is populated and numeric;
/// - typed `Text` is populated when non-empty, but never numeric even if the
///   text looks like a number (`0123`);
/// - typed `Bool` is populated and non-numeric;
/// - `Empty`, an empty/whitespace string and error values are not populated;
/// - untyped cells (CSV/ODS) use the same trimmed-string / parse fallback as
///   `cell_to_number`, while rejecting canonical spreadsheet error literals.
pub(super) fn cell_to_observation(
    v: Option<&crate::types::CellData>,
) -> super::aggregate::ObservedValue {
    use botsheet_core::engine::value::CellValue;
    use super::aggregate::ObservedValue;

    let Some(cell) = v else {
        return ObservedValue::empty();
    };
    let numeric = cell_to_number(Some(cell)).filter(|value| value.is_finite());
    let populated = match cell.typed.as_ref() {
        Some(CellValue::Empty | CellValue::Error(_)) => false,
        Some(CellValue::Number(number)) => number.is_finite(),
        Some(CellValue::Bool(_)) => true,
        Some(CellValue::Text(text)) => !text.trim().is_empty(),
        None => {
            let text = cell_to_string(Some(cell));
            let trimmed = text.trim();
            !trimmed.is_empty()
                && botsheet_core::engine::value::canonical_error_literal(trimmed).is_none()
        }
    };
    ObservedValue {
        populated,
        numeric,
    }
}

pub(super) fn collect_field_index(
    header_row: u32,
    start_col: u32,
    end_col: u32,
    data: &HashMap<String, crate::types::CellData>,
) -> HashMap<String, u32> {
    let mut idx = HashMap::new();
    for col in start_col..=end_col {
        let key = format!("{},{}", header_row, col);
        let name = cell_to_string(data.get(&key)).trim().to_string();
        if !name.is_empty() {
            idx.insert(name, col);
        }
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::{cell_to_observation, parse_range};
    use crate::types::CellData;
    use botsheet_core::engine::value::CellValue;

    #[test]
    fn observations_distinguish_text_zero_empty_and_error() {
        let text = CellData {
            value: Some("X1".to_string()),
            typed: Some(CellValue::Text("X1".to_string())),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&text));
        assert!(observation.populated);
        assert_eq!(observation.numeric, None);

        let numeric_text = CellData {
            value: Some("0123".to_string()),
            typed: Some(CellValue::Text("0123".to_string())),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&numeric_text));
        assert!(observation.populated);
        assert_eq!(observation.numeric, None);

        let zero = CellData {
            value: Some("0".to_string()),
            typed: Some(CellValue::Number(0.0)),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&zero));
        assert!(observation.populated);
        assert_eq!(observation.numeric, Some(0.0));

        let empty = CellData {
            value: Some("   ".to_string()),
            typed: Some(CellValue::Text("   ".to_string())),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&empty));
        assert!(!observation.populated);
        assert_eq!(observation.numeric, None);

        let error = CellData {
            value: Some("#DIV/0!".to_string()),
            typed: Some(CellValue::Error("#DIV/0!".to_string())),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&error));
        assert!(!observation.populated);
        assert_eq!(observation.numeric, None);
    }

    #[test]
    fn a1_ranges_are_zero_based_and_inclusive() {
        assert_eq!(parse_range("A1:C3"), Some((0, 0, 2, 2)));
        assert_eq!(parse_range("$B$2:$D$5"), Some((1, 1, 4, 3)));
        assert_eq!(parse_range("C3:A1"), Some((0, 0, 2, 2)));
    }

    #[test]
    fn invalid_ranges_are_rejected() {
        assert_eq!(parse_range(""), None);
        assert_eq!(parse_range("A"), None);
        assert_eq!(parse_range("1:3"), None);
        assert_eq!(parse_range("A1:B2:C3"), None);
    }

    #[test]
    fn observations_handle_typed_scalars_errors_and_non_finite_numbers() {
        let boolean = CellData {
            value: Some("TRUE".to_string()),
            typed: Some(CellValue::Bool(true)),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&boolean));
        assert!(observation.populated);
        assert_eq!(observation.numeric, None);

        let typed_empty = CellData {
            value: Some("0".to_string()),
            typed: Some(CellValue::Empty),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&typed_empty));
        assert!(!observation.populated);
        assert_eq!(observation.numeric, None);

        let non_finite = CellData {
            value: Some("NaN".to_string()),
            typed: Some(CellValue::Number(f64::NAN)),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&non_finite));
        assert!(!observation.populated);
        assert_eq!(observation.numeric, None);

        let untyped_error = CellData {
            value: Some(" #ref! ".to_string()),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&untyped_error));
        assert!(!observation.populated);
        assert_eq!(observation.numeric, None);

        let untyped_blank = CellData {
            value: Some("  ".to_string()),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&untyped_blank));
        assert!(!observation.populated);

        let untyped_zero = CellData {
            value: Some("0".to_string()),
            ..CellData::default()
        };
        let observation = cell_to_observation(Some(&untyped_zero));
        assert!(observation.populated);
        assert_eq!(observation.numeric, Some(0.0));
    }

    #[test]
    fn grouping_keys_treat_whitespace_only_cells_as_blank() {
        use super::cell_to_key;
        let blank = CellData {
            value: Some("   ".to_string()),
            ..CellData::default()
        };
        assert_eq!(cell_to_key(Some(&blank)), "");
        let text = CellData {
            value: Some(" East ".to_string()),
            ..CellData::default()
        };
        assert_eq!(cell_to_key(Some(&text)), " East ");
        assert_eq!(cell_to_key(None), "");
    }
}
