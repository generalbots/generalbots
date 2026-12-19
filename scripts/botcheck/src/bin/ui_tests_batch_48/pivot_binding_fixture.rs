//! Minimal pivot sheet-binding fixture mirroring the offline DOM/VM harness.

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Worksheet {
    name: String,
    amounts: Vec<f64>,
}

fn worksheet(name: &str, amounts: &[f64]) -> Worksheet {
    Worksheet {
        name: name.to_string(),
        amounts: amounts.to_vec(),
    }
}

#[derive(Clone, Debug)]
struct Book {
    id: String,
    name: String,
    worksheets: Vec<Worksheet>,
}

#[derive(Clone, Debug)]
struct Instance {
    loaded_sheet_id: Option<String>,
    sheet_id: String,
    worksheet_index: Option<usize>,
}

#[derive(Clone, Debug)]
struct PivotSource {
    sheet_id: String,
    sheet_name: String,
    worksheet_index: Option<usize>,
    worksheet_name: String,
    has_sheet: bool,
    has_worksheet: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ValueSpec {
    pub(crate) field: String,
    pub(crate) agg: String,
}

#[derive(Clone, Debug)]
pub(crate) struct PivotRequest {
    pub(crate) sheet_id: String,
    pub(crate) worksheet_index: usize,
    pub(crate) worksheet_name: String,
    pub(crate) source_range: String,
    pub(crate) rows: Vec<String>,
    pub(crate) cols: Vec<String>,
    pub(crate) values: Vec<ValueSpec>,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingRequest {
    pub(crate) url: String,
    pub(crate) body: PivotRequest,
}

pub(crate) struct PivotApp {
    books: BTreeMap<String, Book>,
    raw_loaded_sheet: Option<String>,
    raw_initial_id: String,
    instance: Option<Instance>,
    sheet_core_index: Option<usize>,
    pub(crate) modal_open: bool,
    bound_source: Option<PivotSource>,
    pub(crate) source_label: String,
    pub(crate) result_text: String,
    pub(crate) requests: Vec<PendingRequest>,
    pending: Vec<PendingRequest>,
    pub(crate) notices: Vec<String>,
}

impl PivotApp {
    pub(crate) fn boot() -> Self {
        let plan = Book {
            id: "book-budget".into(),
            name: "Budget".into(),
            worksheets: vec![
                worksheet("Plan", &[10.0, 20.0, 30.0]),
                worksheet("Actual", &[100.0, 200.0, 300.0]),
            ],
        };
        let other = Book {
            id: "book-other".into(),
            name: "Other".into(),
            worksheets: vec![worksheet("Sheet1", &[7.0])],
        };
        let mut books = BTreeMap::new();
        books.insert(plan.id.clone(), plan);
        books.insert(other.id.clone(), other);
        Self {
            books,
            raw_loaded_sheet: Some("book-budget".into()),
            raw_initial_id: "book-budget".into(),
            instance: Some(Instance {
                loaded_sheet_id: Some("book-budget".into()),
                sheet_id: "book-budget".into(),
                worksheet_index: Some(1),
            }),
            sheet_core_index: None,
            modal_open: false,
            bound_source: None,
            source_label: String::new(),
            result_text: String::new(),
            requests: Vec::new(),
            pending: Vec::new(),
            notices: Vec::new(),
        }
    }

    fn live_sheet_id(&self) -> String {
        if let Some(sheet_id) = &self.raw_loaded_sheet {
            return sheet_id.clone();
        }
        self.raw_initial_id.clone()
    }

    fn sheet(&self, id: &str) -> Option<&Book> {
        self.books.get(id)
    }

    fn pivot_context(&self) -> PivotSource {
        let inst = self.instance.as_ref();
        let sheet_id = inst
            .map(|value| {
                value
                    .loaded_sheet_id
                    .clone()
                    .unwrap_or_else(|| value.sheet_id.clone())
            })
            .or_else(|| self.raw_loaded_sheet.clone());
        let mut index = inst.and_then(|value| value.worksheet_index);
        if index.is_none() {
            index = self.sheet_core_index;
        }
        let sheet = sheet_id.as_deref().and_then(|id| self.sheet(id));
        let worksheet = match (sheet, index) {
            (Some(book), Some(position)) => book.worksheets.get(position),
            _ => None,
        };
        let resolved_sheet_id = self
            .instance
            .as_ref()
            .map(|value| {
                value
                    .loaded_sheet_id
                    .clone()
                    .unwrap_or_else(|| value.sheet_id.clone())
            })
            .unwrap_or_else(|| self.live_sheet_id());
        PivotSource {
            sheet_id: resolved_sheet_id,
            sheet_name: sheet.map(|book| book.name.clone()).unwrap_or_default(),
            worksheet_index: if worksheet.is_some() { index } else { None },
            worksheet_name: worksheet.map(|value| value.name.clone()).unwrap_or_default(),
            has_sheet: sheet.is_some(),
            has_worksheet: worksheet.is_some(),
        }
    }

