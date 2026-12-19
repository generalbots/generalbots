//! Port of `issue_4139_sheet_formula_persistence_offline.js`.

use crate::apps_ui::batch_80::batch_common::common::Checks;
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone)]
struct CellInput {
    value: String,
    text: Option<bool>,
    formula: Option<String>,
}

#[derive(Clone)]
struct WireBody {
    value: String,
    formula: Option<String>,
    text: Option<bool>,
}

fn cell_input(value: &str) -> CellInput {
    if let Some(rest) = value.strip_prefix('\'') {
        return CellInput {
            value: rest.to_string(),
            text: Some(true),
            formula: None,
        };
    }
    if value.starts_with('=') {
        return CellInput {
            value: value.to_string(),
            text: Some(false),
            formula: Some(value.to_string()),
        };
    }
    CellInput {
        value: value.to_string(),
        text: Some(false),
        formula: None,
    }
}

fn wire_body(input: &CellInput) -> WireBody {
    let formula = match &input.formula {
        Some(value) if !value.is_empty() => Some(value.clone()),
        _ => None,
    };
    let text = if input.text == Some(true) {
        Some(true)
    } else {
        None
    };
    WireBody {
        value: input.value.clone(),
        formula,
        text,
    }
}

#[derive(Clone)]
struct CellData {
    value: String,
    formula: Option<String>,
}

struct SheetModel {
    cells: BTreeMap<(usize, usize), CellData>,
    calls: Vec<WireBody>,
    address: String,
    formula_input: String,
}

impl SheetModel {
    fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
            calls: Vec::new(),
            address: String::new(),
            formula_input: String::new(),
        }
    }

    fn type_into(&mut self, _row: usize, _col: usize, text: &str) {
        let input = cell_input(text);
        self.calls.push(wire_body(&input));
    }

    fn set_cell(&mut self, row: usize, col: usize, value: &str, formula: Option<&str>) {
        self.cells.insert(
            (row, col),
            CellData {
                value: value.to_string(),
                formula: formula.map(str::to_string),
            },
        );
    }

    fn render_cell(&self, row: usize, col: usize) -> Option<(String, Option<String>)> {
        self.cells.get(&(row, col)).map(|cell| {
            let formula = match &cell.formula {
                Some(value) if !value.is_empty() => Some(value.clone()),
                _ => None,
            };
            (cell.value.clone(), formula)
        })
    }

    fn select_cell(&mut self, row: usize, col: usize) {
        self.address = format!("{}{}", col_name(col), row + 1);
        self.formula_input = match self.cells.get(&(row, col)) {
            Some(cell) => match &cell.formula {
                Some(formula) if !formula.is_empty() => formula.clone(),
                _ => cell.value.clone(),
            },
            None => String::new(),
        };
    }
}

