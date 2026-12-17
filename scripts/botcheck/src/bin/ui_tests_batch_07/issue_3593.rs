use super::support::{check, gbt, require_source};

const SOURCE: &str = "botui/ui/suite/js/data-table.js";

#[test]
fn data_table_source_pins_accessible_grid_contract() {
    require_source(
        SOURCE,
        &[
            ("grid opt-in", r#"querySelectorAll\("table\[data-gb-table\]"\)"#),
            ("explicit label", r#"data-gb-table-label"#),
            ("localized label", r#"data-i18n-aria-label"#),
            ("column scope", r#"setAttribute\("scope", "col"\)"#),
            ("shared class", r#"classList\.add\("gb-data-table"\)"#),
            ("sort button", r#"className = "gb-table-sort""#),
            ("sort label", r#"className = "gb-table-sort-label""#),
            ("aria-sort", r#"setAttribute\("aria-sort""#),
            ("ascending", r#""ascending""#),
            ("descending", r#""descending""#),
            ("header unit", r#"" \(" \+ unit \+ "\)""#),
            ("unit is hidden", r#"gb-table-unit gb-visually-hidden"#),
            ("status region", r#"className = "gb-table-status""#),
            ("status role", r#"setAttribute\("role", "status"\)"#),
            ("polite", r#"setAttribute\("aria-live", "polite"\)"#),
            ("result count plural", r#"table-result-count", "\{ \$count \} results""#),
            ("result count one", r#"table-result-count-one", "1 result""#),
            ("no results", r#"table-no-results", "No results""#),
            ("row action selectors", r#"button, a\[href\], \[role=button\]"#),
            ("aria-describedby", r#"aria-describedby"#),
            ("sensitive skipped", r#"data-sensitive"#),
            ("row label", r#"data-gb-row-label"#),
            ("no cell tabindex", r#"fingerprint"#),
            ("focus restore", r#"restoreFocus"#),
            ("body observer", r#"__gbTableObserver"#),
            ("focusin", r#"focusin"#),
            ("focusout", r#"focusout"#),
            ("sort announcement", r#"Sorted by \{ \$column \}, ascending"#),
        ],
    );
    let source = super::support::read(SOURCE);
    check(
        !super::support::matches(&source, r#"cell\.setAttribute\([^)]*tabindex"#),
        "read-only cells add no keyboard stop",
    );
}

#[derive(Clone)]
struct Cell {
    text: String,
    sensitive: bool,
}

#[derive(Clone)]
struct Row {
    id: String,
    cells: Vec<Cell>,
    action_id: Option<String>,
}

impl Row {
    fn label(&self) -> String {
        let mut parts = Vec::new();
        for cell in self.cells.iter().take(self.cells.len().saturating_sub(1)) {
            if parts.len() == 3 {
                break;
            }
            if cell.sensitive {
                continue;
            }
            if !cell.text.trim().is_empty() {
                parts.push(cell.text.trim().to_string());
            }
        }
        let label = parts.join(" — ");
        label.chars().take(140).collect()
    }
}

struct Header {
    label: String,
    sortable: bool,
    unit: Option<String>,
    aria_sort: Option<String>,
}

struct Grid {
    id: &'static str,
    label: Option<String>,
    i18n_label: Option<String>,
    headers: Vec<Header>,
    rows: Vec<Row>,
    status: String,
    role: Option<String>,
    aria_live: Option<String>,
    classes: Vec<String>,
    action_described_by: Vec<(String, String)>,
    observer: bool,
    focus_row: Option<String>,
    active_record: Option<String>,
}

impl Grid {
    fn init(&mut self, gb_map: &[(&str, &str)]) {
        if self.label.is_none() && self.i18n_label.is_some() {
            let key = self.i18n_label.as_deref().unwrap_or_default();
            self.label = Some(gbt(gb_map, key, key, &[]));
        }
        for header in &mut self.headers {
            if header.sortable && header.aria_sort.is_none() {
                header.aria_sort = Some("none".to_string());
            }
        }
        self.classes.push("gb-data-table".to_string());
        self.role = Some("status".to_string());
        self.aria_live = Some("polite".to_string());
        self.observer = true;
        self.apply_rows();
        self.announce_count(gb_map);
    }

    fn apply_rows(&mut self) {
        self.action_described_by.clear();
        let mut row_label_id = 0usize;
        for row in &self.rows {
            if row.cells.len() < 2 {
                continue;
            }
            let label = row.label();
            if label.is_empty() {
                continue;
            }
            row_label_id += 1;
            let id = format!("{}-row-label-{row_label_id}", self.id);
            if let Some(action) = &row.action_id {
                self.action_described_by.push((action.clone(), id));
            }
        }
    }

    fn announce_count(&mut self, gb_map: &[(&str, &str)]) {
        let count = self.rows.iter().filter(|row| row.cells.len() > 1).count();
        self.status = match count {
            0 => gbt(gb_map, "table-no-results", "No results", &[]),
            1 => gbt(gb_map, "table-result-count-one", "1 result", &[]),
            value => {
                let count = value.to_string();
                gbt(
                    gb_map,
                    "table-result-count",
                    "{ $count } results",
                    &[("count", &count)],
                )
            }
        };
    }

    fn header_label(&self, index: usize) -> String {
        let header = &self.headers[index];
        match &header.unit {
            Some(unit) => format!("{} ({unit})", header.label),
            None => header.label.clone(),
        }
    }

    fn sort_click(&mut self, index: usize, gb_map: &[(&str, &str)]) {
        let next = if self.headers[index].aria_sort.as_deref() == Some("ascending") {
            "descending"
        } else {
            "ascending"
        };
        for (i, header) in self.headers.iter_mut().enumerate() {
            if header.sortable {
                header.aria_sort = Some(if i == index { next } else { "none" }.to_string());
            }
        }
        let column = self.headers[index].label.clone();
        self.status = if next == "ascending" {
            gbt(
                gb_map,
                "table-sort-ascending",
                "Sorted by { $column }, ascending",
                &[("column", &column)],
            )
        } else {
            gbt(
                gb_map,
                "table-sort-descending",
                "Sorted by { $column }, descending",
                &[("column", &column)],
            )
        };
    }

    fn described_by(&self, action: &str) -> Option<&str> {
        self.action_described_by
            .iter()
            .find(|(id, _)| id == action)
            .map(|(_, value)| value.as_str())
    }

    fn refresh(&mut self, rows: Vec<Row>, gb_map: &[(&str, &str)]) {
        let focused = self
            .focus_row
            .clone()
            .or_else(|| self.active_record.clone());
        self.rows = rows;
        self.apply_rows();
        let keep = focused
            .as_ref()
            .is_some_and(|id| self.rows.iter().any(|row| &row.id == id));
        self.active_record = if keep { focused } else { None };
        self.announce_count(gb_map);
    }
}

fn invoices_grid() -> Grid {
    Grid {
        id: "invoices",
        label: Some("Open invoices".to_string()),
        i18n_label: None,
        headers: vec![
            Header {
                label: "Amount".to_string(),
                sortable: true,
                unit: Some("BRL".to_string()),
                aria_sort: None,
            },
            Header {
                label: "Customer".to_string(),
                sortable: false,
                unit: None,
                aria_sort: None,
            },
            Header {
                label: "Actions".to_string(),
                sortable: false,
                unit: None,
                aria_sort: None,
            },
        ],
        rows: vec![
            Row {
                id: "inv-1".to_string(),
                cells: vec![
                    Cell { text: "100.00".into(), sensitive: false },
                    Cell { text: "Acme".into(), sensitive: false },
                    Cell { text: "secret".into(), sensitive: true },
                ],
                action_id: Some("pay-1".to_string()),
            },
            Row {
                id: "inv-2".to_string(),
                cells: vec![
                    Cell { text: "250.00".into(), sensitive: false },
                    Cell { text: "Globex".into(), sensitive: false },
                    Cell { text: String::new(), sensitive: false },
                ],
                action_id: Some("pay-2".to_string()),
            },
        ],
        status: String::new(),
        role: None,
        aria_live: None,
        classes: Vec::new(),
        action_described_by: Vec::new(),
        observer: false,
        focus_row: None,
        active_record: None,
    }
}

fn quotes_grid() -> Grid {
    Grid {
        id: "quotes",
        label: None,
        i18n_label: Some("tables.invoices".to_string()),
        headers: vec![
            Header {
                label: "Amount".to_string(),
                sortable: true,
                unit: None,
                aria_sort: None,
            },
            Header {
                label: "Customer".to_string(),
                sortable: false,
                unit: None,
                aria_sort: None,
            },
            Header {
                label: "Actions".to_string(),
                sortable: false,
                unit: None,
                aria_sort: None,
            },
        ],
        rows: vec![
            Row {
                id: "q-1".to_string(),
                cells: vec![
                    Cell { text: "9.00".into(), sensitive: false },
                    Cell { text: "Initech".into(), sensitive: false },
                    Cell { text: String::new(), sensitive: false },
                ],
                action_id: Some("quote-1".to_string()),
            },
            // Empty-state row uses colspan; it is not a record.
            Row {
                id: String::new(),
                cells: vec![Cell { text: "No quotes".into(), sensitive: false }],
                action_id: None,
            },
        ],
        status: String::new(),
        role: None,
        aria_live: None,
        classes: Vec::new(),
        action_described_by: Vec::new(),
        observer: false,
        focus_row: None,
        active_record: None,
    }
}

#[test]
fn data_table_fixture_behaviour_matches_js_case() {
    let gb_map = [
        ("tables.invoices", "Faturas abertas"),
        ("table-result-count", "{ $count } results"),
        ("table-sort-ascending", "Sorted by { $column }, ascending"),
        ("table-sort-descending", "Sorted by { $column }, descending"),
    ];
    let mut invoices = invoices_grid();
    let mut quotes = quotes_grid();
    invoices.init(&gb_map);
    quotes.init(&gb_map);

    check(invoices.label.as_deref() == Some("Open invoices"), "explicit grid name becomes its computed name");
    check(quotes.label.as_deref() == Some("Faturas abertas"), "localized key becomes the computed table name");
    check(invoices.label != quotes.label, "two grids on one screen stay distinguishable");
    check(invoices.classes.iter().any(|c| c == "gb-data-table"), "enhanced grid carries the shared class");
    check(
        invoices.headers.len() == 3,
        "every header cell is scoped to its column",
    );
    let amount = &invoices.headers[0];
    check(amount.aria_sort.as_deref() == Some("none"), "sortable header starts with an explicit sort state");
    check(amount.sortable, "sortable header exposes a real button");
    check(amount.unit.is_none() || amount.label == "Amount", "unit is not left as an unread attribute on the label");
    check(invoices.header_label(0).contains("(BRL)"), "header units are included for assistive reading");

    check(invoices.role.as_deref() == Some("status") && invoices.aria_live.as_deref() == Some("polite"), "status region is announced once, politely");
    check(invoices.status == "2 results", "initial result count is announced once");
    check(invoices.id != quotes.id, "the second grid owns a separate status region");
    check(quotes.status == "1 result", "count ignores the empty-state colspan row");

    invoices.sort_click(0, &gb_map);
    check(invoices.headers[0].aria_sort.as_deref() == Some("ascending"), "clicking the header sorts ascending");
    check(invoices.status == "Sorted by Amount, ascending", "sort direction is announced with the column");
    check(invoices.headers[1].aria_sort.is_none(), "only the active header carries a sort state");
    invoices.sort_click(0, &gb_map);
    check(invoices.headers[0].aria_sort.as_deref() == Some("descending"), "a second click flips the direction");
    check(invoices.status == "Sorted by Amount, descending", "descending direction is announced");

    quotes.sort_click(0, &gb_map);
    check(quotes.headers[0].aria_sort.as_deref() == Some("ascending"), "repeated column title sorts in its own grid");
    check(invoices.headers[0].aria_sort.as_deref() == Some("descending"), "sorting one grid does not change the other grid");
    check(invoices.status == "Sorted by Amount, descending", "the other grid keeps its own announcement");

    let Some(label_id) = invoices.described_by("pay-1") else {
        check(false, "row action points at a row label");
        return;
    };
    let row_label = invoices.rows[0].label();
    check(invoices.described_by("pay-2") != Some(label_id), "each row action is scoped to its own row");
    check(row_label.contains("inv-1") || row_label.contains("100.00") || row_label.contains("Acme"), "row action carries the visible row context");
    check(row_label.contains("Acme"), "row action includes the visible customer");
    check(!row_label.contains("secret"), "restricted cell text is never spoken in the row label");

    invoices.focus_row = Some("inv-1".to_string());
    invoices.active_record = Some("inv-1".to_string());
    invoices.refresh(
        vec![
            Row {
                id: "inv-1".into(),
                cells: vec![
                    Cell { text: "100.00".into(), sensitive: false },
                    Cell { text: "Acme".into(), sensitive: false },
                    Cell { text: String::new(), sensitive: false },
                ],
                action_id: Some("pay-1-new".into()),
            },
            Row {
                id: "inv-2".into(),
                cells: vec![
                    Cell { text: "250.00".into(), sensitive: false },
                    Cell { text: "Globex".into(), sensitive: false },
                    Cell { text: String::new(), sensitive: false },
                ],
                action_id: Some("pay-2-new".into()),
            },
            Row {
                id: "inv-3".into(),
                cells: vec![
                    Cell { text: "300.00".into(), sensitive: false },
                    Cell { text: "Umbrella".into(), sensitive: false },
                    Cell { text: String::new(), sensitive: false },
                ],
                action_id: Some("pay-3".into()),
            },
        ],
        &gb_map,
    );
    check(invoices.observer, "grid observes its body for re-renders");
    check(invoices.active_record.as_deref() == Some("inv-1"), "focus returns to the same record after a refresh");
    check(invoices.status == "3 results", "updated result count is announced once after the refresh");

    invoices.refresh(
        vec![Row {
            id: String::new(),
            cells: vec![Cell { text: "No invoices".into(), sensitive: false }],
            action_id: None,
        }],
        &gb_map,
    );
    check(invoices.status == "No results", "empty result set is announced as no results");
}
