use super::support::OrAssert;
use std::collections::BTreeMap;
pub const SAVE_NOW: &str = "2026-12-16T12:00:00Z";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workbook {
    pub id: String,
    pub name: String,
    pub updated_at: String,
    pub saved_at_seq: Option<u64>,
}
impl Workbook {
    pub fn new(id: &str, name: &str, updated_at: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            updated_at: updated_at.to_string(),
            saved_at_seq: None,
        }
    }
}
pub fn is_real_id(id: &str) -> bool {
    let value = id.trim();
    !value.is_empty() && value != "current" && value != "loading"
}
fn updated_key(item: &Workbook) -> &str {
    let trimmed = item.updated_at.trim();
    if trimmed.is_empty() {
        ""
    } else {
        trimmed
    }
}
fn sort_workbooks(items: &mut [Workbook]) {
    items.sort_by(|left, right| {
        updated_key(right)
            .cmp(updated_key(left))
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.id.cmp(&right.id))
    });
}

fn normalize(items: Vec<Workbook>) -> Vec<Workbook> {
    let mut out: Vec<Workbook> = Vec::new();
    for item in items {
        if !is_real_id(&item.id) {
            continue;
        }
        if let Some(existing) = out.iter_mut().find(|entry| entry.id == item.id) {
            *existing = item;
        } else {
            out.push(item);
        }
    }
    out
}
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub items: Vec<Workbook>,
    pub list_seq: u64,
    pub list_error: Option<String>,
    pub persisted: BTreeMap<String, Workbook>,
}
impl Catalog {
    pub fn begin_list(&mut self) -> u64 {
        self.list_seq += 1;
        self.list_seq
    }
    pub fn resolve_list(&mut self, seq: u64, result: Result<Vec<Workbook>, String>) {
        if self.list_seq != seq {
            return;
        }
        match result {
            Err(message) => {
                self.list_error = Some(message);
            }
            Ok(items) => {
                let mut merged = normalize(items);
                let keys: Vec<String> = self.persisted.keys().cloned().collect();
                for id in keys {
                    let Some(saved) = self.persisted.get(&id).cloned() else {
                        continue;
                    };
                    if !is_real_id(&saved.id) {
                        self.persisted.remove(&id);
                        continue;
                    }
                    let saved_at = saved.saved_at_seq.unwrap_or(0);
                    if self.list_seq.saturating_sub(saved_at) > 1 {
                        self.persisted.remove(&id);
                        continue;
                    }
                    if let Some(found) = merged.iter().position(|entry| entry.id == saved.id) {
                        if updated_key(&saved) >= updated_key(&merged[found]) {
                            merged[found] = saved;
                        } else {
                            self.persisted.remove(&id);
                        }
                    } else {
                        merged.push(saved);
                    }
                }
                sort_workbooks(&mut merged);
                self.items = merged;
                self.list_error = None;
            }
        }
    }
    pub fn upsert(&mut self, item: Workbook, previous_id: Option<&str>) {
        if !is_real_id(&item.id) {
            return;
        }
        let mut copy = item;
        if copy.name.is_empty() {
            copy.name = copy.id.clone();
        }
        if copy.updated_at.is_empty() {
            copy.updated_at = SAVE_NOW.to_string();
        }
        self.items = normalize(std::mem::take(&mut self.items));
        if let Some(previous) = previous_id {
            if previous != copy.id.as_str() {
                self.persisted.remove(previous);
                self.items.retain(|entry| entry.id != previous);
            }
        }
        if let Some(existing) = self.items.iter_mut().find(|entry| entry.id == copy.id) {
            *existing = copy.clone();
        } else {
            self.items.push(copy.clone());
        }
        self.list_error = None;
        self.list_seq += 1;
        copy.saved_at_seq = Some(self.list_seq);
        self.persisted.insert(copy.id.clone(), copy);
        sort_workbooks(&mut self.items);
    }
}
#[derive(Clone, Debug)]
pub struct SheetInstance {
    pub sheet_id: String,
    pub loaded_sheet: Option<Workbook>,
    pub name_input: String,
}
impl SheetInstance {
    pub fn new(sheet_id: Option<&str>, name: &str) -> Self {
        let loaded = sheet_id.map(|id| Workbook::new(id, name, ""));
        Self {
            sheet_id: sheet_id.unwrap_or("").to_string(),
            loaded_sheet: loaded,
            name_input: name.to_string(),
        }
    }

