#[derive(Clone, Debug)]
pub struct Field {
    pub tag: &'static str,
    pub input_type: String,
    pub value: String,
    pub checked: bool,
    pub placeholder_key: Option<String>,
    pub aria_label: Option<String>,
    pub options: Vec<String>,
    pub wrapper_class: Option<String>,
    pub label_data_i18n: Option<String>,
    pub wrapper_text: String,
    pub caption: Option<(String, String)>,
    pub caption_text: String,
    pub control_node_same: bool,
    pub native_control_resolves: bool,
}

impl Field {
    fn text_input(key: &str, label: &str, input_type: &str, value: &str) -> Self {
        Self {
            tag: "INPUT",
            input_type: input_type.to_string(),
            value: value.to_string(),
            checked: false,
            placeholder_key: None,
            aria_label: None,
            options: Vec::new(),
            wrapper_class: Some("sa-field".to_string()),
            label_data_i18n: None,
            wrapper_text: label.to_string(),
            caption: Some(("SPAN".to_string(), key.to_string())),
            caption_text: label.to_string(),
            control_node_same: true,
            native_control_resolves: true,
        }
    }

    fn textarea(key: &str, label: &str, placeholder: Option<&str>) -> Self {
        let mut field = Self::text_input(key, label, "", "");
        field.tag = "TEXTAREA";
        field.placeholder_key = placeholder.map(str::to_string);
        field
    }

    fn select(key: &str, label: &str, options: &[&str]) -> Self {
        let mut field = Self::text_input(key, label, "", "");
        field.tag = "SELECT";
        field.input_type.clear();
        field.options = options.iter().map(|item| (*item).to_string()).collect();
        field
    }

    fn checkbox(key: &str, label: &str, checked: bool) -> Self {
        let mut field = Self::text_input(key, label, "checkbox", "");
        field.checked = checked;
        field.wrapper_class = Some("sa-check".to_string());
        field
    }

