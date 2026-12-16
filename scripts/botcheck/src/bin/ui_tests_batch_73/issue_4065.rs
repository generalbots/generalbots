use super::support::{interpolate, matches};
use std::collections::BTreeMap;

struct Posted {
    url: String,
    body: BTreeMap<String, String>,
}

struct ImportRow {
    row: BTreeMap<String, String>,
    state: String,
}

struct ImportJob {
    table: String,
    accepted: usize,
    failed: usize,
    uncertain: usize,
    pending: usize,
    total: usize,
    rows: Option<Vec<ImportRow>>,
    completed: bool,
    canceled: bool,
    running: bool,
    file_key: Option<String>,
}

struct DatabaseEnv {
    columns: Vec<String>,
    current_table: String,
    job: ImportJob,
    status: String,
    posted: Vec<Posted>,
    hold_first: bool,
    waiting_row: Option<usize>,
    csv: String,
}

fn tr(fallback: &str, params: &[(&str, String)]) -> String {
    interpolate(fallback, params)
}

fn parse_csv(source: &str) -> Result<Vec<Vec<String>>, String> {
    let text = match source.strip_prefix('\u{feff}') {
        Some(value) => value,
        None => source,
    };
    let chars: Vec<char> = text.chars().collect();
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut after_quote = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if quoted {
            if ch == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    quoted = false;
                    after_quote = true;
                }
            } else {
                cell.push(ch);
            }
        } else if ch == '"' && cell.is_empty() {
            quoted = true;
        } else if ch == ',' {
            after_quote = false;
            row.push(cell.clone());
            cell.clear();
        } else if ch == '\r' || ch == '\n' {
            after_quote = false;
            if ch == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(cell.clone());
            cell.clear();
            if row.iter().any(|value| !value.is_empty()) {
                records.push(row.clone());
            }
            row.clear();
        } else {
            if after_quote && !ch.is_whitespace() {
                return Err(format!(
                    "Unexpected content after a quoted CSV field at character {i}."
                ));
            }
            cell.push(ch);
        }
        i += 1;
    }
    if quoted {
        return Err("The CSV contains an unclosed quoted field.".to_string());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        if row.iter().any(|value| !value.is_empty()) {
            records.push(row);
        }
    }
    Ok(records)
}

