use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub path: String,
}

#[derive(Clone, Debug)]
pub enum Responder {
    Ok(Value),
    HttpError(u16, Value),
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct StatusModel {
    pub hidden: bool,
    pub text: String,
    pub retry_label: Option<String>,
}

pub struct RecycleModel {
    responder: Responder,
    current_items: Vec<Item>,
    pub list_text: String,
    pub empty_disabled: bool,
    pub status: StatusModel,
    pub toasts: Vec<Toast>,
    pub confirm_calls: usize,
    pub running: bool,
}

fn item_from_value(value: &Value) -> Option<Item> {
    let object = value.as_object()?;
    let id = object.get("id")?.as_str()?.to_string();
    let path = match object.get("path").and_then(Value::as_str) {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    Some(Item { id, path })
}

impl RecycleModel {
    pub fn boot() -> Self {
        let initial = serde_json::json!([{ "id": "1", "path": "/docs/Plan.pdf" }]);
        let mut model = Self {
            responder: Responder::Ok(initial),
            current_items: Vec::new(),
            list_text: String::new(),
            empty_disabled: false,
            status: StatusModel {
                hidden: true,
                text: String::new(),
                retry_label: None,
            },
            toasts: Vec::new(),
            confirm_calls: 0,
            running: false,
        };
        model.load();
        model
    }

    pub fn set_responder(&mut self, responder: Responder) {
        self.responder = responder;
    }

    fn hide_status(&mut self) {
        self.status.hidden = true;
        self.status.text.clear();
        self.status.retry_label = None;
    }

    fn show_load_failure(&mut self) {
        self.current_items.clear();
        self.empty_disabled = true;
        self.list_text = "Could not load trash.".to_string();
        self.status.hidden = false;
        self.status.text = "Could not load trash.".to_string();
        self.status.retry_label = Some("Retry".to_string());
    }

    pub fn load(&mut self) {
        if self.running {
            return;
        }
        self.hide_status();
        self.current_items.clear();
        self.empty_disabled = true;
        self.list_text = "Loading…".to_string();
        let responder = self.responder.clone();
        match responder {
            Responder::HttpError(_status, _body) => {
                self.show_load_failure();
            }
            Responder::Ok(value) => {
                let array = match value.as_array() {
                    Some(rows) => rows.clone(),
                    None => {
                        self.show_load_failure();
                        return;
                    }
                };
                let mut items = Vec::new();
                for row in &array {
                    if let Some(item) = item_from_value(row) {
                        items.push(item);
                    }
                }
                if items.is_empty() {
                    self.current_items.clear();
                    self.list_text = "Trash is empty.".to_string();
                    self.empty_disabled = true;
                    return;
                }
                self.list_text = items
                    .iter()
                    .map(|item| item.path.clone())
                    .collect::<Vec<_>>()
                    .join(" ");
                self.current_items = items;
                self.empty_disabled = false;
            }
        }
    }

    pub fn retry_click(&mut self) {
        if self.status.retry_label.is_some() {
            self.load();
        }
    }

    pub fn empty(&mut self) {
        if self.running {
            return;
        }
        if self.current_items.is_empty() {
            self.toasts.push(Toast {
                message: "There is nothing to delete.".to_string(),
            });
            return;
        }
        self.confirm_calls += 1;
    }

    pub fn empty_is_available(&self) -> bool {
        true
    }
}