    fn csv_box(aria_label: &str) -> Self {
        Self {
            tag: "TEXTAREA",
            input_type: String::new(),
            value: String::new(),
            checked: false,
            placeholder_key: None,
            aria_label: Some(aria_label.to_string()),
            options: Vec::new(),
            wrapper_class: None,
            label_data_i18n: None,
            wrapper_text: String::new(),
            caption: None,
            caption_text: String::new(),
            control_node_same: true,
            native_control_resolves: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ButtonSpec {
    pub key: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Dialog {
    pub role: String,
    pub aria_modal: String,
    pub aria_labelledby: String,
    pub title_id: String,
    pub title_text: String,
    pub body_children_count: usize,
    pub fields: Vec<Field>,
    pub buttons: Vec<ButtonSpec>,
    pub extra_texts: Vec<String>,
}

fn base_dialog(title: &str, fields: Vec<Field>, buttons: Vec<ButtonSpec>) -> Dialog {
    Dialog {
        role: "dialog".to_string(),
        aria_modal: "true".to_string(),
        aria_labelledby: "sa-title-1".to_string(),
        title_id: "sa-title-1".to_string(),
        title_text: title.to_string(),
        body_children_count: 2,
        fields,
        buttons,
        extra_texts: Vec::new(),
    }
}

fn button(key: &str, text: &str) -> ButtonSpec {
    ButtonSpec {
        key: key.to_string(),
        text: text.to_string(),
    }
}

pub fn qa_dialog() -> Dialog {
    let mut built = base_dialog(
        "Audience Q&A (local)",
        vec![
            Field::text_input("slides-analytics-qa-name", "Display name", "text", ""),
            Field::text_input("slides-analytics-qa-email", "Email", "text", ""),
            Field::text_input(
                "slides-analytics-follow-device",
                "Device",
                "text",
                "viewer-local",
            ),
            Field::select(
                "slides-analytics-qa-policy",
                "Attribution policy",
                &["attributable", "anonymous"],
            ),
            Field::textarea(
                "slides-analytics-qa-question",
                "Question",
                Some("slides-analytics-qa-question-placeholder"),
            ),
        ],
        vec![
            button("slides-analytics-qa-send", "Submit question"),
            button("slides-analytics-close", "Close"),
        ],
    );
    built.extra_texts = vec![
        "No questions here yet.".to_string(),
        "No approved questions yet.".to_string(),
        "No answered questions yet.".to_string(),
    ];
    built
}

pub fn polls_dialog() -> Dialog {
    let mut built = base_dialog(
        "Polls (local)",
        vec![
            Field::text_input(
                "slides-analytics-polls-question",
                "Poll question",
                "text",
                "",
            ),
            Field::select(
                "slides-analytics-polls-type",
                "Poll type",
                &["choice", "rating"],
            ),
            Field::textarea(
                "slides-analytics-polls-options",
                "Options (one per line)",
                Some("slides-analytics-polls-options-placeholder"),
            ),
        ],
        vec![
            button("slides-analytics-polls-create-action", "Create draft"),
            button("slides-analytics-close", "Close"),
        ],
    );
    built.extra_texts = vec!["No polls yet.".to_string()];
    built
}

pub fn export_dialog() -> Dialog {
    let mut built = base_dialog(
        "Export and retention",
        vec![
            Field::checkbox(
                "slides-analytics-export-anonymise",
                "Strip personal data (anonymise)",
                true,
            ),
            Field::text_input(
                "slides-analytics-export-retention",
                "Retention (days)",
                "number",
                "90",
            ),
            Field::csv_box("Export and retention"),
        ],
        vec![
            button("slides-analytics-export-apply", "Apply retention"),
            button("slides-analytics-export-viewers", "Export viewers CSV"),
            button("slides-analytics-report-export", "Export summary CSV"),
        ],
    );
    if let Some(retention) = built.fields.get_mut(1) {
        retention.wrapper_text = "Retention (days)".to_string();
    }
    built
}

pub fn by_tag<'a>(dialog: &'a Dialog, tag: &str) -> Vec<&'a Field> {
    dialog
        .fields
        .iter()
        .filter(|field| field.tag == tag)
        .collect()
}

pub fn assert_field_set(dialog: &Dialog, label: &str) {
    assert!(
        !dialog.fields.is_empty(),
        "{label} rendered a shell with no controls"
    );
    for field in &dialog.fields {
        match &field.wrapper_class {
            Some(wrapper_class) => {
                assert!(
                    field.control_node_same,
                    "{label} label.controlNode is not the control"
                );
                assert!(
                    field.native_control_resolves,
                    "{label} native label.control does not resolve the control"
                );
                let normalized = field
                    .wrapper_text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(
                    !normalized.is_empty(),
                    "{label} control has no visible label text"
                );
                assert!(
                    field.label_data_i18n.is_none(),
                    "{label} puts data-i18n on the label"
                );
                if wrapper_class != "sa-check" {
                    match &field.caption {
                        Some((tag, key)) => {
                            assert_eq!(tag, "SPAN", "{label} caption span is missing");
                            assert!(!key.is_empty(), "{label} caption key is empty");
                        }
                        None => assert!(false, "{label} caption span is missing"),
                    }
                    assert!(
                        !field.caption_text.trim().is_empty(),
                        "{label} caption is empty"
                    );
                }
            }
            None => match &field.aria_label {
                Some(aria) => assert!(
                    !aria.trim().is_empty(),
                    "{label} control has neither a label nor an aria-label"
                ),
                None => assert!(
                    false,
                    "{label} control has neither a label nor an aria-label"
                ),
            },
        }
    }
}

pub struct DialogApi {
    pub id: usize,
    pub body: Option<String>,
    pub set_status_present: bool,
}

impl DialogApi {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            body: Some("body".to_string()),
            set_status_present: true,
        }
    }

    pub fn set_status(&mut self, text: &str) {
        self.body = Some(text.to_string());
    }
}

pub fn redraw(api: &mut DialogApi, render: impl FnOnce(&mut DialogApi)) {
    api.body = Some(String::new());
    render(api);
}
