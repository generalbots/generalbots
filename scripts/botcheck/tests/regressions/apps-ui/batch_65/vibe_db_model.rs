use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct TableInfo {
    pub name: String,
    pub row_count: i64,
}

#[derive(Clone, Debug)]
pub struct CellInput {
    pub table: String,
    pub env: String,
    pub project: String,
    pub col: String,
    pub pk: String,
    pub orig: String,
    pub orig_null: bool,
    pub mode: Option<String>,
    pub page: Option<usize>,
    pub value: String,
}

#[derive(Clone, Debug)]
pub enum RequestKind {
    Load {
        seq: u64,
        table: String,
        project: String,
        env: String,
        page: usize,
    },
    Query {
        seq: u64,
        query_seq: u64,
        project: String,
        env: String,
    },
    SaveCell {
        table: String,
        env: String,
        project: String,
        page: Option<usize>,
        pk: String,
        col: String,
        value: String,
        key: String,
    },
    ExportAll {
        table: String,
        project: String,
        env: String,
        export_seq: u64,
    },
}

#[derive(Clone, Debug)]
pub struct Request {
    pub endpoint: String,
    pub method: String,
    pub body: Option<Value>,
    pub kind: RequestKind,
}

#[derive(Clone, Debug)]
pub struct Download {
    pub filename: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct TableListRow {
    pub name: String,
    pub html: String,
}

pub struct DbModel {
    pub env: String,
    pub tables: Vec<TableInfo>,
    pub table: Option<TableInfo>,
    pub page: usize,
    pub page_size: usize,
    pub cols: Vec<String>,
    pub rows: Vec<Value>,
    pub pk: Option<String>,
    pub mode: String,
    pub ready: bool,
    pub load_seq: u64,
    pub query_seq: u64,
    pub query_duration_ms: u64,
    pub query_affected: Option<i64>,
    pub query_error: Option<String>,
    pub total: usize,
    pub drafts: BTreeMap<String, String>,
    pub requests: Vec<Request>,
    pub downloads: Vec<Download>,
    pub label: String,
    pub grid: String,
    pub insert_disabled: bool,
    pub export_disabled: bool,
    pub export_page_disabled: bool,
    pub table_list_rows: Vec<TableListRow>,
}

impl DbModel {
    pub fn new() -> Self {
        Self {
            env: "production".to_string(),
            tables: Vec::new(),
            table: None,
            page: 1,
            page_size: 100,
            cols: Vec::new(),
            rows: Vec::new(),
            pk: None,
            mode: "table".to_string(),
            ready: false,
            load_seq: 0,
            query_seq: 0,
            query_duration_ms: 0,
            query_affected: None,
            query_error: None,
            total: 0,
            drafts: BTreeMap::new(),
            requests: Vec::new(),
            downloads: Vec::new(),
            label: String::new(),
            grid: String::new(),
            insert_disabled: false,
            export_disabled: false,
            export_page_disabled: false,
            table_list_rows: Vec::new(),
        }
    }

    pub fn project_id(&self) -> &str {
        "project-1"
    }

    pub fn clear_downloads(&mut self) {
        self.downloads.clear();
    }

    pub(crate) fn same_context(&self, project: &str, env: &str, page: Option<usize>) -> bool {
        self.project_id() == project
            && self.env == env
            && match page {
                Some(expected) => self.page == expected,
                None => true,
            }
    }

    pub(crate) fn active_table(
        &self,
        name: &str,
        env: &str,
        project: &str,
        page: Option<usize>,
    ) -> bool {
        self.mode == "table"
            && match &self.table {
                Some(table) => table.name == name,
                None => false,
            }
            && self.same_context(project, env, page)
    }

    pub(crate) fn update_controls(&mut self) {
        let table_mode = self.mode == "table" && self.table.is_some() && self.ready;
        self.insert_disabled = !table_mode;
        self.export_page_disabled =
            self.mode == "query" || (self.mode == "table" && !self.ready);
        self.export_disabled = if self.mode == "table" {
            self.table.is_none()
        } else {
            false
        };
    }