fn col_name(mut index: usize) -> String {
    let mut name = String::new();
    loop {
        let letter = (b'A' + (index % 26) as u8) as char;
        name.insert(0, letter);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    name
}

fn json_response_regex() -> Option<Regex> {
    match Regex::new(r"/api/sheet/cell") {
        Ok(compiled) => Some(compiled),
        Err(_) => None,
    }
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();

    let handler = checks.read(&root, "botserver/crates/botsheet/src/handlers/cell_ops.rs");
    let request =
        checks.read(&root, "botserver/crates/botsheet-core/src/types/requests/cells.rs");
    checks.contains_in(
        &request,
        "pub formula: Option<String>",
        "the cell request carries the explicit formula field",
    );
    checks.contains_in(
        &request,
        "pub text: Option<bool>",
        "the cell request carries the forced-text field",
    );
    checks.contains_in(
        &handler,
        "normalize_cell_input",
        "the handler normalizes input kind before writing",
    );
    checks.check(
        handler.contains("evaluate_typed_in") && handler.contains("cell.formula = formula"),
        "the handler evaluates the formula and stores it in cell.formula",
    );
    checks.contains_in(
        &handler,
        "CellValue::Text",
        "quote-escaped input is stored as text, never evaluated",
    );

    let sheet_api = checks.read(&root, "botui/ui/suite/sheet/js/constants/05_sheet_api.js");
    let editing = checks.read(&root, "botui/ui/suite/sheet/js/constants/04_grid_editing.js");
    let rendering = checks.read(&root, "botui/ui/suite/sheet/js/constants/03_grid_render.js");
    checks.contains_in(&sheet_api, "function cellInput(value)", "client derives input kind");
    checks.contains_in(
        &sheet_api,
        "if (input.formula) body.formula = input.formula;",
        "client sends the formula field",
    );
    checks.contains_in(
        &sheet_api,
        "if (input.text) body.text = true;",
        "client sends the forced text field",
    );
    checks.contains_in(&editing, "VirtualGrid.onCellBlur = function", "grid blur commits edits");
    checks.contains_in(
        &editing,
        "formulaEl.value = formula ? formula : val;",
        "formula bar keeps the formula source",
    );
    checks.contains_in(
        &rendering,
        "node.dataset.formula = formula;",
        "rendered cells keep the formula for editing",
    );
    checks.check(
        json_response_regex().map_or(false, |re| re.is_match(&sheet_api)),
        "sheet writes post to /api/sheet/cell",
    );

    let mut formula_env = SheetModel::new();
    formula_env.type_into(0, 2, "=A1+B1");
    checks.check(
        formula_env.calls.len() == 1,
        "typing a formula posts one cell write",
    );
    let formula_body = match formula_env.calls.first() {
        Some(body) => body.clone(),
        None => WireBody {
            value: String::new(),
            formula: None,
            text: None,
        },
    };
    checks.check(
        formula_body.value == "=A1+B1",
        "the outgoing value is the formula source, not a display string",
    );
    checks.check(
        formula_body.formula.as_deref() == Some("=A1+B1"),
        "the outgoing payload marks the input as a formula",
    );
    checks.check(
        formula_body.text != Some(true),
        "a formula is not sent as forced text",
    );

    formula_env.set_cell(0, 0, "2", None);
    formula_env.set_cell(0, 1, "3", None);
    formula_env.set_cell(0, 2, "5", Some("=A1+B1"));
    let computed = formula_env.render_cell(0, 2);
    checks.check(
        computed.as_ref().map(|cell| cell.0.as_str()) == Some("5"),
        "the formula cell paints the computed value",
    );
    checks.check(
        computed
            .as_ref()
            .and_then(|cell| cell.1.as_deref())
            == Some("=A1+B1"),
        "the computed cell still carries its formula for editing",
    );
    formula_env.select_cell(0, 2);
    checks.check(
        formula_env.address == "C1",
        "selecting the formula cell updates the address line",
    );
    checks.check(
        formula_env.formula_input == "=A1+B1",
        "the input line shows the formula, not the computed value",
    );

    let mut quote_env = SheetModel::new();
    quote_env.type_into(0, 3, "'=A1+B1");
    checks.check(
        quote_env.calls.len() == 1,
        "typing quote-prefixed text posts one cell write",
    );
    let quote_body = match quote_env.calls.first() {
        Some(body) => body.clone(),
        None => WireBody {
            value: String::new(),
            formula: None,
            text: None,
        },
    };
    checks.check(
        quote_body.value == "=A1+B1",
        "the text escape strips the apostrophe but keeps the literal",
    );
    checks.check(
        quote_body.text == Some(true),
        "the outgoing payload forces literal text",
    );
    checks.check(
        quote_body.formula.is_none(),
        "quote-prefixed text is never marked as a formula",
    );

    quote_env.set_cell(0, 3, "=A1+B1", None);
    let literal = quote_env.render_cell(0, 3);
    checks.check(
        literal.as_ref().map(|cell| cell.0.as_str()) == Some("=A1+B1"),
        "the escaped text cell shows the literal text",
    );
    checks.check(
        literal.as_ref().and_then(|cell| cell.1.as_ref()).is_none(),
        "the escaped text cell has no formula attached",
    );
}
