use super::mini_dom::Document;

pub const MARK: &str = "data-gb-form-identity";
const GENERATED: &str = "data-gb-form-generated";
const BASE: &str = "data-gb-form-base";
const SKIP_TYPES: [&str; 8] = [
    "hidden", "file", "submit", "reset", "button", "image", "checkbox", "radio",
];

fn is_control(doc: &Document, idx: usize) -> bool {
    matches!(doc.tag(idx), "input" | "select" | "textarea")
}

pub fn is_labelable(doc: &Document, idx: usize) -> bool {
    if !is_control(doc, idx) || doc.is_disabled(idx) {
        return false;
    }
    if doc.tag(idx) == "input" {
        let kind = doc.get_attr(idx, "type").unwrap_or_else(|| "text".into()).to_lowercase();
        if SKIP_TYPES.contains(&kind.as_str()) {
            return false;
        }
    }
    if doc.get_attr(idx, "aria-hidden").as_deref() == Some("true") || doc.is_hidden(idx) {
        return false;
    }
    true
}

fn labelable_controls(doc: &Document, root: usize) -> Vec<usize> {
    doc.query_all(root, "input, select, textarea")
        .into_iter()
        .filter(|idx| is_labelable(doc, *idx))
        .collect()
}

fn is_field_wrapper(doc: &Document, idx: usize) -> bool {
    if doc.has_attr(idx, "data-gb-form-field") {
        return true;
    }
    let Some(raw) = doc.get_attr(idx, "class") else {
        return false;
    };
    raw.split_whitespace().any(|name| {
        name == "form-group" || name == "gb-form-field" || name == "field" || name.ends_with("-form-group")
    })
}

