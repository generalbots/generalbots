//! Deterministic Rust model of `44_controls_core.js` and `44b_controls_review.js`.

use super::connect_core_model::{field, js_number, js_string, js_truthy};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Allowances {
    pub select_locked: bool,
    pub select_unlocked: bool,
    pub format: bool,
    pub insert_delete_rows: bool,
    pub sort: bool,
    pub filter: bool,
    pub use_pivot: bool,
}

impl Allowances {
    pub fn defaults() -> Self {
        Self {
            select_locked: true,
            select_unlocked: true,
            format: false,
            insert_delete_rows: false,
            sort: false,
            filter: false,
            use_pivot: false,
        }
    }

    pub fn get(&self, key: &str) -> Option<bool> {
        match key {
            "selectLocked" => Some(self.select_locked),
            "selectUnlocked" => Some(self.select_unlocked),
            "format" => Some(self.format),
            "insertDeleteRows" => Some(self.insert_delete_rows),
            "sort" => Some(self.sort),
            "filter" => Some(self.filter),
            "usePivot" => Some(self.use_pivot),
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, value: bool) -> bool {
        match key {
            "selectLocked" => self.select_locked = value,
            "selectUnlocked" => self.select_unlocked = value,
            "format" => self.format = value,
            "insertDeleteRows" => self.insert_delete_rows = value,
            "sort" => self.sort = value,
            "filter" => self.filter = value,
            "usePivot" => self.use_pivot = value,
            _ => return false,
        }
        true
    }

    pub fn to_json(&self) -> Value {
        json!({
            "selectLocked": self.select_locked,
            "selectUnlocked": self.select_unlocked,
            "format": self.format,
            "insertDeleteRows": self.insert_delete_rows,
            "sort": self.sort,
            "filter": self.filter,
            "usePivot": self.use_pivot
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Protection {
    pub scope: String,
    pub target: String,
    pub locked: bool,
    pub hash: String,
    pub allowances: Allowances,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Classification {
    pub level: String,
    pub export_policy: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Watermark {
    pub required: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub range: String,
    pub readable: Vec<String>,
    pub hidden: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InputEntry {
    pub cell_ref: String,
    pub rule: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub host: String,
    pub url: String,
    pub approved: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Links {
    pub allowlist: Vec<String>,
    pub current: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audit {
    pub retention_days: i64,
    pub on_export: bool,
    pub entries: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ControlsState {
    pub version: i64,
    pub local_only: bool,
    pub enforced_by_server: bool,
    pub classification: Classification,
    pub watermark: Watermark,
    pub external_share: String,
    pub internal_domains: Vec<String>,
    pub protection: Protection,
    pub audit: Audit,
    pub updated_at: Option<String>,
    pub updated_by: Option<String>,
    pub history: Vec<Value>,
    pub inputs: Vec<InputEntry>,
    pub acl: Vec<Rule>,
    pub links: Links,
    pub snapshot: Option<Value>,
}

pub fn empty_state() -> ControlsState {
    ControlsState {
        version: 1,
        local_only: false,
        enforced_by_server: true,
        classification: Classification {
            level: "internal".to_string(),
            export_policy: "allow".to_string(),
        },
        watermark: Watermark { required: false, text: String::new() },
        external_share: "allow".to_string(),
        internal_domains: Vec::new(),
        protection: Protection {
            scope: "sheet".to_string(),
            target: String::new(),
            locked: false,
            hash: String::new(),
            allowances: Allowances::defaults(),
        },
        audit: Audit { retention_days: 365, on_export: false, entries: Vec::new() },
        updated_at: None,
        updated_by: None,
        history: Vec::new(),
        inputs: Vec::new(),
        acl: Vec::new(),
        links: Links { allowlist: Vec::new(), current: Vec::new() },
        snapshot: None,
    }
}

pub fn storage_key(sheet_id: &str) -> String {
    format!("gb-sheet-controls:{sheet_id}")
}

pub fn hash(value: Option<&str>) -> String {
    let text = match value {
        Some(found) => found,
        None => "",
    };
    let mut h: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(16_777_619);
    }
    format!("{h:08x}")
}

fn optional_string(value: &Value) -> Option<String> {
    if js_truthy(value) {
        Some(js_string(value))
    } else {
        None
    }
}

pub fn normalize_rules_from_value(rules: &Value) -> Vec<Rule> {
    let mut out = Vec::new();
    let items = match rules.as_array() {
        Some(found) => found,
        None => return out,
    };
    for rule in items {
        if !rule.is_object() {
            continue;
        }
        let range = js_string(&field(rule, "range")).trim().to_uppercase();
        if range.is_empty() {
            continue;
        }
        let readable: Vec<String> = field(rule, "readable")
            .as_array()
            .map(|list| list.iter().map(js_string).collect())
            .unwrap_or_default();
        let hidden: Vec<String> = field(rule, "hidden")
            .as_array()
            .map(|list| list.iter().map(js_string).collect())
            .unwrap_or_default();
        out.push(Rule { range, readable, hidden });
    }
    out
}

pub fn from_policy_json(parsed: &Value) -> ControlsState {
    let mut base = empty_state();
    let object = match parsed.as_object() {
        Some(found) => found,
        None => return base,
    };
    if let Some(protection) = object.get("protection").and_then(|v| v.as_object()) {
        let value = Value::Object(protection.clone());
        let scope = field(&value, "scope");
        if js_truthy(&scope) {
            base.protection.scope = js_string(&scope);
        }
        base.protection.target = js_string(&field(&value, "target"));
        base.protection.locked = js_truthy(&field(&value, "locked"));
        let mut hash_value = field(&value, "hash");
        if !js_truthy(&hash_value) {
            hash_value = field(&value, "passwordHash");
        }
        base.protection.hash = if js_truthy(&hash_value) { js_string(&hash_value) } else { String::new() };
        if let Some(allowed) = protection.get("allowances").and_then(|v| v.as_object()) {
            for (key, value) in allowed {
                if let Some(flag) = value.as_bool() {
                    base.protection.allowances.set(key, flag);
                }
            }
        }
    }
    if let Some(classification) = object.get("classification").and_then(|v| v.as_object()) {
        let value = Value::Object(classification.clone());
        let level = field(&value, "level");
        if js_truthy(&level) {
            base.classification.level = js_string(&level);
        }
        let policy = field(&value, "exportPolicy");
        if js_truthy(&policy) {
            base.classification.export_policy = js_string(&policy);
        }
    }
    if let Some(watermark) = object.get("watermark").and_then(|v| v.as_object()) {
        let value = Value::Object(watermark.clone());
        base.watermark.required = js_truthy(&field(&value, "required"));
        base.watermark.text = js_string(&field(&value, "text"));
    }
    let share = field(parsed, "externalShare");
    if share == json!("allow") || share == json!("deny") {
        base.external_share = js_string(&share);
    }
    if let Some(domains) = object.get("internalDomains").and_then(|v| v.as_array()) {
        base.internal_domains = domains.iter().map(js_string).collect();
    }
    if let Some(inputs) = object.get("inputs").and_then(|v| v.as_array()) {
        base.inputs = inputs
            .iter()
            .map(|entry| InputEntry {
                cell_ref: js_string(&field(entry, "ref")),
                rule: js_string(&field(entry, "rule")),
            })
            .collect();
    }
    if let Some(rules) = object.get("rangeAccess").and_then(|v| v.as_array()) {
        base.acl = normalize_rules_from_value(&Value::Array(rules.clone()));
    } else if let Some(rules) = object.get("acl").and_then(|v| v.as_array()) {
        base.acl = normalize_rules_from_value(&Value::Array(rules.clone()));
    }
    if let Some(links) = object.get("links").and_then(|v| v.as_object()) {
        let value = Value::Object(links.clone());
        if let Some(allowlist) = field(&value, "allowlist").as_array() {
            base.links.allowlist = allowlist.iter().map(js_string).collect();
        }
        if let Some(current) = field(&value, "current").as_array() {
            base.links.current = current
                .iter()
                .map(|link| Link {
                    host: js_string(&field(link, "host")),
                    url: js_string(&field(link, "url")),
                    approved: js_truthy(&field(link, "approved")),
                })
                .collect();
        }
    }
    if let Some(audit) = object.get("audit").and_then(|v| v.as_object()) {
        let value = Value::Object(audit.clone());
        let days = js_number(&field(&value, "retentionDays"));
        if days.is_finite() && days > 0.0 {
            base.audit.retention_days = days as i64;
        }
        base.audit.on_export = js_truthy(&field(&value, "onExport"));
        if let Some(entries) = field(&value, "entries").as_array() {
            base.audit.entries = entries.clone();
        }
    }
    base.updated_at = optional_string(&field(parsed, "updatedAt"));
    base.updated_by = optional_string(&field(parsed, "updatedBy"));
    if let Some(history) = object.get("history").and_then(|v| v.as_array()) {
        base.history = history.clone();
    }
    if let Some(snapshot) = object.get("snapshot").and_then(|v| v.as_object()) {
        base.snapshot = Some(Value::Object(snapshot.clone()));
    }
    base
}

#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    pub loaded: bool,
    pub can_edit: bool,
    pub enforcement: String,
    pub updated_at: Option<String>,
    pub updated_by: Option<String>,
    pub history: Vec<Value>,
    pub error_code: String,
}

impl Provenance {
    pub fn fresh() -> Self {
        Self {
            loaded: false,
            can_edit: false,
            enforcement: "server".to_string(),
            updated_at: None,
            updated_by: None,
            history: Vec::new(),
            error_code: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreModel {
    pub state: ControlsState,
    pub provenance: Provenance,
}

impl CoreModel {
    pub fn new() -> Self {
        Self { state: empty_state(), provenance: Provenance::fresh() }
    }

    pub fn reset(&mut self) {
        self.state = empty_state();
        self.provenance = Provenance::fresh();
    }

    pub fn state(&self) -> ControlsState {
        self.state.clone()
    }

    pub fn save(&mut self, next: ControlsState) -> bool {
        self.state = next;
        true
    }

    pub fn apply(&mut self, view: &Value) -> ControlsState {
        if !view.is_object() {
            return self.state.clone();
        }
        let policy = match view.get("policy") {
            Some(value) if value.is_object() => value.clone(),
            _ => view.clone(),
        };
        self.state = from_policy_json(&policy);
        self.provenance.loaded = true;
        self.provenance.can_edit = js_truthy(&field(view, "canEdit"));
        let enforcement = field(view, "enforcement");
        self.provenance.enforcement = if js_truthy(&enforcement) {
            js_string(&enforcement)
        } else {
            "server".to_string()
        };
        self.provenance.updated_at = optional_string(&field(view, "updatedAt"));
        self.provenance.updated_by = optional_string(&field(view, "updatedBy"));
        self.provenance.history = field(view, "history")
            .as_array()
            .cloned()
            .unwrap_or_default();
        self.provenance.error_code = String::new();
        self.state.clone()
    }

    pub fn can_edit(&self) -> bool {
        !self.provenance.loaded || self.provenance.can_edit
    }

    pub fn provenance(&self) -> Provenance {
        self.provenance.clone()
    }
}
