//! Dependency safety policy for the xlsx preserve path (#4692, #4691).
//!
//! Before a save writes recalculated caches, the preserve path classifies the
//! dependency closure of every changed cell. A closure that reaches a cycle, a
//! missing sheet or an external workbook reference cannot be verified offline:
//! the save is refused instead of writing a plausible stale value. No network
//! fetch is ever attempted. Manual calculation mode keeps the existing Excel
//! contract (the authored cache is written and the workbook keeps its flag).

use std::collections::{HashMap, HashSet, VecDeque};

use botsheet_core::dependency_graph::{extract_cross_sheet_cells, extract_referenced_cells};
use botsheet_core::types::Worksheet;

pub(crate) type ChangedCells = HashSet<(String, u32, u32)>;
type CellId = (String, u32, u32);

/// Returns the refusal reason when the changed cells reach a dependency that
/// cannot be verified safely, or `None` when the closure is independent or
/// locally traceable.
pub(crate) fn refusal_for_changed_cells(
    worksheets: &[Worksheet],
    changed: &ChangedCells,
) -> Option<String> {
    if changed.is_empty() {
        return None;
    }
    let keys: Vec<String> = worksheets
        .iter()
        .enumerate()
        .map(|(index, worksheet)| sheet_key(worksheet, index))
        .collect();
    let known: HashSet<&str> = keys.iter().map(String::as_str).collect();

    let mut dependents: HashMap<CellId, Vec<CellId>> = HashMap::new();
    let mut formulas: HashMap<CellId, String> = HashMap::new();
    for (index, worksheet) in worksheets.iter().enumerate() {
        let owner = &keys[index];
        for (key, cell) in &worksheet.data {
            let Some(formula) = cell.formula.as_deref() else {
                continue;
            };
            let Some((row, col)) = parse_key(key) else {
                continue;
            };
            let id = (owner.clone(), row, col);
            formulas.insert(id.clone(), formula.to_string());
            let mut refs: HashSet<CellId> = extract_referenced_cells(formula)
                .into_iter()
                .map(|(r, c)| (owner.clone(), r, c))
                .collect();
            for (sheet, (r, c)) in extract_cross_sheet_cells(formula) {
                refs.insert((sheet.to_ascii_lowercase(), r, c));
            }
            for reference in refs {
                dependents.entry(reference).or_default().push(id.clone());
            }
        }
    }

    let mut roots: Vec<CellId> = Vec::new();
    for (name, row, col) in changed {
        let key = name.to_ascii_lowercase();
        if keys.iter().any(|candidate| *candidate == key) {
            roots.push((key, *row, *col));
        }
    }

    let cycles = workbook_cycles(&dependents);
    let mut visited: HashSet<CellId> = HashSet::new();
    let mut queue: VecDeque<CellId> = VecDeque::new();
    for root in &roots {
        visited.insert(root.clone());
        queue.push_back(root.clone());
    }
    let mut reachable: Vec<CellId> = Vec::new();
    while let Some(cell) = queue.pop_front() {
        if let Some(next) = dependents.get(&cell) {
            for dependent in next {
                if visited.insert(dependent.clone()) {
                    reachable.push(dependent.clone());
                    queue.push_back(dependent.clone());
                }
            }
        }
    }

    for cell in roots.iter().chain(reachable.iter()) {
        if cycles.contains(cell) {
            return Some(format!(
                "cell {}{}! refusing to preserve a cache whose dependency closure reaches a cycle",
                label(&cell.0),
                a1(cell.1, cell.2)
            ));
        }
        if let Some(formula) = formulas.get(cell) {
            if has_external_workbook_ref(formula) {
                return Some(format!(
                    "cell {}{}! references an external workbook that cannot be verified offline",
                    label(&cell.0),
                    a1(cell.1, cell.2)
                ));
            }
            for (sheet, _) in extract_cross_sheet_cells(formula) {
                let lowered = sheet.to_ascii_lowercase();
                if !known.contains(lowered.as_str()) && !has_external_workbook_ref(formula) {
                    return Some(format!(
                        "cell {}{}! references missing worksheet '{sheet}', so its cached value cannot be verified",
                        label(&cell.0),
                        a1(cell.1, cell.2)
                    ));
                }
            }
        }
    }
    None
}

fn workbook_cycles(dependents: &HashMap<CellId, Vec<CellId>>) -> HashSet<CellId> {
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

fn sheet_key(worksheet: &Worksheet, index: usize) -> String {
    if worksheet.name.is_empty() {
        format!("#{index}")
    } else {
        worksheet.name.to_ascii_lowercase()
    }
}

fn parse_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

fn a1(row: u32, col: u32) -> String {
    let mut value = col + 1;
    let mut letters = String::new();
    while value > 0 {
        let remainder = (value - 1) % 26;
        letters.insert(0, char::from(b'A' + remainder as u8));
        value = (value - 1) / 26;
    }
    format!("{letters}{}", row + 1)
}

fn label(key: &str) -> String {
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
