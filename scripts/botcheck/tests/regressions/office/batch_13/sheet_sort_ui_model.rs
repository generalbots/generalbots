impl SheetSortUi {
    fn new() -> Self {
        Self {
            dom: Dom::new(),
            grid: None,
            worksheet: Worksheet::default(),
            selection: None,
            menu: None,
            timers: vec![true],
            delegated: false,
        }
    }

    fn install_grid(&mut self) -> NodeId {
        let host = self.dom.create("div");
        let body = self.dom.body;
        self.dom.append_child(body, host);
        let header_row = self.dom.create("div");
        let body_inner = self.dom.create("div");
        self.dom.append_child(host, header_row);
        self.dom.append_child(host, body_inner);
        let grid = UiGrid {
            header_row,
            body_inner,
            cells: invoice_cells(),
        };
        self.grid = Some(grid);
        host
    }

    fn run_timers(&mut self) {
        for _ in 0..8 {
            let batch = std::mem::take(&mut self.timers);
            if batch.is_empty() {
                return;
            }
            for wire in batch {
                if wire {
                    self.wire();
                }
            }
        }
    }

    fn wire(&mut self) {
        self.delegated = true;
        let ready = self
            .grid
            .as_ref()
            .map(|grid| self.dom.nodes[grid.header_row].parent.is_some())
            .unwrap_or(false);
        if ready {
            self.refresh_handles();
        } else {
            self.timers.push(true);
        }
    }

    fn table_cols(&self) -> HashSet<i32> {
        let mut cols = HashSet::new();
        if let Some(filter) = self
            .worksheet
            .autofilter
            .as_deref()
            .and_then(parse_a1_range)
        {
            for c in filter.start_col..=filter.end_col {
                cols.insert(c);
            }
        }
        for table in &self.worksheet.tables {
            for c in table.start_col.min(table.end_col)..=table.start_col.max(table.end_col) {
                cols.insert(c);
            }
        }
        cols
    }

    fn refresh_handles(&mut self) {
        let Some(grid) = &self.grid else { return };
        if self.dom.nodes[grid.header_row].parent.is_none() {
            return;
        }
        let header_row = grid.header_row;
        let existing = self.dom.query_all(header_row, ".ss-sort-head");
        for node in existing {
            self.dom.remove(node);
        }
        self.dom
            .nodes[header_row]
            .style
            .insert("position".into(), "relative".into());
        let cols = self.table_cols();
        for c in 0..3 {
            if !cols.contains(&c) {
                continue;
            }
            let base_x = 48 + c * 96;
            let w = 96;
            if w < 56 {
                continue;
            }
            let head = self.dom.create("button");
            self.dom.set_class(head, "ss-sort-head");
            self.dom.set_attr(head, "data-col", &c.to_string());
            self.dom.set_attr(head, "role", "button");
            self.dom.set_attr(head, "tabindex", "0");
            let label = format!("Sort column {}", col_name(c));
            self.dom.set_attr(head, "aria-label", &label);
            self.dom.set_attr(head, "title", &label);
            self.dom.set_text(head, "⇅");
            self.dom
                .nodes[head]
                .style
                .insert("left".into(), format!("{}px", base_x + w - 52));
            self.dom
                .nodes[head]
                .style
                .insert("top".into(), "0px".into());
            self.dom.append_child(header_row, head);
        }
    }

    fn first_data_row(&self, col: i32) -> Option<i32> {
        let grid = self.grid.as_ref()?;
        let mut found: Option<i32> = None;
        for (k, value) in &grid.cells {
            if value.is_empty() {
                continue;
            }
            let mut parts = k.split(',');
            let row = parts.next()?.parse::<i32>().ok()?;
            let c = parts.next()?.parse::<i32>().ok()?;
            if c != col {
                continue;
            }
            found = Some(found.map(|f| f.min(row)).unwrap_or(row));
        }
        found
    }

    fn table_for_cell(&self, row: i32, col: i32) -> Option<Range> {
        let mut found: Option<Range> = None;
        let mut area = i64::MAX;
        for table in &self.worksheet.tables {
            let full = Range::normalized(
                table.start_row,
                table.start_col,
                table.end_row,
                table.end_col,
            );
            if !contains(full, row, col) {
                continue;
            }
            if let Some(body) = table.body() {
                let size = (body.end_row - body.start_row + 1) as i64
                    * (body.end_col - body.start_col + 1) as i64;
                if size < area {
                    area = size;
                    found = Some(body);
                }
            }
        }
        found
    }

    fn filter_for_cell(&self, row: i32, col: i32) -> Option<Range> {
        let grid = self.grid.as_ref()?;
        let filter = parse_a1_range(self.worksheet.autofilter.as_deref().unwrap_or(""))?;
        if !contains(filter, row, col) {
            return None;
        }
        let body = Range {
            start_row: filter.start_row + 1,
            start_col: filter.start_col,
            end_row: filter.end_row,
            end_col: filter.end_col,
        };
        if body.start_row > body.end_row {
            return None;
        }
        let label = grid
            .cells
            .get(&format!("{},{}", body.end_row, body.start_col))
            .map(String::as_str)
            .unwrap_or("");
        let total_re = Regex::new(r"(?i)^(total|totals|subtotal)\b").ok()?;
        let body = if total_re.is_match(label) && body.end_row > body.start_row {
            Range { end_row: body.end_row - 1, ..body }
        } else {
            body
        };
        Some(body)
    }

    fn resolve_scope(&self, col: i32) -> Option<Scope> {
        let selection = self.selection;
        let anchor = match selection {
            Some(sel) if col >= sel.start_col && col <= sel.end_col => {
                if sel.start_col == col && sel.end_col == col {
                    Some(sel.start_row)
                } else if self.table_for_cell(sel.start_row, col).is_some()
                    || self.filter_for_cell(sel.start_row, col).is_some()
                {
                    Some(sel.start_row)
                } else {
                    None
                }
            }
            _ => None,
        }
        .or_else(|| self.first_data_row(col))?;
        let range = self
            .table_for_cell(anchor, col)
            .or_else(|| self.filter_for_cell(anchor, col))?;
        let expanded = selection.map(|s| s != range).unwrap_or(false);
        Some(Scope { range, selection, expanded })
    }

    fn partial_selection(&self, col: i32, scope: &Scope) -> Option<Range> {
        let sel = scope.selection?;
        let range = scope.range;
        if !scope.expanded || sel == range {
            return None;
        }
        if col < sel.start_col || col > sel.end_col {
            return None;
        }
        if sel.start_row < range.start_row || sel.end_row > range.end_row {
            return None;
        }
        if sel.start_col < range.start_col || sel.end_col > range.end_col {
            return None;
        }
        if sel.start_row == sel.end_row && sel.start_col == sel.end_col {
            return None;
        }
        Some(sel)
    }

    fn close_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            self.dom.remove(menu);
        }
    }

    fn make_item(&mut self, text: &str, extra_class: Option<&str>) -> NodeId {
        let button = self.dom.create("button");
        self.dom.set_attr(button, "type", "button");
        let class = match extra_class {
            Some(extra) => format!("ss-sort-item {extra}"),
            None => "ss-sort-item".to_string(),
        };
        self.dom.set_class(button, &class);
        self.dom.set_attr(button, "role", "menuitem");
        self.dom.set_text(button, text);
        button
    }

    fn open_menu(&mut self, col: i32, anchor: NodeId) {
        self.close_menu();
        let Some(grid) = &self.grid else { return };
        if self.dom.nodes[grid.body_inner].parent.is_none() {
            return;
        }
        let body_inner = grid.body_inner;
        let scope = self.resolve_scope(col);
        let label = scope
            .as_ref()
            .map(|s| format!(" · {}", range_label(s.range)))
            .unwrap_or_default();
        let menu = self.dom.create("div");
        self.dom.set_class(menu, "ss-sort-menu");
        self.dom.set_attr(menu, "role", "menu");
        self.dom.set_attr(menu, "aria-label", "Sort options");
        let resolved = self.dom.create("div");
        self.dom.set_class(resolved, "ss-sort-scope");
        self.dom.set_attr(resolved, "role", "status");
        self.dom.set_attr(resolved, "aria-live", "polite");
        let resolved_text = match &scope {
            Some(s) => format!("Sort range: {}", range_label(s.range)),
            None => "Select a cell in the records to sort.".to_string(),
        };
        self.dom.set_text(resolved, &resolved_text);
        self.dom.append_child(menu, resolved);
        let asc_text = format!("Sort A → Z{label}");
        let asc = self.make_item(&asc_text, None);
        self.dom.append_child(menu, asc);
        let desc_text = format!("Sort Z → A{label}");
        let desc = self.make_item(&desc_text, None);
        self.dom.append_child(menu, desc);

        let partial = scope
            .as_ref()
            .and_then(|scope| self.partial_selection(col, scope));
        if let Some(partial) = partial {
            let warning = self.dom.create("div");
            self.dom.set_class(warning, "ss-sort-warning");
            self.dom.set_text(
                warning,
                "Only the selected rows will move; other rows keep their position.",
            );
            self.dom.append_child(menu, warning);
            let partial_label = range_label(partial);
            let partial_asc = self.make_item(
                &format!("Sort selected rows only, A → Z ({partial_label})"),
                Some("ss-sort-partial"),
            );
            self.dom.append_child(menu, partial_asc);
            let partial_desc = self.make_item(
                &format!("Sort selected rows only, Z → A ({partial_label})"),
                Some("ss-sort-partial"),
            );
            self.dom.append_child(menu, partial_desc);
        }
        let clear = self.make_item("Clear filters", None);
        self.dom.append_child(menu, clear);
        let cancel = self.make_item("Cancel", None);
        self.dom.append_child(menu, cancel);
        self.dom.append_child(body_inner, menu);
        let anchor_col = self
            .dom
            .get_attr(anchor, "data-col")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(col);
        self.dom
            .nodes[menu]
            .style
            .insert("left".into(), format!("{}px", anchor_col * 96));
        self.dom
            .nodes[menu]
            .style
            .insert("top".into(), "0px".into());
        if let Some(first) = self.dom.query(menu, "button") {
            self.dom.focus(first);
        }
        self.menu = Some(menu);
    }

    fn open_for_handle(&mut self, head: NodeId) -> bool {
        let Some(col) = self
            .dom
            .get_attr(head, "data-col")
            .and_then(|v| v.parse::<i32>().ok())
        else {
            return false;
        };
        self.open_menu(col, head);
        true
    }

    fn click(&mut self, target: NodeId) -> bool {
        if !self.delegated {
            return false;
        }
        let mut default_prevented = false;
        if let Some(head) = self.dom.closest(target, ".ss-sort-head") {
            default_prevented = true;
            self.open_for_handle(head);
            return default_prevented;
        }
        if let Some(menu) = self.menu {
            if !self.dom.contains(menu, target) {
                self.close_menu();
            }
        }
        default_prevented
    }

    fn dispatch_keydown(&mut self, target: NodeId, key: &str) -> bool {
        let mut default_prevented = false;
        if !self.delegated {
            return default_prevented;
        }
        if key == "Escape" && self.menu.is_some() {
            self.close_menu();
            return true;
        }
        if !matches!(key, "Enter" | " " | "Spacebar") {
            return false;
        }
        if let Some(head) = self.dom.closest(target, ".ss-sort-head") {
            default_prevented = true;
            self.open_for_handle(head);
        }
        default_prevented
    }

    fn set_range(&mut self, r1: i32, c1: i32, r2: i32, c2: i32) {
        self.selection = Some(Range::normalized(r1, c1, r2, c2));
    }
}