fn unique_id(doc: &mut Document, control: usize, wrapper: Option<usize>) -> String {
    let existing = doc.id(control);
    if !existing.is_empty() {
        return existing;
    }
    let seed = doc
        .get_attr(control, "name")
        .filter(|value| !value.is_empty())
        .or_else(|| doc.get_attr(control, "data-gb-field").filter(|value| !value.is_empty()))
        .or_else(|| {
            wrapper
                .and_then(|wrapper| doc.get_attr(wrapper, "data-gb-field"))
                .filter(|value| !value.is_empty())
        })
        .or_else(|| doc.get_attr(control, "type").filter(|value| !value.is_empty()))
        .unwrap_or_else(|| doc.tag(control).to_string());
    let cleaned = seed
        .to_lowercase()
        .split(|ch: char| !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = format!("gb-form-field-{}", if cleaned.is_empty() { "control" } else { &cleaned });
    let mut id = base.clone();
    let mut n = 1;
    while doc.find_by_id(&id).is_some() {
        n += 1;
        id = format!("{base}-{n}");
    }
    doc.set_attr(control, "id", &id);
    id
}

fn labels_for(doc: &Document, control: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut node = doc.parent(control);
    while let Some(current) = node {
        if doc.tag(current) == "label" {
            out.push(current);
        }
        node = doc.parent(current);
    }
    let id = doc.id(control);
    if !id.is_empty() {
        let selector = format!("label[for=\"{id}\"]");
        for label in doc.query_all(doc.body, &selector) {
            if !out.contains(&label) {
                out.push(label);
            }
        }
    }
    out
}

fn aria_labelled_by_text(doc: &Document, control: usize) -> String {
    let raw = doc.get_attr(control, "aria-labelledby").unwrap_or_default();
    let mut out = Vec::new();
    for id in raw.split_whitespace() {
        if let Some(node) = doc.find_by_id(id) {
            let text = doc.text_of(node);
            if !text.is_empty() {
                out.push(text);
            }
        }
    }
    out.join(" ")
}

fn associated_label_text(doc: &Document, control: usize) -> String {
    let mut out = Vec::new();
    for label in labels_for(doc, control) {
        let text = doc.text_of(label);
        if !text.is_empty() {
            out.push(text);
        }
    }
    out.join(" ")
}

pub fn accessible_name(doc: &Document, control: usize) -> String {
    if let Some(label) = doc.get_attr(control, "aria-label") {
        let trimmed = label.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let labelled_by = aria_labelled_by_text(doc, control);
    if !labelled_by.is_empty() {
        return labelled_by;
    }
    let associated = associated_label_text(doc, control);
    if !associated.is_empty() {
        return associated;
    }
    if let Some(title) = doc.get_attr(control, "title") {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    String::new()
}

fn placeholder_name(doc: &Document, control: usize) -> String {
    if let Some(placeholder) = doc.get_attr(control, "placeholder") {
        let trimmed = placeholder.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(field) = doc.get_attr(control, "data-gb-field") {
        let trimmed = field.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    String::new()
}

fn nearby_label(doc: &Document, control: usize) -> Option<usize> {
    let mut node = doc.parent(control);
    let mut depth = 0;
    while let Some(current) = node {
        if current == doc.body {
            break;
        }
        let controls = labelable_controls(doc, current);
        if controls.len() > 1 {
            return None;
        }
        if controls.len() == 1 && controls[0] == control {
            for label in doc.query_all(current, "label") {
                if doc.contains(label, control) || doc.text_of(label).is_empty() {
                    continue;
                }
                let for_id = doc.get_attr(label, "for").unwrap_or_default();
                let control_id = doc.id(control);
                if !for_id.is_empty() && !control_id.is_empty() && for_id != control_id {
                    continue;
                }
                if !for_id.is_empty() && control_id.is_empty() {
                    if let Some(target) = doc.find_by_id(&for_id) {
                        if target != control {
                            continue;
                        }
                    }
                }
                return Some(label);
            }
        }
        node = doc.parent(current);
        depth += 1;
        if depth >= 4 {
            break;
        }
    }
    None
}

fn wrapper_for(doc: &Document, control: usize) -> Option<usize> {
    let mut node = doc.parent(control);
    let mut depth = 0;
    while let Some(current) = node {
        if current == doc.body {
            break;
        }
        let controls = labelable_controls(doc, current);
        if controls.len() > 1 {
            return None;
        }
        if controls.len() == 1 && controls[0] == control && is_field_wrapper(doc, current) {
            return Some(current);
        }
        node = doc.parent(current);
        depth += 1;
        if depth >= 4 {
            break;
        }
    }
    None
}

fn set_generated_text(doc: &mut Document, label: usize, text: &str, required: bool) {
    doc.set_text_content(label, text);
    if required {
        let mark = doc.create_element("span");
        doc.set_attr(mark, "class", "gb-form-field-required");
        doc.set_attr(mark, "aria-hidden", "true");
        doc.set_text_content(mark, "*");
        doc.append_child(label, mark);
    }
}

fn create_label(doc: &mut Document, control: usize, wrapper: usize, text: &str) -> bool {
    if text.is_empty() || text.len() > 90 {
        return false;
    }
    let label = doc.create_element("label");
    doc.set_attr(label, "class", "gb-form-field-label");
    doc.set_attr(label, GENERATED, "1");
    doc.set_attr(label, BASE, text);
    let id = unique_id(doc, control, Some(wrapper));
    doc.set_attr(label, "for", &id);
    let required = doc.is_required(control);
    set_generated_text(doc, label, text, required);
    let parent = doc.parent(control).unwrap_or(doc.body);
    doc.insert_before(parent, label, control);
    doc.set_attr(control, MARK, "labeled");
    true
}

fn generated_label_for(doc: &Document, control: usize) -> Option<usize> {
    labels_for(doc, control)
        .into_iter()
        .find(|label| doc.get_attr(*label, GENERATED).as_deref() == Some("1"))
}

fn refresh_generated_label(doc: &mut Document, control: usize) {
    let text = placeholder_name(doc, control);
    if let Some(label) = generated_label_for(doc, control) {
        if !text.is_empty() && doc.get_attr(label, BASE).as_deref() != Some(text.as_str()) {
            doc.set_attr(label, BASE, &text);
            let required = doc.is_required(control);
            set_generated_text(doc, label, &text, required);
        }
    }
    if doc.get_attr(control, MARK).as_deref() == Some("compact")
        && !text.is_empty()
        && !doc.has_attr(control, "data-i18n-aria-label")
        && doc.get_attr(control, "aria-label").as_deref() != Some(text.as_str())
    {
        doc.set_attr(control, "aria-label", &text);
    }
}

fn associate_existing(doc: &mut Document, control: usize, label: usize) {
    let id = unique_id(doc, control, None);
    if doc.get_attr(label, "for").as_deref() != Some(id.as_str()) {
        doc.set_attr(label, "for", &id);
    }
    if accessible_name(doc, control).is_empty() {
        doc.set_attr(control, MARK, "associated");
    }
}

fn identify(doc: &mut Document, control: usize) {
    if !is_labelable(doc, control) {
        return;
    }
    if doc.has_attr(control, MARK) {
        refresh_generated_label(doc, control);
        return;
    }
    if !accessible_name(doc, control).is_empty() {
        doc.set_attr(control, MARK, "named");
        return;
    }
    if let Some(label) = nearby_label(doc, control) {
        associate_existing(doc, control, label);
        return;
    }
    let wrapper = wrapper_for(doc, control);
    let text = placeholder_name(doc, control);
    if let Some(wrapper) = wrapper {
        if !text.is_empty() && create_label(doc, control, wrapper, &text) {
            return;
        }
    }
    if !text.is_empty() {
        doc.set_attr(control, "aria-label", &text);
        doc.set_attr(control, MARK, "compact");
    }
}

struct Group {
    key: String,
    base: String,
    labels: Vec<usize>,
}

fn disambiguate(doc: &mut Document) {
    let labels = doc.query_all(doc.body, "[data-gb-form-generated=\"1\"]");
    let mut scopes: Vec<(usize, String)> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    for label in labels {
        let scope = doc
            .closest(label, "form")
            .or_else(|| doc.closest(label, "[role=\"dialog\"]"));
        let key = match scope {
            None => "scope-0".to_string(),
            Some(node) => {
                let mut existing_key = None;
                for (scope_node, existing) in &scopes {
                    if *scope_node == node {
                        existing_key = Some(existing.clone());
                        break;
                    }
                }
                match existing_key {
                    Some(existing) => existing,
                    None => {
                        let key = format!("scope-{}", scopes.len());
                        scopes.push((node, key.clone()));
                        key
                    }
                }
            }
        };
        let base = doc.get_attr(label, BASE).unwrap_or_default();
        if base.is_empty() {
            continue;
        }
        let group_key = format!("{key}::{base}");
        if let Some(group) = groups.iter_mut().find(|group| group.key == group_key) {
            group.labels.push(label);
        } else {
            groups.push(Group { key: group_key, base, labels: vec![label] });
        }
    }
    for group in groups {
        let count = group.labels.len();
        for (index, label) in group.labels.iter().copied().enumerate() {
            let text = if count > 1 {
                format!("{} ({})", group.base, index + 1)
            } else {
                group.base.clone()
            };
            let control = doc.get_attr(label, "for").and_then(|id| doc.find_by_id(&id));
            let required = control.map(|node| doc.is_required(node)).unwrap_or(false);
            let expected = if required { format!("{text}*") } else { text.clone() };
            if doc.text_of(label) != expected {
                set_generated_text(doc, label, &text, required);
            }
        }
    }
}

pub fn scan(doc: &mut Document) {
    let controls = doc.query_all(doc.body, "input, select, textarea");
    for control in controls {
        identify(doc, control);
    }
    disambiguate(doc);
}

