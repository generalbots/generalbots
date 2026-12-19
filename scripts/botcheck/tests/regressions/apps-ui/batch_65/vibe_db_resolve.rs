use super::vibe_db_csv::{build_csv, escape_html};
use super::vibe_db_model::{DbModel, Download, Request, RequestKind};
use serde_json::Value;

impl DbModel {
    pub fn resolve_error(&mut self, index: usize, error: &str) {
        let request = match self.requests.get(index) {
            Some(request) => request.clone(),
            None => return,
        };
        match request.kind {
            RequestKind::Load {
                seq,
                table,
                project,
                env,
                page,
            } => {
                let active = seq == self.load_seq
                    && self.mode == "table"
                    && match &self.table {
                        Some(current) => current.name == table,
                        None => false,
                    }
                    && self.same_context(&project, &env, Some(page));
                if !active {
                    return;
                }
                self.ready = false;
                self.update_controls();
                self.grid = format!(
                    "<div class=\"vibe-empty\" role=\"alert\" aria-live=\"assertive\">Load error: {}</div>",
                    escape_html(error)
                );
            }
            RequestKind::Query {
                seq,
                query_seq,
                project,
                env,
            } => {
                let active = seq == self.load_seq
                    && query_seq == self.query_seq
                    && self.mode == "query"
                    && self.same_context(&project, &env, None);
                if !active {
                    return;
                }
                self.query_duration_ms = 1;
                self.query_error = Some(error.to_string());
                self.ready = false;
                self.update_controls();
                self.render_grid();
            }
            RequestKind::SaveCell {
                table,
                env,
                project,
                page,
                key,
                value,
                ..
            } => {
                self.drafts.insert(key, value);
                if self.active_table(&table, &env, &project, page) && self.ready {
                    self.label = format!("save error: {error}");
                }
            }
            RequestKind::ExportAll {
                table,
                project,
                env,
                export_seq,
            } => {
                let active = self.mode == "table"
                    && match &self.table {
                        Some(current) => current.name == table,
                        None => false,
                    }
                    && self.same_context(&project, &env, None)
                    && self.load_seq == export_seq;
                if active {
                    self.label = format!("Export failed: {error}");
                }
            }
        }
    }

    pub fn resolve_request(&mut self, index: usize, payload: &Value) {
        let request = match self.requests.get(index) {
            Some(request) => request.clone(),
            None => return,
        };
        match request.kind {
            RequestKind::Load {
                seq,
                table,
                project,
                env,
                page,
            } => {
                let active = seq == self.load_seq
                    && self.mode == "table"
                    && match &self.table {
                        Some(current) => current.name == table,
                        None => false,
                    }
                    && self.same_context(&project, &env, Some(page));
                if !active {
                    return;
                }
                let columns = payload.get("columns").and_then(Value::as_array);
                if columns.is_none() {
                    self.cols.clear();
                    self.rows.clear();
                    self.total = 0;
                    self.pk = None;
                    self.ready = true;
                    self.update_controls();
                    self.render_grid();
                    return;
                }
                self.cols = match columns {
                    Some(items) => items
                        .iter()
                        .map(|value| match value.as_str() {
                            Some(text) => text.to_string(),
                            None => value.to_string(),
                        })
                        .collect(),
                    None => Vec::new(),
                };
                self.rows = match payload.get("rows").and_then(Value::as_array) {
                    Some(items) => items.clone(),
                    None => Vec::new(),
                };
                self.total = match payload.get("total_rows").and_then(Value::as_u64) {
                    Some(total) => total as usize,
                    None => 0,
                };
                self.pk = match payload.get("pk_column").and_then(Value::as_str) {
                    Some(pk) => Some(pk.to_string()),
                    None => None,
                };
                self.ready = true;
                self.update_controls();
                self.render_grid();
            }
            RequestKind::Query {
                seq,
                query_seq,
                project,
                env,
            } => {
                let active = seq == self.load_seq
                    && query_seq == self.query_seq
                    && self.mode == "query"
                    && self.same_context(&project, &env, None);
                if !active {
                    return;
                }
                self.query_duration_ms = 1;
                let has_error = payload.get("error").is_some();
                let columns = payload.get("columns").and_then(Value::as_array);
                let error_text = match payload.get("error").and_then(Value::as_str) {
                    Some(text) => text.to_string(),
                    None => match payload.get("message").and_then(Value::as_str) {
                        Some(text) => text.to_string(),
                        None => "invalid response".to_string(),
                    },
                };
                let affected = match payload.get("affected_rows").and_then(Value::as_i64) {
                    Some(count) => Some(count),
                    None => payload.get("rows_affected").and_then(Value::as_i64),
                };
                if has_error || columns.is_none() {
                    if let Some(count) = affected {
                        self.query_affected = Some(count);
                        self.query_error = None;
                        self.ready = true;
                    } else {
                        self.query_error = Some(error_text);
                        self.ready = false;
                    }
                    self.update_controls();
                    self.render_grid();
                    return;
                }
                self.cols = match columns {
                    Some(items) => items
                        .iter()
                        .map(|value| match value.as_str() {
                            Some(text) => text.to_string(),
                            None => value.to_string(),
                        })
                        .collect(),
                    None => Vec::new(),
                };
                self.rows = match payload.get("rows").and_then(Value::as_array) {
                    Some(items) => items.clone(),
                    None => Vec::new(),
                };
                self.total = self.rows.len();
                self.query_error = None;
                self.query_affected = None;
                self.ready = true;
                self.update_controls();
                self.render_grid();
            }
            RequestKind::SaveCell {
                table,
                env,
                project,
                page,
                pk,
                col,
                value,
                key,
            } => {
                let success = match payload.get("success").and_then(Value::as_bool) {
                    Some(flag) => flag,
                    None => false,
                };
                if success {
                    self.drafts.remove(&key);
                } else {
                    self.drafts.insert(key, value.clone());
                }
                let current =
                    self.active_table(&table, &env, &project, page) && self.ready;
                if success && current {
                    self.persist_cell(&pk, &col, &value);
                    self.render_grid();
                }
            }
            RequestKind::ExportAll {
                table,
                project,
                env,
                export_seq,
            } => {
                let active = self.mode == "table"
                    && match &self.table {
                        Some(current) => current.name == table,
                        None => false,
                    }
                    && self.same_context(&project, &env, None)
                    && self.load_seq == export_seq;
                if !active {
                    return;
                }
                let columns = match payload.get("columns").and_then(Value::as_array) {
                    Some(items) => items
                        .iter()
                        .map(|value| match value.as_str() {
                            Some(text) => text.to_string(),
                            None => value.to_string(),
                        })
                        .collect::<Vec<_>>(),
                    None => self.cols.clone(),
                };
                let rows = match payload.get("rows").and_then(Value::as_array) {
                    Some(items) => items.clone(),
                    None => Vec::new(),
                };
                let text = build_csv(&columns, &rows);
                self.downloads.push(Download {
                    filename: format!("{table}.csv"),
                    text,
                });
            }
        }
    }