    pub(crate) fn open(&mut self) -> bool {
        let source = self.pivot_context();
        if !source.has_sheet || !source.has_worksheet {
            self.notices.push("Load a spreadsheet first.".into());
            return false;
        }
        self.modal_open = true;
        let mut parts = Vec::new();
        if !source.worksheet_name.is_empty() {
            parts.push(source.worksheet_name.clone());
        }
        if !source.sheet_name.is_empty() {
            parts.push(source.sheet_name.clone());
        }
        self.source_label = parts.join(" · ");
        self.bound_source = Some(source);
        true
    }

    pub(crate) fn set_active(&mut self, index: usize) {
        if let Some(instance) = self.instance.as_mut() {
            instance.worksheet_index = Some(index);
        }
    }

    pub(crate) fn set_workbook(&mut self, book_id: &str, index: usize) {
        if let Some(instance) = self.instance.as_mut() {
            instance.loaded_sheet_id = Some(book_id.to_string());
            instance.sheet_id = book_id.to_string();
            instance.worksheet_index = Some(index);
        }
        self.raw_loaded_sheet = Some(book_id.to_string());
        self.raw_initial_id = book_id.to_string();
    }

    pub(crate) fn rename_worksheet(&mut self, book_id: &str, index: usize, name: &str) {
        if let Some(book) = self.books.get_mut(book_id) {
            if let Some(worksheet) = book.worksheets.get_mut(index) {
                worksheet.name = name.to_string();
            }
        }
    }

    pub(crate) fn set_instance_absent(&mut self, core_index: Option<usize>) {
        self.instance = None;
        self.sheet_core_index = core_index;
    }

    fn is_stale(&self) -> bool {
        let Some(bound) = self.bound_source.as_ref() else {
            return true;
        };
        let Some(index) = bound.worksheet_index else {
            return true;
        };
        let live = self.pivot_context();
        let ws = self
            .sheet(&live.sheet_id)
            .and_then(|book| book.worksheets.get(index));
        live.sheet_id != bound.sheet_id
            || ws.is_none()
            || (!bound.worksheet_name.is_empty()
                && ws.map(|value| value.name.as_str()) != Some(bound.worksheet_name.as_str()))
    }

    pub(crate) fn submit(&mut self) {
        let Some(bound) = self.bound_source.clone() else {
            self.result_text =
                "This pivot belongs to another worksheet. Close and reopen the pivot."
                    .into();
            return;
        };
        if self.is_stale() {
            self.result_text =
                "This pivot belongs to another worksheet. Close and reopen the pivot."
                    .into();
            return;
        }
        let Some(index) = bound.worksheet_index else {
            return;
        };
        let request = PendingRequest {
            url: "/api/sheet/pivot".into(),
            body: PivotRequest {
                sheet_id: bound.sheet_id,
                worksheet_index: index,
                worksheet_name: bound.worksheet_name,
                source_range: "A1:C4".into(),
                rows: vec!["Category".into()],
                cols: vec!["Region".into()],
                values: vec![ValueSpec {
                    field: "Amount".into(),
                    agg: "SUM".into(),
                }],
            },
        };
        self.requests.push(request.clone());
        self.pending.push(request);
    }

    pub(crate) fn resolve_next(&mut self) {
        let Some(next) = self.pending.first().cloned() else {
            return;
        };
        self.pending.remove(0);
        let body = next.body;
        let total: f64 = {
            let book = self
                .sheet(&body.sheet_id)
                .unwrap_or_else(|| { assert!(false, "mock server has sheet {}", body.sheet_id); loop {} });
            assert_eq!(book.id, body.sheet_id, "mock book matches the request");
            let worksheet = book
                .worksheets
                .get(body.worksheet_index)
                .unwrap_or_else(|| { assert!(false, "mock server has worksheet {}", body.worksheet_index); loop {} });
            if !body.worksheet_name.is_empty() {
                assert_eq!(
                    body.worksheet_name, worksheet.name,
                    "source name matches its index"
                );
            }
            worksheet.amounts.iter().sum()
        };
        self.result_text = format!("Total {}", format_number(total));
    }
}

fn format_number(value: f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub(crate) fn without(value: &str, keep: &str) -> String {
    value.replace(keep, "")
}