    pub fn load_table_data(&mut self) {
        let table = match &self.table {
            Some(table) if self.mode == "table" => table.clone(),
            _ => return,
        };
        self.load_seq += 1;
        let seq = self.load_seq;
        self.ready = false;
        self.query_error = None;
        self.query_affected = None;
        self.update_controls();
        self.label = format!("{} — loading…", table.name);
        self.grid = format!(
            "<div class=\"vibe-empty\" role=\"status\" aria-live=\"polite\">Loading {}...</div>",
            table.name
        );
        let endpoint = format!(
            "/api/database/table/{}/data?page={}&page_size={}",
            table.name, self.page, self.page_size
        );
        self.requests.push(Request {
            endpoint,
            method: "GET".to_string(),
            body: None,
            kind: RequestKind::Load {
                seq,
                table: table.name,
                project: self.project_id().to_string(),
                env: self.env.clone(),
                page: self.page,
            },
        });
    }

    pub fn run_query(&mut self, sql: &str) {
        let text = sql.trim();
        if text.is_empty() {
            return;
        }
        self.load_seq += 1;
        self.query_seq += 1;
        let seq = self.load_seq;
        let qseq = self.query_seq;
        self.mode = "query".to_string();
        self.table = None;
        self.ready = false;
        self.cols.clear();
        self.rows.clear();
        self.total = 0;
        self.pk = None;
        self.page = 1;
        self.query_error = None;
        self.query_affected = None;
        self.query_duration_ms = 0;
        self.update_controls();
        self.grid = "<div class=\"vibe-empty\" role=\"status\" aria-live=\"polite\">Running query...</div>"
            .to_string();
        self.requests.push(Request {
            endpoint: "/api/database/query".to_string(),
            method: "POST".to_string(),
            body: Some(json!({ "query": text })),
            kind: RequestKind::Query {
                seq,
                query_seq: qseq,
                project: self.project_id().to_string(),
                env: self.env.clone(),
            },
        });
    }

    pub fn delete_row(&mut self, _row: &Value) {
        if self.mode != "table" || self.table.is_none() || !self.ready {
            return;
        }
    }

    pub fn insert_row(&mut self) {
        if self.mode != "table" || self.table.is_none() || !self.ready {
            return;
        }
    }

    pub fn save_cell(&mut self, input: &CellInput) {
        if let Some(mode) = &input.mode {
            if mode != "table" {
                return;
            }
        }
        if input.table.is_empty() {
            return;
        }
        let unchanged = if input.orig_null {
            input.value.is_empty()
        } else {
            input.value == input.orig
        };
        if unchanged {
            return;
        }
        let key = draft_key(
            &input.table,
            &input.env,
            &input.project,
            &input.pk,
            &input.col,
        );
        let active = self.active_table(
            &input.table,
            &input.env,
            &input.project,
            input.page,
        ) && self.ready;
        if !active {
            if input.value != input.orig {
                self.drafts.insert(key, input.value.clone());
            } else {
                self.drafts.remove(&key);
            }
            return;
        }
        let body_value = if input.value.is_empty() {
            Value::Null
        } else {
            Value::String(input.value.clone())
        };
        self.requests.push(Request {
            endpoint: format!(
                "/api/database/table/{}/row/{}",
                input.table, input.pk
            ),
            method: "PUT".to_string(),
            body: Some(json!({ "column": input.col, "value": body_value })),
            kind: RequestKind::SaveCell {
                table: input.table.clone(),
                env: input.env.clone(),
                project: input.project.clone(),
                page: input.page,
                pk: input.pk.clone(),
                col: input.col.clone(),
                value: input.value.clone(),
                key,
            },
        });
    }

    pub fn render_table_list(&mut self) {
        self.table_list_rows = self
            .tables
            .iter()
            .map(|table| TableListRow {
                name: table.name.clone(),
                html: format!(
                    "<span>🗄️ {}</span><span class=\"meta\">{} rows</span>",
                    table.name, table.row_count
                ),
            })
            .collect();
    }

    pub fn click_table_row(&mut self, index: usize) {
        let table = match self.tables.get(index) {
            Some(table) => table.clone(),
            None => return,
        };
        self.mode = "table".to_string();
        self.table = Some(table);
        self.page = 1;
        self.ready = false;
        self.cols.clear();
        self.rows.clear();
        self.total = 0;
        self.pk = None;
        self.query_error = None;
        self.query_affected = None;
        self.render_table_list();
        self.load_table_data();
    }
}

pub fn draft_key(table: &str, env: &str, project: &str, pk: &str, col: &str) -> String {
    format!("{table}\u{1}{env}\u{1}{project}\u{1}{pk}\u{1}{col}")
}
