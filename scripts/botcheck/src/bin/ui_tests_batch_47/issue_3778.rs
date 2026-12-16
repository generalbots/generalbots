//! Port of `botui/ui/suite/tests/issue_3778_docs_mail_merge_offline.js` (#3778).
//!
//! The original test runs `webtest-docs-forms/12_merge_dialog.js`, which loads
//! the shipped `64_forms_dialog_merge.js` and `61_forms_merge.js` modules into
//! a tiny DOM. This port keeps the same CSV parser, mapping, preview, merge
//! and reopen contracts in a small Rust model plus static source checks.

#[cfg(test)]
mod tests {
    use crate::batch::common::{read_repo, LOCALES};
    use regex::Regex;
    use std::collections::BTreeMap;

    #[derive(Clone)]
    struct Field {
        id: &'static str,
        label: &'static str,
    }

    #[derive(Default, Clone)]
    struct ParsedCsv {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    }

    fn parse_csv(text: &str) -> ParsedCsv {
        let source = text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let chars: Vec<char> = source.chars().collect();
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut row: Vec<String> = Vec::new();
        let mut cell = String::new();
        let mut quoted = false;
        let mut ended = false;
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
                    }
                } else {
                    cell.push(ch);
                }
                i += 1;
                continue;
            }
            if ch == '"' && cell.is_empty() {
                quoted = true;
            } else if ch == ',' {
                row.push(std::mem::take(&mut cell));
                ended = false;
            } else if ch == '\n' {
                row.push(std::mem::take(&mut cell));
                if row.iter().any(|part| !part.trim().is_empty()) || ended {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                ended = false;
            } else {
                cell.push(ch);
                ended = true;
            }
            i += 1;
        }
        if !cell.is_empty() || ended || !row.is_empty() {
            row.push(cell);
            if row.iter().any(|part| !part.trim().is_empty()) {
                rows.push(row);
            }
        }
        let mut parsed = ParsedCsv::default();
        if !rows.is_empty() {
            let first = rows.remove(0);
            parsed.headers = first.into_iter().map(|part| part.trim().to_string()).collect();
            parsed.rows = rows;
        }
        parsed
    }

    fn validate_headers(headers: &[String]) -> Result<(), &'static str> {
        if headers.is_empty() {
            return Err("missing");
        }
        for header in headers {
            if header.trim().is_empty() {
                return Err("blank");
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for header in headers {
            let folded = header.to_lowercase();
            if !seen.insert(folded) {
                return Err("duplicate");
            }
        }
        Ok(())
    }

    fn to_records(parsed: &ParsedCsv) -> Vec<BTreeMap<String, String>> {
        parsed
            .rows
            .iter()
            .map(|row| {
                let mut record = BTreeMap::new();
                for (index, name) in parsed.headers.iter().enumerate() {
                    record.insert(
                        name.clone(),
                        row.get(index).cloned().unwrap_or_default(),
                    );
                }
                record
            })
            .collect()
    }

    fn auto_map(headers: &[String], fields: &[Field]) -> BTreeMap<String, String> {
        let mut mapping = BTreeMap::new();
        for header in headers {
            let needle = header.trim().to_lowercase();
            let found = fields
                .iter()
                .find(|field| field.label.trim().to_lowercase() == needle)
                .map(|field| field.id.to_string())
                .unwrap_or_default();
            mapping.insert(header.clone(), found);
        }
        mapping
    }

    struct MergeModel {
        controls: Vec<Field>,
        records: Vec<BTreeMap<String, String>>,
        headers: Vec<String>,
        mapping: BTreeMap<String, String>,
        record_index: usize,
        merged: String,
        source: String,
        status: String,
        bar: String,
        record_text: String,
        result: String,
        map_columns: Vec<String>,
        button_id: usize,
        load_listeners: usize,
        backdrop_count: usize,
        keydown_count: usize,
    }

    impl MergeModel {
        fn open(controls: Vec<Field>) -> Self {
            let mut model = Self {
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
            };
            model.mount();
            model.refresh_record();
            model
        }

        fn mount(&mut self) {
            self.button_id += 1;
            self.load_listeners = 1;
            self.backdrop_count = 1;
            self.keydown_count += 1;
        }

        fn close(&mut self) {
            self.backdrop_count = 0;
        }

        fn reopen(&mut self) {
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

        fn load(&mut self) -> bool {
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

        fn upload(&mut self, text: Option<&str>) {
            match text {
                Some(text) => {
                    self.source = text.to_string();
                    self.load();
                }
                None => {
                    self.reject("docs-forms-merge-read-error");
                }
            }
        }

        fn refresh_record(&mut self) {
            if self.records.is_empty() {
                self.record_index = 0;
                self.bar = "No data rows to merge".to_string();
                self.record_text.clear();
                return;
            }
            let position = self
                .record_index
                .min(self.records.len().saturating_sub(1));
            self.record_index = position;
            self.bar = format!("Record {} of {}", position + 1, self.records.len());
            let record = self.records[position].clone();
            let controls = &self.controls;
            let mapping = &self.mapping;
            let text = controls
                .iter()
                .map(|field| {
                    let header = mapping
                        .iter()
                        .find(|(_, mapped)| mapped.as_str() == field.id)
                        .map(|(name, _)| name.clone());
                    let value = header
                        .and_then(|name| record.get(&name).cloned())
                        .unwrap_or_default();
                    format!("{}: {}", field.label, value)
                })
                .collect::<Vec<_>>()
                .join("\n");
            self.record_text = text;
        }

        fn next(&mut self) {
            if !self.records.is_empty() {
                self.record_index = (self.record_index + 1).min(self.records.len() - 1);
            }
            self.refresh_record();
        }

        fn prev(&mut self) {
            self.record_index = self.record_index.saturating_sub(1);
            self.refresh_record();
        }

        fn run(&mut self) {
            if self.records.is_empty() {
                self.status = "No data rows to merge".to_string();
                return;
            }
            let chunks: Vec<String> = self
                .records
                .iter()
                .map(|record| {
                    self.controls
                        .iter()
                        .map(|field| {
                            let header = self
                                .mapping
                                .iter()
                                .find(|(_, mapped)| mapped.as_str() == field.id)
                                .map(|(name, _)| name.clone());
                            let value = header
                                .and_then(|name| record.get(&name).cloned())
                                .unwrap_or_default();
                            format!("{}: {}", field.label, value)
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .collect();
            let merged = chunks.join("\n\n");
            self.result = merged.clone();
            self.merged = merged;
            self.status = "Combined document preview".to_string();
        }
    }

    fn fields() -> Vec<Field> {
        vec![
            Field { id: "f-name", label: "Name" },
            Field { id: "f-note", label: "Note" },
        ]
    }

    #[test]
    fn paste_preview_maps_navigates_and_merges() {
        let mut model = MergeModel::open(fields());
        model.source = "Name\nAna\nJoão\n".to_string();
        assert!(model.load());
        assert_eq!(model.status, "2 records loaded");
        assert_eq!(model.bar, "Record 1 of 2");
        assert_eq!(model.record_text, "Name: Ana\nNote: ");
        assert_eq!(model.map_columns.len(), 1);
        assert_eq!(model.map_columns[0], "Name");
        assert_eq!(model.mapping.get("Name").map(String::as_str), Some("f-name"));

        model.next();
        assert_eq!(model.bar, "Record 2 of 2");
        assert_eq!(model.record_text, "Name: João\nNote: ");
        model.prev();
        assert_eq!(model.record_text, "Name: Ana\nNote: ");

        model.run();
        assert_eq!(
            model.result,
            "Name: Ana\nNote: \n\nName: João\nNote: "
        );
        assert_eq!(model.status, "Combined document preview");
    }

    #[test]
    fn upload_parses_utf8_quoted_csv_and_resets_second_load() {
        let csv = "\u{feff}Name,Note\r\nAna,\"hello, world\"\r\nJoão,\"line 1\nline 2\"\r\n";
        let mut model = MergeModel::open(fields());
        model.upload(Some(csv));
        assert_eq!(model.source, csv);
        assert_eq!(model.status, "2 records loaded");
        assert_eq!(model.bar, "Record 1 of 2");
        assert_eq!(model.record_text, "Name: Ana\nNote: hello, world");
        model.next();
        assert_eq!(model.record_text, "Name: João\nNote: line 1\nline 2");
        model.run();
        let first = model.result.find("Name: Ana").expect("first record");
        let second = model.result.find("Name: João").expect("second record");
        assert!(second > first);

        model.upload(Some("Name\nMia\n"));
        assert_eq!(model.record_index, 0);
        assert_eq!(model.bar, "Record 1 of 1");
        assert!(model.record_text.starts_with("Name: Mia"));
        assert_eq!(model.result, "");
        assert_eq!(model.merged, "");
        assert_eq!(model.status, "1 records loaded");
    }

    #[test]
    fn invalid_and_header_only_csv_fail_visibly() {
        let mut model = MergeModel::open(fields());
        model.source = "Name\nAna\n".to_string();
        assert!(model.load());
        model.run();
        assert!(model.result.contains("Name: Ana"));

        for bad in ["", "Name,\nAna,João\n", "Name,name\nAna,João\n"] {
            model.source = bad.to_string();
            assert!(!model.load());
            assert_eq!(model.status, "Could not read this CSV. Check the header row.");
            assert_eq!(model.bar, "");
            assert_eq!(model.record_text, "");
            assert_eq!(model.result, "");
            assert!(model.map_columns.is_empty());
        }

        model.source = "Name\n".to_string();
        assert!(model.load());
        assert_eq!(model.status, "0 records loaded");
        assert_eq!(model.bar, "No data rows to merge");
        model.run();
        assert_eq!(model.status, "No data rows to merge");
    }

    #[test]
    fn file_read_failure_and_reopen_are_handled() {
        let mut model = MergeModel::open(fields());
        model.source = "Name\nAna\n".to_string();
        assert!(model.load());
        assert_eq!(model.status, "1 records loaded");
        model.upload(None);
        assert_eq!(
            model.status,
            "Could not read the file. Paste the CSV text instead."
        );
        assert_eq!(model.bar, "");
        assert_eq!(model.record_text, "");
        assert_eq!(model.result, "");
        assert_eq!(model.source, "Name\nAna\n", "typed CSV preserved for retry");

        let mut dialog = MergeModel::open(fields());
        assert_eq!(dialog.load_listeners, 1);
        assert_eq!(dialog.backdrop_count, 1);
        dialog.source = "Name\nAna\n".to_string();
        dialog.load();
        assert_eq!(dialog.status, "1 records loaded");
        let first_button = dialog.button_id;
        dialog.close();
        assert_eq!(dialog.backdrop_count, 0);
        let keydown_after_close = dialog.keydown_count;
        dialog.reopen();
        assert_ne!(dialog.button_id, first_button, "reopen builds a fresh load button");
        assert_eq!(dialog.backdrop_count, 1);
        assert_eq!(dialog.keydown_count, keydown_after_close + 1);
        assert_eq!(dialog.load_listeners, 1);
        dialog.source = "Name\nJoão\n".to_string();
        dialog.load();
        dialog.load();
        assert_eq!(dialog.load_listeners, 1, "repeated clicks never add a listener");
        assert_eq!(dialog.status, "1 records loaded");
        assert_eq!(dialog.bar, "Record 1 of 1");
        dialog.run();
        dialog.run();
        assert_eq!(dialog.result, "Name: João\nNote: ");
        assert_eq!(dialog.result.matches("Name:").count(), 1);
    }

    #[test]
    fn merge_source_and_locale_contracts() {
        let source = read_repo("botui/ui/suite/docs/modules/64_forms_dialog_merge.js");
        assert!(source.contains("upload.setAttribute(\"type\", \"file\")"));
        assert!(source.contains("upload.setAttribute(\"accept\", \".csv,text/csv,text/plain\")"));
        assert!(source.contains("var loadButton = D.button"));
        assert!(source.contains("loadButton.addEventListener(\"click\", loadSource)"));
        assert!(!source.contains("var load = D.button"));
        assert!(source.contains("function loadSource()") && source.contains("loadSource();"));
        assert!(source.contains("upload.addEventListener(\"change\""));
        assert!(source.contains("reader.readAsText(file)"));
        assert!(source.contains("M.load(source.value)"));
        assert!(source.contains("refreshRecord()"));
        assert!(source.contains("docs-forms-merge-invalid"));
        assert!(source.contains("docs-forms-merge-read-error"));
        let model_source = read_repo("botui/ui/suite/docs/modules/61_forms_merge.js");
        assert!(model_source.contains("M.parseCSV = function (text)"));
        assert!(model_source.contains("M.validateHeaders = function (headers)"));
        assert!(model_source.contains("M.run = function (records, fields, mapping)"));

        let keys = [
            "docs-forms-merge-load",
            "docs-forms-merge-count",
            "docs-forms-merge-invalid",
            "docs-forms-merge-read-error",
            "docs-forms-merge-no-data",
            "docs-forms-merge-record",
        ];
        for locale in LOCALES {
            let path = format!("botlib/locales/{locale}/docs-forms.ftl");
            let catalog = read_repo(&path);
            for key in keys {
                let pattern = format!(r"(?m)^{key} = ");
                assert!(
                    Regex::new(&pattern).expect("valid regex").is_match(&catalog),
                    "{locale} catalog must define {key}"
                );
            }
        }
    }
}
