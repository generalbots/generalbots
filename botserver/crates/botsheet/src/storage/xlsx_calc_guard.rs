//! Dependency safety policy for the xlsx preserve path (#4692, #4691).
//!
//! Before a save writes recalculated caches, the preserve path classifies the
//! dependency closure of every changed cell. A closure that reaches a cycle, a
//! missing sheet or an external workbook reference cannot be verified offline:
//! the save is refused instead of writing a plausible stale value. No network
//! fetch is ever attempted.
//!
//! Manual calculation mode (`calcMode="manual"`) follows the same fail-closed
//! rule for caches: an independent literal edit that leaves authored formula
//! caches untouched keeps the manual flag and succeeds, while any formula edit
//! or recalculated formula/chart cache write is refused before package bytes
//! are produced because Excel would not recalculate those caches automatically.

use std::collections::{HashMap, HashSet, VecDeque};

use botsheet_core::types::Worksheet;

use super::xlsx_derived_refs::DerivedContext;

pub(crate) type ChangedCells = HashSet<(String, u32, u32)>;
pub(crate) type CellId = (String, u32, u32);

/// Returns the refusal reason when the changed cells reach a dependency that
/// cannot be verified safely, or `None` when the closure is independent or
/// locally traceable.
pub(crate) fn refusal_for_changed_cells(
    worksheets: &[Worksheet],
    changed: &ChangedCells,
) -> Option<String> {
    let context = DerivedContext::new(worksheets, &[], None, &[]);
    super::xlsx_derived_guard::refusal_for_changed_cells_with(worksheets, changed, &context, &[])
}

pub(crate) fn workbook_cycles(dependents: &HashMap<CellId, Vec<CellId>>) -> HashSet<CellId> {
    let mut reverse: HashMap<CellId, Vec<CellId>> = HashMap::new();
    for (referenced, readers) in dependents {
        for reader in readers {
            reverse
                .entry(reader.clone())
                .or_default()
                .push(referenced.clone());
        }
    }
    let mut cyclic: HashSet<CellId> = HashSet::new();
    for reader in reverse.keys() {
        let mut seen: HashSet<CellId> = HashSet::new();
        let mut queue: VecDeque<CellId> = VecDeque::new();
        queue.push_back(reader.clone());
        while let Some(cell) = queue.pop_front() {
            if let Some(next) = reverse.get(&cell) {
                for referenced in next {
                    if referenced == reader {
                        cyclic.insert(reader.clone());
                    } else if seen.insert(referenced.clone()) {
                        queue.push_back(referenced.clone());
                    }
                }
            }
        }
    }
    cyclic
}

/// Detects an external workbook qualifier such as `[1]Sheet1!A1` or
/// `'C:\\[Book.xlsx]Sheet1'!A1` without mistaking structured table references
/// (`Table[Column]`) for external links.
pub(crate) fn has_external_workbook_ref(formula: &str) -> bool {
    let chars: Vec<char> = formula.chars().collect();
    let mut index = 0usize;
    let mut in_string = false;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            if in_string && index + 1 < chars.len() && chars[index + 1] == '"' {
                index += 2;
                continue;
            }
            in_string = !in_string;
            index += 1;
            continue;
        }
        if !in_string && ch == '[' {
            let mut close = index + 1;
            while close < chars.len() && chars[close] != ']' {
                close += 1;
            }
            if close + 1 < chars.len() {
                let mut probe = close + 1;
                while probe < chars.len() {
                    let candidate = chars[probe];
                    if candidate == '!' {
                        return true;
                    }
                    if candidate.is_alphanumeric()
                        || matches!(candidate, '_' | '.' | '-' | '\'' | ' ' | '\\' | ':')
                    {
                        probe += 1;
                        continue;
                    }
                    break;
                }
            }
            index = close;
        }
        index += 1;
    }
    false
}

pub(crate) fn sheet_key(worksheet: &Worksheet, index: usize) -> String {
    if worksheet.name.is_empty() {
        format!("#{index}")
    } else {
        worksheet.name.to_ascii_lowercase()
    }
}

pub(crate) fn parse_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

pub(crate) fn a1(row: u32, col: u32) -> String {
    let mut value = col + 1;
    let mut letters = String::new();
    while value > 0 {
        let remainder = (value - 1) % 26;
        letters.insert(0, char::from(b'A' + remainder as u8));
        value = (value - 1) / 26;
    }
    format!("{letters}{}", row + 1)
}

pub(crate) fn label(key: &str) -> String {
    if key.is_empty() {
        "?".to_string()
    } else {
        key.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsheet_core::engine::value::CellValue;
    use botsheet_core::types::CellData;
    use std::collections::HashMap;

    fn formula_cell(formula: &str) -> CellData {
        let mut cell = CellData::default();
        cell.formula = Some(formula.to_string());
        cell.typed = Some(CellValue::Number(1.0));
        cell.value = Some("1".to_string());
        cell
    }

    fn literal_cell() -> CellData {
        let mut cell = CellData::default();
        cell.typed = Some(CellValue::Number(3.0));
        cell.value = Some("3".to_string());
        cell
    }

    fn worksheet(name: &str, data: Vec<(&str, CellData)>) -> Worksheet {
        Worksheet {
            name: name.to_string(),
            data: data
                .into_iter()
                .map(|(key, cell)| (key.to_string(), cell))
                .collect::<HashMap<_, _>>(),
            ..Worksheet::default()
        }
    }

    fn changed(name: &str, row: u32, col: u32) -> ChangedCells {
        let mut set = HashSet::new();
        set.insert((name.to_string(), row, col));
        set
    }

    #[test]
    fn local_and_cross_sheet_closures_are_allowed() {
        let sheets = vec![
            worksheet("Data", vec![("0,0", literal_cell())]),
            worksheet("Calc", vec![("0,0", formula_cell("=Data!A1*2"))]),
        ];
        let refusal = refusal_for_changed_cells(&sheets, &changed("Data", 0, 0));
        assert_eq!(refusal, None);
    }

    #[test]
    fn cycle_missing_sheet_and_external_reference_are_refused() {
        let cycle = vec![
            worksheet("Sheet1", vec![("0,0", formula_cell("=Sheet2!A1"))]),
            worksheet("Sheet2", vec![("0,0", formula_cell("=Sheet1!A1"))]),
        ];
        let refusal = refusal_for_changed_cells(&cycle, &changed("Sheet1", 0, 0));
        assert!(refusal.expect("cycle refused").contains("cycle"));

        let missing = vec![
            worksheet("Sheet1", vec![("0,0", formula_cell("=Gone!A1+1"))]),
        ];
        let refusal = refusal_for_changed_cells(&missing, &changed("Sheet1", 0, 0));
        assert!(refusal.expect("missing sheet refused").contains("missing worksheet"));

        let external = vec![
            worksheet("Sheet1", vec![("0,0", formula_cell("='[Book.xlsx]Sheet1'!A1+1"))]),
        ];
        let refusal = refusal_for_changed_cells(&external, &changed("Sheet1", 0, 0));
        assert!(refusal.expect("external refused").contains("external workbook"));
        assert!(!has_external_workbook_ref("=SUM(Table1[Amount])"));
        assert!(has_external_workbook_ref("=[1]Sheet1!A1"));
    }
}
