use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub id: String,
    pub typ: String,
    pub label: String,
    pub options: Vec<String>,
    pub value: String,
    pub required: bool,
    pub placeholder: String,
}

#[derive(Clone, Debug)]
pub enum OptionsInput {
    List(Vec<String>),
    Text(String),
}

#[derive(Clone, Debug, Default)]
pub struct ControlOptions {
    pub id: Option<String>,
    pub label: Option<String>,
    pub options: Option<OptionsInput>,
    pub value: Option<String>,
    pub required: bool,
    pub placeholder: Option<String>,
}

#[derive(Clone, Debug)]
pub enum PatchValue {
    Text(String),
    Options(OptionsInput),
    Required(bool),
}

#[derive(Clone, Debug)]
pub enum FormValue {
    Text(String),
    Bool(bool),
}

#[derive(Clone, Debug)]
pub struct ValidationResult {
    pub ok: bool,
    pub key: Option<&'static str>,
    pub label: Option<String>,
}

pub const CONTROL_TYPES: [(&str, &str); 5] = [
    ("text", "Plain text"),
    ("dropdown", "Dropdown list"),
    ("date", "Date"),
    ("checkbox", "Checkbox"),
    ("repeat", "Repeating section"),
];

pub fn type_name(type_id: &str) -> String {
    for (id, fallback) in CONTROL_TYPES {
        if id == type_id {
            return fallback.to_string();
        }
    }
    type_id.to_string()
}

fn list(value: Option<OptionsInput>) -> Vec<String> {
    match value {
        Some(OptionsInput::List(items)) => items,
        Some(OptionsInput::Text(text)) => {
            if text.is_empty() {
                return Vec::new();
            }
            text.split(|ch| ch == ',' || ch == '\n')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect()
        }
        None => Vec::new(),
    }
}

pub fn create(typ: Option<&str>, options: ControlOptions) -> Control {
    let resolved_type = match typ {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => "text".to_string(),
    };
    let id = match options.id {
        Some(value) if !value.is_empty() => value,
        _ => super::forms_state::uid("ctl", true),
    };
    let label = match options.label {
        Some(value) => value,
        None => match typ {
            Some(value) => type_name(value),
            None => String::new(),
        },
    };
    let value = match options.value {
        Some(value) => value,
        None => String::new(),
    };
    let placeholder = match options.placeholder {
        Some(value) => value,
        None => String::new(),
    };
    Control {
        id,
        typ: resolved_type,
        label,
        options: list(options.options),
        value,
        required: options.required,
        placeholder,
    }
}

pub fn esc(value: &str) -> String {
    super::forms_state::esc(value)
}

pub fn attrs(control: &Control) -> String {
    format!(
        " data-gb-form-control=\"1\" data-form-id=\"{}\" data-form-type=\"{}\" data-form-label=\"{}\" data-form-options=\"{}\" data-form-default=\"{}\" data-form-required=\"{}\" data-form-placeholder=\"{}\"",
        esc(&control.id),
        esc(&control.typ),
        esc(&control.label),
        esc(&control.options.join(",")),
        esc(&control.value),
        if control.required { "true" } else { "false" },
        esc(&control.placeholder)
    )
}

pub fn display(control: &Control) -> String {
    if control.typ == "checkbox" {
        return if control.value == "true" {
            "[x]".to_string()
        } else {
            "[ ]".to_string()
        };
    }
    if control.typ == "repeat" {
        return "\u{2026}".to_string();
    }
    if !control.value.is_empty() {
        return control.value.clone();
    }
    if !control.placeholder.is_empty() {
        return control.placeholder.clone();
    }
    match control.options.first() {
        Some(first) => first.clone(),
        None => "\u{2026}".to_string(),
    }
}

pub fn render(control: &Control) -> String {
    format!(
        "<span class=\"gb-forms-control gb-forms-control-{}\"{}><span class=\"gb-forms-control-label\">{}</span><span class=\"gb-forms-control-value\">{}</span></span>",
        esc(&control.typ),
        attrs(control),
        esc(&control.label),
        esc(&display(control))
    )
}

fn attribute(attrs_map: &BTreeMap<String, String>, name: &str) -> String {
    match attrs_map.get(name) {
        Some(value) => value.clone(),
        None => String::new(),
    }
}

pub fn parse_from_attributes(attrs_map: &BTreeMap<String, String>) -> Option<Control> {
    let id_value = attribute(attrs_map, "data-form-id");
    let id = if id_value.is_empty() {
        None
    } else {
        Some(id_value)
    };
    let typ = attribute(attrs_map, "data-form-type");
    Some(create(
        Some(&typ),
        ControlOptions {
            id,
            label: Some(attribute(attrs_map, "data-form-label")),
            options: Some(OptionsInput::Text(attribute(attrs_map, "data-form-options"))),
            value: Some(attribute(attrs_map, "data-form-default")),
            required: attribute(attrs_map, "data-form-required") == "true",
            placeholder: Some(attribute(attrs_map, "data-form-placeholder")),
        },
    ))
}

pub fn validate(control: &Control, value: Option<FormValue>) -> ValidationResult {
    let current = match value {
        Some(value) => value,
        None => FormValue::Text(control.value.clone()),
    };
    let empty = if control.typ == "checkbox" {
        match &current {
            FormValue::Bool(flag) => !*flag,
            FormValue::Text(text) => text != "true",
        }
    } else {
        match &current {
            FormValue::Text(text) => text.trim().is_empty(),
            FormValue::Bool(flag) => !*flag,
        }
    };
    if control.required && empty {
        let label = if control.label.is_empty() {
            control.id.clone()
        } else {
            control.label.clone()
        };
        ValidationResult {
            ok: false,
            key: Some("docs-forms-control-missing-required"),
            label: Some(label),
        }
    } else {
        ValidationResult {
            ok: true,
            key: None,
            label: None,
        }
    }
}

pub fn validate_all(
    descriptors: &[Control],
    values: &BTreeMap<String, FormValue>,
) -> Vec<ValidationResult> {
    let mut errors = Vec::new();
    for descriptor in descriptors {
        let value = match values.get(&descriptor.id) {
            Some(value) => Some(value.clone()),
            None => None,
        };
        let result = validate(descriptor, value);
        if !result.ok {
            errors.push(result);
        }
    }
    errors
}

pub fn sync_from_dom(host: &[BTreeMap<String, String>]) -> Vec<Control> {
    let mut found = Vec::new();
    for node in host {
        if let Some(descriptor) = parse_from_attributes(node) {
            found.push(descriptor);
        }
    }
    found
}

pub fn to_attr_map(control: &Control) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("data-gb-form-control".to_string(), "1".to_string());
    map.insert("data-form-id".to_string(), control.id.clone());
    map.insert("data-form-type".to_string(), control.typ.clone());
    map.insert("data-form-label".to_string(), control.label.clone());
    map.insert(
        "data-form-options".to_string(),
        control.options.join(","),
    );
    map.insert("data-form-default".to_string(), control.value.clone());
    map.insert(
        "data-form-required".to_string(),
        if control.required { "true" } else { "false" }.to_string(),
    );
    map.insert(
        "data-form-placeholder".to_string(),
        control.placeholder.clone(),
    );
    map
}