fn prepare_rows(
    source: &str,
    columns: &[String],
) -> Result<Vec<BTreeMap<String, String>>, String> {
    let records = parse_csv(source)?;
    if records.is_empty() {
        return Err("The CSV is empty.".to_string());
    }
    let headers = records[0].clone();
    let mut seen: Vec<String> = Vec::new();
    for header in &headers {
        let key = header.trim().to_string();
        if key.is_empty() {
            return Err("The CSV contains an empty header.".to_string());
        }
        if seen.contains(&key) {
            return Err(format!("The CSV contains duplicate header: {key}."));
        }
        seen.push(key);
    }
    let mut known: Vec<String> = Vec::new();
    for column in columns {
        known.push(column.clone());
    }
    for header in &headers {
        if !known.is_empty() && !known.contains(header) {
            return Err(format!("Unknown CSV column: {header}."));
        }
    }
    if records.len() == 1 {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for (row_offset, values) in records.iter().enumerate().skip(1) {
        let row_index = row_offset + 1;
        if values.len() != headers.len() {
            return Err(format!(
                "CSV row {} has {} columns; expected {}.",
                row_index + 1,
                values.len(),
                headers.len()
            ));
        }
        let mut row = BTreeMap::new();
        for (idx, header) in headers.iter().enumerate() {
            let value = match values.get(idx) {
                Some(item) => item.clone(),
                None => String::new(),
            };
            row.insert(header.clone(), value);
        }
        result.push(row);
    }
    Ok(result)
}

impl DatabaseEnv {
    fn boot(csv: &str, hold_first: bool) -> Self {
        Self {
            columns: vec!["id".to_string(), "company".to_string(), "city".to_string()],
            current_table: "companies".to_string(),
            job: ImportJob {
                table: "companies".to_string(),
                accepted: 0,
                failed: 0,
                uncertain: 0,
                pending: 0,
                total: 0,
                rows: None,
                completed: false,
                canceled: false,
                running: false,
                file_key: None,
            },
            status: String::new(),
            posted: Vec::new(),
            hold_first,
            waiting_row: None,
            csv: csv.to_string(),
        }
    }

    fn pending_count(&self) -> usize {
        match &self.job.rows {
            Some(rows) => rows
                .iter()
                .filter(|item| item.state == "pending" || item.state == "failed")
                .count(),
            None => self.job.pending,
        }
    }

    fn update_progress(&mut self) {
        self.job.pending = self.pending_count();
        let mut text = tr(
            "Import {file} into {table}: {accepted} accepted, {failed} failed, {pending} pending",
            &[
                ("file", "fixture.csv".to_string()),
                ("table", self.job.table.clone()),
                ("accepted", self.job.accepted.to_string()),
                ("failed", self.job.failed.to_string()),
                ("pending", self.job.pending.to_string()),
            ],
        );
        if self.job.uncertain != 0 {
            text.push_str(&format!(", {} with unknown outcome", self.job.uncertain));
        }
        self.status = format!("{text}.");
    }

    fn process_import(&mut self) {
        if self.job.table.is_empty() || self.job.canceled || self.job.running {
            return;
        }
        self.job.running = true;
        let file_key = format!("fixture.csv:{}:1", self.csv.len());
        if let Some(existing) = &self.job.file_key {
            if existing != &file_key {
                self.job.accepted = 0;
                self.job.failed = 0;
                self.job.uncertain = 0;
                self.job.pending = 0;
                self.job.total = 0;
                self.job.rows = None;
                self.job.completed = false;
                self.job.canceled = false;
            }
        }
        self.job.file_key = Some(file_key);
        self.status = tr(
            "Preparing {file} for {table}…",
            &[
                ("file", "fixture.csv".to_string()),
                ("table", self.job.table.clone()),
            ],
        );
        let csv = self.csv.clone();
        let prepared = prepare_rows(&csv, &self.columns);
        let rows_values = match prepared {
            Ok(values) => values,
            Err(error) => {
                self.status = tr(
                    "Import validation stopped before writing: {error}",
                    &[("error", error)],
                );
                self.job.running = false;
                return;
            }
        };
        if self.job.rows.is_none() {
            let rows: Vec<ImportRow> = rows_values
                .into_iter()
                .map(|row| ImportRow {
                    row,
                    state: "pending".to_string(),
                })
                .collect();
            let total = rows.len();
            if total == 0 {
                self.status = tr(
                    "Import validation stopped before writing: {error}",
                    &[("error", "The CSV has no data rows.".to_string())],
                );
                self.job.running = false;
                return;
            }
            self.job.rows = Some(rows);
            self.job.total = total;
            self.job.accepted = 0;
            self.job.failed = 0;
            self.job.uncertain = 0;
            self.job.pending = total;
        }
        self.update_progress();
        if self.hold_first {
            self.post_first();
            return;
        }
        self.process_rows(0);
        self.finish_job();
    }

    fn post_first(&mut self) {
        let index = match &self.job.rows {
            Some(rows) => match rows.iter().position(|item| item.state == "pending") {
                Some(value) => value,
                None => return,
            },
            None => return,
        };
        let body = match &self.job.rows {
            Some(rows) => match rows.get(index) {
                Some(item) => item.row.clone(),
                None => return,
            },
            None => return,
        };
        self.posted.push(Posted {
            url: format!("/api/database/table/{}/row", self.job.table),
            body,
        });
        self.waiting_row = Some(index);
    }

    fn process_rows(&mut self, start: usize) {
        loop {
            if self.job.canceled {
                break;
            }
            let next_index = match &self.job.rows {
                Some(rows) => rows
                    .iter()
                    .enumerate()
                    .skip(start)
                    .find(|(_, item)| item.state == "pending")
                    .map(|(index, _)| index),
                None => None,
            };
            let index = match next_index {
                Some(value) => value,
                None => break,
            };
            let body = match &self.job.rows {
                Some(rows) => match rows.get(index) {
                    Some(item) => item.row.clone(),
                    None => break,
                },
                None => break,
            };
            let url = format!("/api/database/table/{}/row", self.job.table);
            self.posted.push(Posted { url, body });
            if let Some(rows) = &mut self.job.rows {
                if let Some(item) = rows.get_mut(index) {
                    item.state = "accepted".to_string();
                }
            }
            self.job.accepted += 1;
            self.update_progress();
            self.process_rows(index + 1);
            break;
        }
    }

    fn finish_job(&mut self) {
        if self.job.canceled {
            self.status = tr(
                "Import canceled: {accepted} accepted, {pending} pending in {table}.",
                &[
                    ("accepted", self.job.accepted.to_string()),
                    ("pending", self.job.pending.to_string()),
                    ("table", self.job.table.clone()),
                ],
            );
            self.job.running = false;
            return;
        }
        if self.job.uncertain != 0 {
            self.status.push_str(" Reconcile the unknown outcome before retrying.");
            self.job.running = false;
            return;
        }
        if self.job.pending != 0 || self.job.failed != 0 {
            self.status
                .push_str(" Correct the failed row or retry the remaining rows.");
            self.job.running = false;
            return;
        }
        self.job.completed = true;
        self.status = tr(
            "Imported {count} rows into {table}.",
            &[
                ("count", self.job.accepted.to_string()),
                ("table", self.job.table.clone()),
            ],
        );
        self.hide_import_modal();
        self.job.running = false;
    }

    fn release_first(&mut self) {
        let index = match self.waiting_row.take() {
            Some(value) => value,
            None => return,
        };
        if let Some(rows) = &mut self.job.rows {
            if let Some(item) = rows.get_mut(index) {
                if item.state == "pending" {
                    item.state = "accepted".to_string();
                    self.job.accepted += 1;
                }
            }
        }
        self.update_progress();
        self.process_rows(index + 1);
        self.finish_job();
    }

    fn hide_import_modal(&mut self) {
        if !self.job.completed {
            self.job.canceled = true;
        }
    }

    fn urls_contain(&self, needle: &str) -> bool {
        self.posted.iter().all(|item| item.url.contains(needle))
    }
}

#[test]
fn database_csv_roundtrip_validation_and_job_guards() {
    let csv = "id,company,city\r\n1,\"Acme, Inc.\",\"São Paulo\"\r\n2,\"Quotes \"\"A\"\"\",\"Rio\"\r\n";
    let mut run = DatabaseEnv::boot(csv, false);
    run.process_import();
    assert_eq!(run.posted.len(), 2, "two data rows were submitted");
    let first = match run.posted.first() {
        Some(value) => value,
        None => {
            assert!(false, "first row posted");
            return;
        }
    };
    assert!(
        first.body.get("company").map(String::as_str) == Some("Acme, Inc."),
        "a quoted comma stays inside company"
    );
    assert!(
        first.body.get("city").map(String::as_str) == Some("São Paulo"),
        "the city column did not shift"
    );
    assert_eq!(
        run.posted.get(1).and_then(|item| item.body.get("company")).map(String::as_str),
        Some("Quotes \"A\""),
        "doubled quotes become one literal quote"
    );
    assert!(
        run.posted.iter().all(|row| row.body.len() == 3),
        "every submitted row has exactly the three header columns"
    );
    assert!(
        run.status.contains("Imported 2 rows"),
        "success reports two imported rows"
    );

    let mut malformed = DatabaseEnv::boot("id,company,city\r\n1,\"Acme, Inc.\"\r\n", false);
    malformed.process_import();
    assert_eq!(malformed.posted.len(), 0, "a malformed row submits nothing");
    assert!(
        matches(&malformed.status, r"2 columns; expected 3"),
        "the validation error names the column mismatch"
    );

    let two_rows = "id,company,city\r\n1,\"Acme, Inc.\",\"São Paulo\"\r\n2,\"Quotes \"\"A\"\"\",\"Rio\"\r\n";
    let mut running = DatabaseEnv::boot(two_rows, true);
    running.process_import();
    assert_eq!(running.posted.len(), 1, "the first row request is in flight");
    running.process_import();
    assert_eq!(
        running.posted.len(),
        1,
        "a second Import click adds no writer while the job is running"
    );
    running.release_first();
    assert_eq!(
        running.posted.len(),
        2,
        "the batch completes with two attempts, not four"
    );
    assert!(
        running.urls_contain("/table/companies/row"),
        "every attempt still targets the job's own table"
    );

    let three_rows = "id,company,city\r\n1,\"A1\",\"X\"\r\n2,\"A2\",\"Y\"\r\n3,\"A3\",\"Z\"\r\n";
    let mut canceled = DatabaseEnv::boot(three_rows, true);
    canceled.process_import();
    assert!(
        canceled.posted.len() == 1 && canceled.urls_contain("/table/companies/row"),
        "the first row targets Alpha"
    );
    assert!(
        canceled.posted.get(0).map(|item| item.url.contains("/table/companies/row")) == Some(true),
        "first row targets companies"
    );
    canceled.hide_import_modal();
    canceled.current_table = "Beta".to_string();
    canceled.release_first();
    assert_eq!(
        canceled.posted.len(),
        1,
        "cancel stops the remaining rows"
    );
    assert!(
        canceled.urls_contain("/table/companies/row"),
        "no later row is redirected to the newly selected table"
    );
    assert!(
        matches(&canceled.status, r"(?i)canceled"),
        "the status says the import was canceled"
    );
    let _ = canceled.current_table;
}
