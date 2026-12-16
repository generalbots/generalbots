use super::vibe_db_model::{draft_key, DbModel};
use serde_json::Value;

impl DbModel {
    pub(crate) fn render_grid(&mut self) {
        let query_mode = self.mode == "query";
        if query_mode {
            let mut heading = "Query result".to_string();
            if self.query_error.is_some() {
                heading.push_str(" — failed");
            } else if let Some(count) = self.query_affected {
                heading.push_str(&format!(" — {count} rows affected"));
            } else {
                heading.push_str(&format!(
                    " — {} cols · {} ms",
                    self.cols.len(),
                    self.query_duration_ms
                ));
            }
            self.label = heading;
        } else if let Some(table) = &self.table {
            self.label = format!("{} — {} cols", table.name, self.cols.len());
        } else {
            self.label = "no table selected".to_string();
        }
        if query_mode && self.query_error.is_some() {
            let detail = match &self.query_error {
                Some(text) => text.clone(),
                None => String::new(),
            };
            self.grid = format!(
                "<div class=\"vibe-empty\" role=\"alert\" aria-live=\"assertive\">Query error: {}</div>",
                escape_html(&detail)
            );
            return;
        }
        if query_mode && self.query_affected.is_some() {
            let count = match self.query_affected {
                Some(value) => value,
                None => 0,
            };
            self.grid = format!(
                "<div class=\"vibe-empty\" role=\"status\" aria-live=\"polite\">{} rows affected</div>",
                count
            );
            return;
        }
        if self.cols.is_empty() {
            let message = if query_mode {
                "Query returned no rows."
            } else {
                "No data."
            };
            self.grid = format!("<div class=\"vibe-empty\">{message}</div>");
            return;
        }
        if query_mode && self.rows.is_empty() {
            self.grid =
                "<div class=\"vibe-empty\">Query returned no rows.</div>".to_string();
            return;
        }
        let can_edit = !query_mode && self.ready && self.table.is_some();
        let table_name = match &self.table {
            Some(table) => table.name.clone(),
            None => String::new(),
        };
        let mut html =
            "<table class=\"vibe-table\"><thead><tr><th>#</th>".to_string();
        for col in &self.cols {
            html.push_str(&format!("<th>{}</th>", escape_html(col)));
        }
        if query_mode {
            html.push_str("</tr></thead><tbody>");
        } else {
            html.push_str("<th></th></tr></thead><tbody>");
        }
        let rows = self.rows.clone();
        for (row_index, row) in rows.iter().enumerate() {
            let number =
                (self.page.saturating_sub(1)) * self.page_size + row_index + 1;
            html.push_str(&format!("<tr><td>{number}</td>"));
            for (col_index, col) in self.cols.iter().enumerate() {
                let value = cell_value(row, col, col_index);
                if query_mode {
                    let text = if value.is_null() {
                        "NULL".to_string()
                    } else {
                        display_value(&value)
                    };
                    html.push_str(&format!("<td>{}</td>", escape_html(&text)));
                    continue;
                }
                let pk = self.pk_value(row);
                let key = draft_key(
                    &table_name,
                    &self.env,
                    self.project_id(),
                    &pk,
                    col,
                );
                let draft = self.drafts.get(&key);
                let display = if value.is_null() {
                    String::new()
                } else {
                    display_value(&value)
                };
                let current = match draft {
                    Some(text) => text.clone(),
                    None => display.clone(),
                };
                let disabled = if can_edit { "" } else { "disabled " };
                html.push_str(&format!(
                    "<td><input class='vibe-input vibe-cell' data-col='{}' data-pk='{}' data-orig='{}' data-orig-null='{}' data-table='{}' data-env='{}' data-project='{}' data-page='{}' data-mode='table' value='{}' {}></td>",
                    escape_html(col),
                    escape_html(&pk),
                    escape_html(&display),
                    if value.is_null() { "1" } else { "0" },
                    escape_html(&table_name),
                    escape_html(&self.env),
                    escape_html(self.project_id()),
                    self.page,
                    escape_html(&current),
                    disabled
                ));
            }
            if !query_mode {
                let disabled = if can_edit { "" } else { "disabled " };
                html.push_str(&format!(
                    "<td><button class='vibe-btn vibe-del-btn' title='Delete row' {}>trash</button></td>",
                    disabled
                ));
            }
            html.push_str("</tr>");
        }
        html.push_str("</tbody></table>");
        self.grid = html;
    }

    pub fn pk_value(&self, row: &Value) -> String {
        let pk = match &self.pk {
            Some(name) if self.cols.iter().any(|col| col == name) => name.clone(),
            _ => match self.cols.first() {
                Some(name) => name.clone(),
                None => return String::new(),
            },
        };
        let index = match self.cols.iter().position(|col| col == &pk) {
            Some(index) => index,
            None => 0,
        };
        let mut value = cell_value(row, &pk, index);
        if value.is_null() && index != 0 {
            if let Some(first) = self.cols.first() {
                value = cell_value(row, first, 0);
            }
        }
        if value.is_null() {
            String::new()
        } else {
            display_value(&value)
        }
    }
}

pub(crate) fn cell_value(row: &Value, col: &str, index: usize) -> Value {
    let object = match row.as_object() {
        Some(object) => object,
        None => return Value::Null,
    };
    if let Some(value) = object.get(col) {
        return value.clone();
    }
    let fallback = format!("c{}", index + 1);
    match object.get(&fallback) {
        Some(value) => value.clone(),
        None => Value::Null,
    }
}

pub(crate) fn display_value(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "true" } else { "false" }.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        other => match serde_json::to_string(other) {
            Ok(text) => text,
            Err(_) => String::new(),
        },
    }
}

pub(crate) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&#39;")
}

fn csv_quote(value: &Value) -> String {
    format!("\"{}\"", display_value(value).replace('"', "\"\""))
}

pub fn build_csv(cols: &[String], rows: &[Value]) -> String {
    let mut lines = Vec::new();
    let header = cols
        .iter()
        .map(|col| csv_quote(&Value::String(col.clone())))
        .collect::<Vec<_>>()
        .join(",");
    lines.push(header);
    for row in rows {
        let line = cols
            .iter()
            .enumerate()
            .map(|(index, col)| {
                csv_quote(&cell_value(row, col, index))
            })
            .collect::<Vec<_>>()
            .join(",");
        lines.push(line);
    }
    lines.join("\n")
}

pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let chars = text.chars().collect::<Vec<_>>();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if quoted {
            if ch == '"' && index + 1 < chars.len() && chars[index + 1] == '"' {
                field.push('"');
                index += 1;
            } else if ch == '"' {
                quoted = false;
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            quoted = true;
        } else if ch == ',' {
            row.push(std::mem::take(&mut field));
        } else if ch == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(ch);
        }
        index += 1;
    }
    row.push(field);
    rows.push(row);
    rows
}