    fn persist_cell(&mut self, pk: &str, col: &str, value: &str) {
        let mut target = None;
        for (index, row) in self.rows.iter().enumerate() {
            if self.pk_value(row) == pk {
                target = Some(index);
                break;
            }
        }
        let row_index = match target {
            Some(index) => index,
            None => return,
        };
        let col_index = self.cols.iter().position(|name| name == col);
        let cell = if value.is_empty() {
            Value::Null
        } else {
            Value::String(value.to_string())
        };
        if let Some(row) = self.rows.get_mut(row_index).and_then(Value::as_object_mut) {
            let fallback = match col_index {
                Some(index) => Some(format!("c{}", index + 1)),
                None => None,
            };
            let has_fallback = match &fallback {
                Some(key) => row.contains_key(key),
                None => false,
            };
            if row.contains_key(col) || !has_fallback {
                row.insert(col.to_string(), cell);
            } else if let Some(key) = fallback {
                row.insert(key, cell);
            }
        }
    }

    pub fn export_csv(&mut self, scope: &str) {
        let scope = if scope == "page" { "page" } else { "all" };
        if self.mode == "query" {
            if self.cols.is_empty() {
                return;
            }
            let text = build_csv(&self.cols, &self.rows);
            self.downloads.push(Download {
                filename: "query.csv".to_string(),
                text,
            });
            return;
        }
        let table_name = match &self.table {
            Some(table) => table.name.clone(),
            None => return,
        };
        if self.cols.is_empty() {
            return;
        }
        let project = self.project_id().to_string();
        let env = self.env.clone();
        let export_seq = self.load_seq;
        if scope == "page" {
            let text = build_csv(&self.cols, &self.rows);
            self.downloads.push(Download {
                filename: format!("{table_name}-page-{}.csv", self.page),
                text,
            });
            return;
        }
        if self.total <= self.rows.len() {
            let text = build_csv(&self.cols, &self.rows);
            self.downloads.push(Download {
                filename: format!("{table_name}.csv"),
                text,
            });
            return;
        }
        self.requests.push(Request {
            endpoint: format!(
                "/api/database/table/{}/data?page=1&page_size=1000",
                table_name
            ),
            method: "GET".to_string(),
            body: None,
            kind: RequestKind::ExportAll {
                table: table_name,
                project,
                env,
                export_seq,
            },
        });
    }
}