    pub fn bound_id(&self) -> String {
        if let Some(sheet) = &self.loaded_sheet {
            if !sheet.id.is_empty() {
                return sheet.id.clone();
            }
        }
        self.sheet_id.clone()
    }

    pub fn bind_sheet(&mut self, sheet_id: &str, loaded: Option<Workbook>) -> bool {
        let next = sheet_id.trim().to_string();
        let current = self.bound_id();
        if !is_real_id(&next) && is_real_id(&current) {
            return false;
        }
        self.sheet_id = next;
        if let Some(sheet) = loaded {
            self.loaded_sheet = Some(sheet);
        }
        true
    }

    pub fn still_scratch(&self) -> bool {
        !is_real_id(&self.bound_id())
    }
}
#[derive(Clone, Debug)]
pub struct PendingDraft {
    pub window_id: String,
}
#[derive(Clone, Debug)]
pub struct SheetApp {
    pub instances: BTreeMap<String, SheetInstance>,
    pub catalogs: BTreeMap<String, Catalog>,
    pub drafts: Vec<PendingDraft>,
    pub pending_lists: Vec<(String, u64)>,
    pub saves: Vec<BTreeMap<String, String>>,
    pub initial_id: Option<String>,
    pub has_sidebar_header: bool,
}
impl SheetApp {
    pub fn new() -> Self {
        Self {
            instances: BTreeMap::new(),
            catalogs: BTreeMap::new(),
            drafts: Vec::new(),
            pending_lists: Vec::new(),
            saves: Vec::new(),
            initial_id: None,
            has_sidebar_header: true,
        }
    }

    pub fn add_window(&mut self, window_id: &str, sheet_id: Option<&str>, name: &str) {
        self.instances.insert(
            window_id.to_string(),
            SheetInstance::new(sheet_id, name),
        );
        if let Some(id) = sheet_id {
            self.initial_id = Some(id.to_string());
        }
    }

    pub fn boot(&mut self, window_id: &str, existing: Option<Workbook>) -> Option<usize> {
        if let Some(sheet) = existing {
            if let Some(inst) = self.instances.get_mut(window_id) {
                inst.bind_sheet(&sheet.id, Some(sheet.clone()));
                inst.name_input = sheet.name.clone();
            }
            self.initial_id = Some(sheet.id);
            return None;
        }
        let existing_bound = self
            .instances
            .get(window_id)
            .map(SheetInstance::bound_id)
            .unwrap_or_default();
        if is_real_id(&existing_bound) {
            return None;
        }
        if let Some(inst) = self.instances.get_mut(window_id) {
            inst.bind_sheet("current", None);
            inst.loaded_sheet = None;
        }
        self.initial_id = Some("current".to_string());
        let list_seq = self
            .catalogs
            .entry(window_id.to_string())
            .or_default()
            .begin_list();
        self.pending_lists.push((window_id.to_string(), list_seq));
        let index = self.drafts.len();
        self.drafts.push(PendingDraft {
            window_id: window_id.to_string(),
        });
        Some(index)
    }
    pub fn respond_draft(&mut self, index: usize, id: &str, name: &str) -> bool {
        let Some(window_id) = self
            .drafts
            .get(index)
            .map(|draft| draft.window_id.clone())
        else {
            return false;
        };
        let still_scratch = self
            .instances
            .get(&window_id)
            .map(SheetInstance::still_scratch)
            .unwrap_or(true);
        if !still_scratch {
            return false;
        }
        if let Some(inst) = self.instances.get_mut(&window_id) {
            inst.bind_sheet(id, None);
            if !name.is_empty() {
                inst.name_input = name.to_string();
            }
        }
        self.initial_id = Some(id.to_string());
        true
    }
    pub fn fail_draft(&mut self, index: usize) {
        if self.drafts.get(index).is_none() {
            return;
        }
    }

    pub fn begin_list(&mut self, window_id: &str) -> usize {
        let seq = self
            .catalogs
            .entry(window_id.to_string())
            .or_default()
            .begin_list();
        self.pending_lists.push((window_id.to_string(), seq));
        self.pending_lists.len() - 1
    }

