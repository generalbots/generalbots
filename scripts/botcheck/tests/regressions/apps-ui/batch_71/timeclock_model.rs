use std::collections::BTreeMap;
const OVERTIME_URL: &str = "/api/timeclock/forms/overtime";
#[derive(Clone, Debug)] pub struct Field {
    pub name: String,
    pub value: String,
}
#[derive(Clone, Debug)] pub struct Sent {
    pub session: u32,
    pub revision: u32,
    pub snapshot: BTreeMap<String, String>,
    pub employee: String,
    pub date: String,
}
#[derive(Clone, Debug)] pub struct Request {
    pub url: String,
    pub body: BTreeMap<String, String>,
}
pub struct TimeclockModel {
    pub modal_hidden: bool,
    pub form_elements: Vec<Field>,
    pub form_valid: bool,
    pub form_reset_count: u32,
    pub form_attrs: BTreeMap<String, String>,
    pub submit_attrs: BTreeMap<String, String>,
    pub open_focused: bool,
    pub dialog_status: String,
    pub page_status: String,
    pub requests: Vec<Request>,
    pub htmx_triggers: u32,
    pub overtime_pending: Option<BTreeMap<String, String>>,
    pub overtime_unconfirmed: Option<BTreeMap<String, String>>,
    pub overtime_session: u32,
    pub overtime_revision: u32,
    pub pending_sent: Option<Sent>,
}
impl TimeclockModel {
    pub fn new() -> Self {
        let fields = [
            ("employee_id", "Employee A"),
            ("date", "2026-08-10"),
            ("hours", "1"),
            ("reason", "First request"),
        ];
        let mut form_attrs = BTreeMap::new();
        form_attrs.insert("aria-busy".to_string(), "false".to_string());
        let mut submit_attrs = BTreeMap::new();
        submit_attrs.insert("aria-disabled".to_string(), "false".to_string());
        Self {
            modal_hidden: false,
            form_elements: fields
                .iter()
                .map(|(name, value)| Field {
                    name: (*name).to_string(),
                    value: (*value).to_string(),
                })
                .collect(),
            form_valid: true,
            form_reset_count: 0,
            form_attrs,
            submit_attrs,
            open_focused: false,
            dialog_status: String::new(),
            page_status: String::new(),
            requests: Vec::new(),
            htmx_triggers: 0,
            overtime_pending: None,
            overtime_unconfirmed: None,
            overtime_session: 0,
            overtime_revision: 0,
            pending_sent: None,
        }
    }
    pub fn open_click(&mut self) {
        self.overtime_session += 1;
        self.modal_hidden = false;
        self.update_controls();
        self.dialog_status = if self.overtime_pending.is_some() {
            self.pending_message()
        } else {
            String::new()
        };
    }
    pub fn cancel_click(&mut self) {
        self.overtime_session += 1;
        self.modal_hidden = true;
        if self.overtime_pending.is_some() {
            self.page_status =
                "An overtime request is still being sent. Closing only hid the form.".to_string();
        }
    }
    pub fn pending_message(&self) -> String {
        "Sending the overtime request. Closing this dialog leaves it pending.".to_string()
    }
    pub fn unconfirmed_message(&self) -> String {
        "Delivery could not be confirmed. Check Overtime before sending again.".to_string()
    }
    pub fn update_controls(&mut self) {
        let pending = self.overtime_pending.is_some();
        self.submit_attrs.insert(
            "aria-disabled".to_string(),
            if pending { "true" } else { "false" }.to_string(),
        );
        self.form_attrs.insert(
            "aria-busy".to_string(),
            if pending { "true" } else { "false" }.to_string(),
        );
    }
    pub fn set_field(&mut self, name: &str, value: &str) {
        self.overtime_revision += 1;
        for field in &mut self.form_elements {
            if field.name == name {
                field.value = value.to_string();
            }
        }
    }
    pub fn field_value(&self, name: &str) -> String {
        for field in &self.form_elements {
            if field.name == name {
                return field.value.clone();
            }
        }
        String::new()
    }
    pub fn overtime_fields(&self) -> BTreeMap<String, String> {
        let mut data = BTreeMap::new();
        for field in &self.form_elements {
            if !field.name.is_empty() {
                data.insert(field.name.clone(), field.value.clone());
            }
        }
        data
    }
    pub fn form_owns(&self, sent: &Sent) -> bool {
        sent.session == self.overtime_session
            && sent.revision == self.overtime_revision
            && sent.snapshot == self.overtime_fields()
    }
    pub fn submit_form(&mut self) -> bool {
        if self.overtime_pending.is_some() {
            self.dialog_status = self.pending_message();
            return false;
        }
        if !self.form_valid {
            return false;
        }
        let data = self.overtime_fields();
        if let Some(unconfirmed) = &self.overtime_unconfirmed {
            if &data == unconfirmed {
                self.dialog_status = self.unconfirmed_message();
                return false;
            }
        }
        let sent = Sent {
            session: self.overtime_session,
            revision: self.overtime_revision,
            snapshot: data.clone(),
            employee: match data.get("employee_id") {
                Some(value) => value.clone(),
                None => String::new(),
            },
            date: match data.get("date") {
                Some(value) => value.clone(),
                None => String::new(),
            },
        };
        let mut body = data.clone();
        body.insert("client_timezone".to_string(), "UTC".to_string());
        body.insert("client_offset_minutes".to_string(), "0".to_string());
        self.overtime_pending = Some(data);
        self.update_controls();
        self.dialog_status = self.pending_message();
        self.requests.push(Request {
            url: OVERTIME_URL.to_string(),
            body,
        });
        self.pending_sent = Some(sent);
        false
    }
    pub fn resolve_success(&mut self) {
        let sent = match self.pending_sent.clone() {
            Some(value) => value,
            None => return,
        };
        self.overtime_unconfirmed = None;
        if self.form_owns(&sent) {
            self.modal_hidden = true;
            self.overtime_session += 1;
            self.form_reset_count += 1;
            for field in &mut self.form_elements {
                field.value.clear();
            }
            self.page_status = "Overtime request sent.".to_string();
            self.dialog_status.clear();
        }
        self.htmx_triggers += 1;
        if self.overtime_pending.as_ref() == Some(&sent.snapshot) {
            self.overtime_pending = None;
        }
        self.update_controls();
        self.pending_sent = None;
    }
    pub fn resolve_refusal(&mut self, status: u32, message: &str) {
        let sent = match self.pending_sent.clone() {
            Some(value) => value,
            None => return,
        };
        let definitive = (400..500).contains(&status) && status != 408;
        if definitive {
            if self.form_owns(&sent) {
                self.dialog_status = format!("Could not send the request: {message}");
            }
        } else {
            self.overtime_unconfirmed = Some(sent.snapshot.clone());
            if self.form_owns(&sent) {
                self.dialog_status = self.unconfirmed_message();
            }
        }
        if self.overtime_pending.as_ref() == Some(&sent.snapshot) {
            self.overtime_pending = None;
        }
        self.update_controls();
        self.pending_sent = None;
    }
    pub fn reject_lost_reply(&mut self) {
        let sent = match self.pending_sent.clone() {
            Some(value) => value,
            None => return,
        };
        self.overtime_unconfirmed = Some(sent.snapshot.clone());
        if self.form_owns(&sent) {
            self.dialog_status = self.unconfirmed_message();
        }
        if self.overtime_pending.as_ref() == Some(&sent.snapshot) {
            self.overtime_pending = None;
        }
        self.update_controls();
        self.pending_sent = None;
    }
}
pub fn setup_world() -> TimeclockModel {
    let mut world = TimeclockModel::new();
    world.open_click();
    world
}
