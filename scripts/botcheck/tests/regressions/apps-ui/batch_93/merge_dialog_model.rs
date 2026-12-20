use super::forms_controls::Control;
use super::forms_merge::{
    auto_map, merge_run, parse_csv, to_records, validate_headers,
};
use std::collections::BTreeMap;

pub struct MergeDialog {
    pub controls: Vec<Control>,
    pub records: Vec<BTreeMap<String, String>>,
    pub headers: Vec<String>,
    pub mapping: BTreeMap<String, String>,
    pub record_index: i64,
    pub merged: String,
    pub source: String,
    pub status: String,
    pub bar: String,
    pub record_text: String,
    pub result: String,
    pub map_columns: Vec<String>,
    pub button_id: usize,
    pub load_listeners: usize,
    pub backdrop_count: usize,
    pub keydown_count: usize,
    pub upload_type: &'static str,
    pub upload_accept: &'static str,
    pub source_mounted: bool,
    pub load_mounted: bool,
}

impl MergeDialog {
    pub fn open(controls: Vec<Control>) -> Self {
        let mut dialog = Self {
            controls,
            records: Vec::new(),
            headers: Vec::new(),
            mapping: BTreeMap::new(),
            record_index: 0,
            merged: String::new(),
            source: String::new(),
            status: String::new(),
            bar: String::new(),
            record_text: String::new(),
            result: String::new(),
            map_columns: Vec::new(),
            button_id: 0,
            load_listeners: 0,
            backdrop_count: 0,
            keydown_count: 0,
            upload_type: "file",
            upload_accept: ".csv,text/csv,text/plain",
            source_mounted: true,
            load_mounted: true,
        };
        dialog.mount();
        dialog.refresh_record();
        dialog
    }

    fn mount(&mut self) {
        self.button_id += 1;
        self.load_listeners = 1;
        self.backdrop_count = 1;
        self.keydown_count += 1;
    }

    pub fn close(&mut self) {
        self.backdrop_count = 0;
    }

    pub fn reopen(&mut self) {
        self.records.clear();
        self.headers.clear();
        self.mapping.clear();
        self.record_index = 0;
        self.merged.clear();
        self.source.clear();
        self.status.clear();
        self.bar.clear();
        self.record_text.clear();
        self.result.clear();
        self.map_columns.clear();
        self.mount();
        self.refresh_record();
    }

    fn clear_preview(&mut self) {
        self.record_index = 0;
        self.merged.clear();
        self.result.clear();
        self.record_text.clear();
        self.bar.clear();
        self.map_columns.clear();
    }

    fn reject(&mut self, key: &str) {
        self.records.clear();
        self.headers.clear();
        self.clear_preview();
        self.mapping.clear();
        self.status = if key == "docs-forms-merge-read-error" {
            "Could not read the file. Paste the CSV text instead.".to_string()
        } else {
            "Could not read this CSV. Check the header row.".to_string()
        };
    }

    pub fn load(&mut self) -> bool {
        self.merged.clear();
        self.result.clear();
        let parsed = parse_csv(&self.source);
        if validate_headers(&parsed.headers).is_err() {
            self.reject("docs-forms-merge-invalid");
            return false;
        }
        self.records = to_records(&parsed);
        self.headers = parsed.headers;
        self.map_columns = self.headers.clone();
        self.mapping = auto_map(&self.headers, &self.controls);
        self.refresh_record();
        self.status = format!("{} records loaded", self.records.len());
        true
    }

    pub fn upload(&mut self, text: Option<&str>) {
        match text {
            Some(text) => {
                self.source = text.to_string();
                self.load();
            }
            None => self.reject("docs-forms-merge-read-error"),
        }
    }

    fn record_line(&self, record: &BTreeMap<String, String>, field: &Control) -> String {
        let mut header: Option<String> = None;
        for (name, mapped) in &self.mapping {
            if mapped == &field.id {
                header = Some(name.clone());
                break;
            }
        }
        let value = match header {
            Some(name) => match record.get(&name) {
                Some(value) => value.clone(),
                None => String::new(),
            },
            None => String::new(),
        };
        let label = if field.label.is_empty() {
            field.id.clone()
        } else {
            field.label.clone()
        };
        format!("{label}: {value}")
    }

    fn refresh_record(&mut self) {
        if self.records.is_empty() {
            self.record_index = 0;
            self.bar = "No data rows to merge".to_string();
            self.record_text.clear();
            return;
        }
        let max = self.records.len() as i64 - 1;
        let position = self.record_index.clamp(0, max);
        self.record_index = position;
        self.bar = format!("Record {} of {}", position + 1, self.records.len());
        let record = self.records[position as usize].clone();
        let lines: Vec<String> = self
            .controls
            .iter()
            .map(|field| self.record_line(&record, field))
            .collect();
        self.record_text = lines.join("\n");
    }

    pub fn next(&mut self) {
        if !self.records.is_empty() {
            let max = self.records.len() as i64 - 1;
            self.record_index = (self.record_index + 1).min(max);
        }
        self.refresh_record();
    }

    pub fn prev(&mut self) {
        self.record_index = self.record_index.saturating_sub(1).max(0);
        self.refresh_record();
    }

    pub fn run(&mut self) {
        if self.records.is_empty() {
            self.status = "No data rows to merge".to_string();
            return;
        }
        let outcome = merge_run(&self.records, &self.controls, &self.mapping);
        self.result = outcome.text.clone();
        self.merged = outcome.text;
        if outcome.missing.is_empty() {
            self.status = "Combined document preview".to_string();
        } else {
            self.status = format!("Required field is empty: {}", outcome.missing[0].label);
        }
    }
}