    pub fn respond_list(&mut self, pending_index: usize, items: Vec<Workbook>) {
        let Some((window_id, seq)) = self.pending_lists.get(pending_index).cloned() else {
            return;
        };
        self.catalogs
            .entry(window_id)
            .or_default()
            .resolve_list(seq, Ok(items));
    }

    pub fn respond_list_error(&mut self, pending_index: usize, message: &str) {
        let Some((window_id, seq)) = self.pending_lists.get(pending_index).cloned() else {
            return;
        };
        self.catalogs
            .entry(window_id)
            .or_default()
            .resolve_list(seq, Err(message.to_string()));
    }

    pub fn cards(&self, window_id: &str) -> &[Workbook] {
        self.catalogs
            .get(window_id)
            .map(|catalog| catalog.items.as_slice())
            .unwrap_or(&[])
    }

    pub fn card_ids(&self, window_id: &str) -> Vec<String> {
        self.cards(window_id)
            .iter()
            .map(|item| item.id.clone())
            .collect()
    }

    pub fn card_names(&self, window_id: &str) -> Vec<String> {
        self.cards(window_id)
            .iter()
            .map(|item| item.name.clone())
            .collect()
    }

    pub fn retry_list(&mut self, window_id: &str) -> usize {
        self.begin_list(window_id)
    }

    pub fn save(
        &mut self,
        window_id: &str,
        response_ok: bool,
        response_id: Option<&str>,
        response_name: Option<&str>,
        fidelity_not_written: bool,
        save_success: bool,
    ) -> bool {
        let inst = self
            .instances
            .get(window_id)
            .cloned()
            .unwrap_or_else(|| SheetInstance::new(None, "Untitled Spreadsheet"));
        let id = inst.bound_id();
        let name = inst.name_input.clone();
        let mut body = BTreeMap::new();
        if !id.is_empty() {
            body.insert("id".to_string(), id.clone());
        }
        body.insert("name".to_string(), name.clone());
        body.insert("action".to_string(), "save".to_string());
        self.saves.push(body);
        if !response_ok || !save_success || fidelity_not_written {
            return false;
        }
        let saved_id = response_id.unwrap_or(&id);
        let confirmed = response_name
            .filter(|value| !value.is_empty())
            .unwrap_or(&name);
        if saved_id != id.as_str() {
            if let Some(inst) = self.instances.get_mut(window_id) {
                inst.sheet_id = saved_id.to_string();
            }
        }
        if is_real_id(saved_id) {
            self.catalogs
                .entry(window_id.to_string())
                .or_default()
                .upsert(
                    Workbook::new(saved_id, confirmed, SAVE_NOW),
                    if id.as_str() != saved_id { Some(id.as_str()) } else { None },
                );
        }
        true
    }

    pub fn rename(
        &mut self,
        window_id: &str,
        new_name: &str,
        response_ok: bool,
        response_id: Option<&str>,
    ) -> bool {
        {
            let inst = self
                .instances
                .get_mut(window_id)
                .or_assert("window exists for rename");
            inst.name_input = new_name.to_string();
        }
        let inst = self.instances.get(window_id).or_assert("window exists").clone();
        let id = inst.bound_id();
        let mut body = BTreeMap::new();
        body.insert("id".to_string(), id.clone());
        body.insert("name".to_string(), new_name.to_string());
        body.insert("action".to_string(), "rename".to_string());
        self.saves.push(body);
        if !response_ok {
            return false;
        }
        let renamed_id = response_id.unwrap_or(&id);
        {
            let inst = self
                .instances
                .get_mut(window_id)
                .or_assert("window exists for rename bind");
            if let Some(loaded) = inst.loaded_sheet.as_mut() {
                loaded.name = new_name.to_string();
                loaded.id = renamed_id.to_string();
            }
            inst.sheet_id = renamed_id.to_string();
        }
        if is_real_id(renamed_id) {
            self.catalogs
                .entry(window_id.to_string())
                .or_default()
                .upsert(
                    Workbook::new(renamed_id, new_name, SAVE_NOW),
                    if id.as_str() != renamed_id { Some(id.as_str()) } else { None },
                );
        }
        true
    }
}
