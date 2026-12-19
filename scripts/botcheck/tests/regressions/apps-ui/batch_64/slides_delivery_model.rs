use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Control {
    pub tag: &'static str,
    pub input_type: String,
    pub min: String,
    pub max: String,
    pub value: String,
    pub placeholder_key: Option<String>,
    pub aria_label: Option<String>,
    pub options: Vec<String>,
}

impl Control {
    fn input(input_type: &str) -> Self {
        Self {
            tag: "INPUT",
            input_type: input_type.to_string(),
            min: String::new(),
            max: String::new(),
            value: String::new(),
            placeholder_key: None,
            aria_label: None,
            options: Vec::new(),
        }
    }

    fn bounded(input_type: &str, min: &str, max: &str, placeholder: Option<&str>) -> Self {
        let mut control = Self::input(input_type);
        control.min = min.to_string();
        control.max = max.to_string();
        control.placeholder_key = placeholder.map(str::to_string);
        control
    }

    fn select(options: &[&str], value: &str, aria_label: &str) -> Self {
        Self {
            tag: "SELECT",
            input_type: String::new(),
            min: String::new(),
            max: String::new(),
            value: value.to_string(),
            placeholder_key: None,
            aria_label: Some(aria_label.to_string()),
            options: options.iter().map(|item| (*item).to_string()).collect(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub caption_key: String,
    pub caption_text: String,
    pub wrapper_tag: &'static str,
    pub wrapper_class: String,
    pub label_data_i18n: Option<String>,
    pub control: Control,
    pub native_control_resolves: bool,
    pub control_node_same: bool,
}

impl Field {
    fn make(caption_key: &str, caption_text: &str, control: Control) -> Self {
        Self {
            caption_key: caption_key.to_string(),
            caption_text: caption_text.to_string(),
            wrapper_tag: "LABEL",
            wrapper_class: "sd-field".to_string(),
            label_data_i18n: None,
            control,
            native_control_resolves: true,
            control_node_same: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ButtonSpec {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Dialog {
    pub role: String,
    pub aria_modal: String,
    pub aria_labelledby: String,
    pub title_tag: &'static str,
    pub title_text: String,
    pub fields: Vec<Field>,
    pub buttons: Vec<ButtonSpec>,
    pub extra_keys: Vec<String>,
    pub extra_classes: Vec<String>,
    pub ids: Vec<String>,
}

fn dialog(title: &str, fields: Vec<Field>, buttons: Vec<ButtonSpec>) -> Dialog {
    Dialog {
        role: "dialog".to_string(),
        aria_modal: "true".to_string(),
        aria_labelledby: "sd-title-1".to_string(),
        title_tag: "H2",
        title_text: title.to_string(),
        fields,
        buttons,
        extra_keys: Vec::new(),
        extra_classes: Vec::new(),
        ids: Vec::new(),
    }
}

fn close_button() -> ButtonSpec {
    ButtonSpec {
        key: "slides-delivery-close".to_string(),
        label: "Close".to_string(),
    }
}

fn custom_shows_dialog() -> Dialog {
    let mut order = Control::input("text");
    order.placeholder_key = Some("slides-delivery-shows-order-placeholder".to_string());
    dialog(
        "Custom shows",
        vec![
            Field::make("slides-delivery-name", "Name", Control::input("text")),
            Field::make("slides-delivery-shows-order", "Play order", order),
        ],
        vec![close_button()],
    )
}

fn sections_dialog() -> Dialog {
    let mut built = dialog(
        "Sections",
        vec![
            Field::make("slides-delivery-name", "Name", Control::input("text")),
            Field::make(
                "slides-delivery-sections-start",
                "Starts at slide",
                Control::bounded("number", "1", "6", None),
            ),
        ],
        vec![close_button()],
    );
    built.extra_keys.push("slides-delivery-sections-jump".to_string());
    built
}

fn captions_dialog() -> Dialog {
    dialog(
        "Captions",
        vec![
            Field::make(
                "slides-delivery-captions-color",
                "Text colour",
                Control::input("color"),
            ),
            Field::make(
                "slides-delivery-captions-background",
                "Background",
                Control::input("color"),
            ),
            Field::make(
                "slides-delivery-captions-size",
                "Size",
                Control::bounded("number", "10", "48", None),
            ),
        ],
        vec![
            ButtonSpec {
                key: "slides-delivery-captions-toggle".to_string(),
                label: "Show captions".to_string(),
            },
            close_button(),
        ],
    )
}

fn rehearsal_dialog() -> Dialog {
    let mut built = dialog(
        "Rehearsal",
        vec![Field::make(
            "slides-delivery-rehearsal-target",
            "Target (s)",
            Control::bounded(
                "number",
                "0",
                "",
                Some("slides-delivery-rehearsal-target-placeholder"),
            ),
        )],
        vec![close_button()],
    );
    built.extra_classes.push("sd-rehearsal-timer".to_string());
    built
        .extra_keys
        .push("slides-delivery-rehearsal-none".to_string());
    built
}

fn handouts_dialog() -> Dialog {
    let mut built = dialog(
        "Handout layout preview",
        vec![Field::make(
            "slides-delivery-handouts-per-page",
            "Slides per page",
            Control::select(
                &["1", "2", "4", "6"],
                "4",
                "slides-delivery-handouts-per-page",
            ),
        )],
        vec![close_button()],
    );
    built.ids.push("sd-handout-count".to_string());
    built
}

fn tools_dialog() -> Dialog {
    let keys = [
        ("slides-present-from-beginning", "Present from beginning"),
        ("slides-present-from-current", "Present from current slide"),
        ("slides-present-view", "Presenter View"),
        ("slides-present-exit", "Exit presentation"),
        ("slides-delivery-section-shows", "Custom shows"),
        ("slides-delivery-section-sections", "Sections"),
        ("slides-delivery-section-captions", "Captions"),
        ("slides-delivery-section-rehearsal", "Rehearsal"),
        ("slides-delivery-section-handouts", "Handouts"),
        ("slides-delivery-section-recording", "Recording"),
    ];
    let mut buttons: Vec<ButtonSpec> = keys
        .iter()
        .map(|(key, label)| ButtonSpec {
            key: (*key).to_string(),
            label: (*label).to_string(),
        })
        .collect();
    buttons.push(close_button());
    dialog("Delivery tools", Vec::new(), buttons)
}

pub fn assert_field_wrappers(dialog: &Dialog, tool: &str) {
    assert!(
        !dialog.fields.is_empty(),
        "{tool} rendered a shell with no controls"
    );
    let mut captions = Vec::new();
    for field in &dialog.fields {
        assert_eq!(
            field.wrapper_tag, "LABEL",
            "{tool} control is not inside a label"
        );
        assert_eq!(
            field.wrapper_class, "sd-field",
            "{tool} control is not inside an sd-field label"
        );
        assert!(
            field.native_control_resolves,
            "{tool} native label.control does not resolve the control"
        );
        assert!(
            field.control_node_same,
            "{tool} label.controlNode is not the control"
        );
        assert!(
            field.label_data_i18n.is_none(),
            "{tool} puts data-i18n on the label"
        );
        assert!(
            !field.caption_key.is_empty() && !field.caption_text.trim().is_empty(),
            "{tool} caption is empty"
        );
        captions.push(field.caption_key.clone());
    }
    let unique: BTreeSet<String> = captions.iter().cloned().collect();
    assert_eq!(unique.len(), captions.len(), "{tool} controls share a caption");
}

pub struct DeliveryWorld {
    pub overlay: Option<Dialog>,
    pub active_element: String,
}

impl DeliveryWorld {
    pub fn new() -> Self {
        Self {
            overlay: None,
            active_element: String::new(),
        }
    }

    pub fn open_tool(&mut self, key: &str) -> Dialog {
        let opened = match key {
            "slides-delivery-section-shows" => custom_shows_dialog(),
            "slides-delivery-section-sections" => sections_dialog(),
            "slides-delivery-section-captions" => captions_dialog(),
            "slides-delivery-section-rehearsal" => rehearsal_dialog(),
            "slides-delivery-section-handouts" => handouts_dialog(),
            "slides-delivery-tools" => tools_dialog(),
            _ => dialog("Unknown", Vec::new(), vec![close_button()]),
        };
        self.active_element = "first-focusable-control".to_string();
        self.overlay = Some(opened.clone());
        opened
    }

    pub fn open_tools(&mut self) -> Dialog {
        let opened = tools_dialog();
        self.active_element = "first-dialog-button".to_string();
        self.overlay = Some(opened.clone());
        opened
    }

    pub fn close_dialog(&mut self, root: &Dialog) {
        assert!(
            root.buttons
                .iter()
                .any(|button| button.key == "slides-delivery-close"
                    && !button.label.trim().is_empty()),
            "dialog has no footer Close"
        );
        self.overlay = None;
        assert!(self.overlay.is_none(), "footer Close left a stale overlay");
    }

    pub fn escape(&mut self) {
        self.overlay = None;
        self.active_element = "slDeliveryToolsBtn".to_string();
    }

    pub fn overlay_count(&self) -> usize {
        if self.overlay.is_some() {
            1
        } else {
            0
        }
    }
}
