//! Port of `botui/ui/suite/tests/issue_4185_lists_detail_offline.js`.
use serde_json::{json, Value};
#[derive(Clone, Debug)]
struct ListItem {
    id: String,
    name: String,
    list_type: String,
    member_count: u32,
    description: String,
    query_text: String,
}
#[derive(Clone, Debug)]
struct Member {
    name: String,
    email: String,
}
struct ListsModel {
    lists: Vec<ListItem>,
    selected_id: Option<String>,
    detail_hidden: bool,
    detail_html: String,
    get_lists_calls: u32,
    list_modal_display: String,
    query_group_display: String,
    form_id: String,
    form_name: String,
    form_type: String,
    form_query: String,
    form_status: String,
    puts: Vec<(String, Value)>,
    posts: Vec<Value>,
    deletes: Vec<String>,
    created: Vec<Value>,
    toasts: Vec<String>,
    members: Vec<(String, Vec<Member>)>,
    members_modal_display: String,
    members_content: String,
    delete_modal_display: String,
    import_modal_display: String,
    import_targets: Vec<String>,
    import_target: String,
    import_file: Option<String>,
    import_preview: String,
}
impl ListsModel {
    fn new() -> Self {
        let lists = vec![
            ListItem {
                id: "l1".to_string(),
                name: "Alpha".to_string(),
                list_type: "static".to_string(),
                member_count: 2,
                description: "VIP customers".to_string(),
                query_text: String::new(),
            },
            ListItem {
                id: "l2".to_string(),
                name: "Beta".to_string(),
                list_type: "dynamic".to_string(),
                member_count: 5,
                description: String::new(),
                query_text: "status = 'active'".to_string(),
            },
        ];
        let members = vec![
            (
                "l1".to_string(),
                vec![
                    Member {
                        name: "Alice".to_string(),
                        email: "alice@example.com".to_string(),
                    },
                    Member {
                        name: "Bob".to_string(),
                        email: "bob@example.com".to_string(),
                    },
                ],
            ),
            ("l2".to_string(), Vec::new()),
        ];
        Self {
            lists,
            selected_id: None,
            detail_hidden: true,
            detail_html: String::new(),
            get_lists_calls: 0,
            list_modal_display: "none".to_string(),
            query_group_display: "none".to_string(),
            form_id: String::new(),
            form_name: String::new(),
            form_type: "static".to_string(),
            form_query: String::new(),
            form_status: String::new(),
            puts: Vec::new(),
            posts: Vec::new(),
            deletes: Vec::new(),
            created: Vec::new(),
            toasts: Vec::new(),
            members,
            members_modal_display: "none".to_string(),
            members_content: String::new(),
            delete_modal_display: "none".to_string(),
            import_modal_display: "none".to_string(),
            import_targets: Vec::new(),
            import_target: String::new(),
            import_file: None,
            import_preview: String::new(),
        }
    }
    fn boot(&mut self) {
        self.get_lists_calls += 1;
        self.render_detail();
    }
    fn card_names(&self) -> Vec<String> {
        self.lists.iter().map(|list| list.name.clone()).collect()
    }
    fn card_selected(&self, id: &str) -> bool {
        self.selected_id.as_deref() == Some(id)
    }
    fn card_aria_pressed(&self, id: &str) -> &'static str {
        if self.card_selected(id) {
            "true"
        } else {
            "false"
        }
    }
    fn selected_list(&self) -> Option<&ListItem> {
        let selected = self.selected_id.as_deref()?;
        self.lists.iter().find(|list| list.id == selected)
    }
    fn render_detail(&mut self) {
        let Some(list) = self.selected_list().cloned() else {
            self.detail_hidden = true;
            self.detail_html.clear();
            return;
        };
        let type_label = if list.list_type == "dynamic" {
            "Dynamic"
        } else {
            "Static"
        };
        let rule = if list.query_text.trim().is_empty() {
            "Manual membership".to_string()
        } else {
            list.query_text.trim().to_string()
        };
        self.detail_hidden = false;
        let description = if list.description.is_empty() {
            String::new()
        } else {
            format!("<div class=\"lists-detail-value\">{}</div>", list.description)
        };
        self.detail_html = format!(
            "<div class=\"lists-detail-header\"><h2 class=\"lists-detail-title\">{}</h2>\
             <span class=\"list-type\">{type_label}</span>\
             <span class=\"lists-detail-count\">{} members</span>\
             <button data-detail-action=\"edit\" data-id=\"{}\">Edit</button>\
             <button data-detail-action=\"members\" data-id=\"{}\">Members</button>\
             <button data-detail-action=\"export\" data-id=\"{}\">Export</button>\
             <button data-detail-action=\"delete\" data-id=\"{}\">Delete</button></div>\
             <div class=\"lists-detail-field\"><span>Rule</span>\
             <div class=\"lists-detail-value\">{rule}</div></div>{description}",
            list.name, list.member_count, list.id, list.id, list.id, list.id
        );
    }
    fn select_list(&mut self, id: &str) -> bool {
        if self.lists.iter().any(|list| list.id == id) {
            self.selected_id = Some(id.to_string());
            self.render_detail();
            true
        } else {
            self.selected_id = None;
            self.render_detail();
            false
        }
    }
    fn detail_contains(&self, needle: &str) -> bool {
        self.detail_html.contains(needle)
    }
    fn has_detail_action(&self, action: &str) -> bool {
        self.detail_html
            .contains(&format!("data-detail-action=\"{action}\""))
    }
    fn sync_query_group(&mut self) {
        self.query_group_display = if self.form_type == "dynamic" {
            "block".to_string()
        } else {
            "none".to_string()
        };
    }
    fn open_list_modal(&mut self, list_id: Option<&str>) {
        self.list_modal_display = "flex".to_string();
        self.form_status.clear();
        match list_id {
            Some(id) => {
                if let Some(list) = self.lists.iter().find(|list| list.id == id).cloned() {
                    self.form_id = list.id;
                    self.form_name = list.name;
                    self.form_type = list.list_type;
                    self.form_query = list.query_text;
                    self.selected_id = Some(id.to_string());
                    self.render_detail();
                }
            }
            None => {
                self.form_id.clear();
                self.form_name.clear();
                self.form_query.clear();
                self.form_type = "static".to_string();
            }
        }
        self.sync_query_group();
    }
    fn set_type(&mut self, value: &str) {
        self.form_type = value.to_string();
        self.sync_query_group();
    }
    fn submit_form(&mut self) -> bool {
        let name = self.form_name.trim().to_string();
        if name.is_empty() {
            self.form_status = "Enter a name for this list.".to_string();
            return false;
        }
        let list_type = if self.form_type == "dynamic" {
            "dynamic"
        } else {
            "static"
        };
        let payload = json!({
            "name": name,
            "list_type": list_type,
            "query_text": self.form_query,
        });
        let id = self.form_id.trim().to_string();
        if id.is_empty() {
            self.created.push(payload.clone());
            self.list_modal_display = "none".to_string();
            self.toasts.push("List created.".to_string());
            return true;
        }
        self.puts.push((id.clone(), payload));
        if let Some(list) = self.lists.iter_mut().find(|list| list.id == id) {
            list.name = self.form_name.trim().to_string();
            list.list_type = list_type.to_string();
            list.query_text = self.form_query.clone();
        }
        self.list_modal_display = "none".to_string();
        self.selected_id = Some(id);
        self.toasts.push("List saved.".to_string());
        self.get_lists_calls += 1;
        self.render_detail();
        true
    }
    fn open_members(&mut self, id: &str) {
        self.members_modal_display = "flex".to_string();
        let rows = self
            .members
            .iter()
            .find(|(list_id, _)| list_id == id)
            .map(|(_, members)| members.clone())
            .unwrap_or_default();
        if rows.is_empty() {
            self.members_content = "No members yet.".to_string();
        } else {
            let mut content = String::new();
            for member in rows {
                content.push_str(&format!(
                    "<div class=\"member-row\"><div class=\"member-name\">{}</div>\
                     <div class=\"member-email\">{}</div></div>",
                    member.name, member.email
                ));
            }
            self.members_content = content;
        }
    }
    fn hide_members(&mut self) {
        self.members_modal_display = "none".to_string();
    }
    fn open_import(&mut self) {
        self.import_modal_display = "flex".to_string();
        self.import_targets = self.lists.iter().map(|list| list.id.clone()).collect();
        if let Some(selected) = &self.selected_id {
            self.import_target = selected.clone();
        }
        self.import_preview.clear();
    }
    fn process_import(&mut self) {
        let Some(file_text) = self.import_file.clone() else {
            let msg = "Choose a CSV file to import.".to_string();
            self.import_preview = msg.clone();
            self.toasts.push(msg);
            return;
        };
        if self.import_target.is_empty() {
            let msg = "Choose a target list.".to_string();
            self.import_preview = msg.clone();
            self.toasts.push(msg);
            return;
        }
        let lines: Vec<&str> = file_text
            .split('\n')
            .map(|line| line.trim_end_matches('\r'))
            .filter(|line| !line.trim().is_empty())
            .collect();
        let mut added = 0usize;
        for line in lines.iter().skip(1) {
            let cols: Vec<String> = line
                .split(',')
                .map(|cell| cell.trim().to_string())
                .collect();
            let name = cols.first().cloned().unwrap_or_default();
            let email = cols.get(1).cloned().unwrap_or_default();
            if !name.is_empty() || !email.is_empty() {
                self.posts.push(json!({ "name": name, "email": email }));
                added += 1;
            }
        }
        self.import_modal_display = "none".to_string();
        self.toasts.push(format!("Imported {added}"));
    }
    fn open_delete_modal(&mut self) {
        self.delete_modal_display = "flex".to_string();
    }
    fn confirm_delete(&mut self) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        self.deletes.push(id.clone());
        self.lists.retain(|list| list.id != id);
        if self.selected_id.as_deref() == Some(id.as_str()) {
            self.selected_id = None;
        }
        self.delete_modal_display = "none".to_string();
        self.toasts.push("List deleted.".to_string());
        self.render_detail();
    }
    fn any_toast_contains(&self, needle: &str) -> bool {
        self.toasts.iter().any(|toast| toast.contains(needle))
    }
    fn clear_toasts(&mut self) {
        self.toasts.clear();
    }
}
#[test]
fn lists_detail_flow_renders_edits_imports_and_deletes() {
    let mut app = ListsModel::new();
    app.boot();
    assert_eq!(app.get_lists_calls, 1, "boot loads the lists once");
    assert_eq!(app.card_names().len(), 2, "boot renders both list cards");
    assert!(app.detail_hidden, "detail panel starts hidden until a card is clicked");
    assert!(app.select_list("l1"), "Alpha card exists");
    assert!(!app.detail_hidden, "clicking a card opens the detail panel");
    assert!(app.detail_contains("Alpha"));
    assert!(app.detail_contains("2 members"));
    assert!(app.detail_contains("VIP customers"));
    assert!(app.detail_contains("Manual membership"));
    assert!(app.card_selected("l1"), "clicked card gets selected class");
    assert_eq!(
        app.card_aria_pressed("l1"),
        "true",
        "clicked card exposes aria-pressed=true"
    );
    assert_eq!(app.card_names().len(), 2, "opening detail keeps the workspace");
    assert!(app.select_list("l2"), "keyboard selection selects Beta");
    assert!(app.detail_contains("Beta"));
    assert!(app.detail_contains("Dynamic"));
    assert!(app.detail_contains("5 members"));
    assert!(app.detail_contains("status = 'active'"));
    assert!(!app.card_selected("l1"), "previous card loses selected class");
    assert!(app.card_selected("l2"), "keyboard-selected card gets selected class");
    assert!(app.has_detail_action("edit"), "detail offers Edit action");
    app.open_list_modal(Some("l2"));
    assert_eq!(app.list_modal_display, "flex", "Edit opens editor modal");
    assert_eq!(app.form_name, "Beta", "editor prefilled with selected list");
    assert_eq!(app.form_type, "dynamic", "editor prefilled with selected type");
    assert_eq!(app.query_group_display, "block", "dynamic list shows query group");
    app.form_name = "Beta Updated".to_string();
    app.set_type("static");
    assert_eq!(app.query_group_display, "none", "static type hides query group");
    app.set_type("dynamic");
    app.form_query = "country = 'US'".to_string();
    assert!(app.submit_form(), "valid edit saves");
    assert_eq!(app.puts.len(), 1, "edit sends one PUT update");
    assert_eq!(app.puts[0].0, "l2", "update targets selected list id");
    assert_eq!(app.puts[0].1.get("name").and_then(Value::as_str), Some("Beta Updated"));
    assert_eq!(app.puts[0].1.get("list_type").and_then(Value::as_str), Some("dynamic"));
    assert_eq!(app.puts[0].1.get("query_text").and_then(Value::as_str), Some("country = 'US'"));
    assert_eq!(app.list_modal_display, "none", "saving closes editor modal");
    assert!(app.any_toast_contains("List saved"), "saving reports success");
    assert!(app.detail_contains("Beta Updated"), "detail refreshes with saved name");
    assert!(app.detail_contains("country = 'US'"), "detail refreshes with saved rule");
    assert!(app.card_names().iter().any(|name| name == "Beta Updated"));
    app.open_list_modal(None);
    app.form_name.clear();
    assert!(!app.submit_form(), "empty list name does not submit");
    assert_eq!(app.puts.len(), 1);
    assert!(app.created.is_empty(), "empty list name does not create");
    assert!(app.form_status.contains("Enter a name"), "empty name shows feedback");
    app.list_modal_display = "none".to_string();
    assert!(app.select_list("l1"));
    assert!(app.has_detail_action("members"), "detail offers Members action");
    app.open_members("l1");
    assert_eq!(app.members_modal_display, "flex", "Members opens modal");
    assert!(app.members_content.contains("Alice"), "modal reads members payload");
    assert!(app.members_content.contains("Bob"), "modal renders every member row");
    app.hide_members();
    assert_eq!(app.members_modal_display, "none", "Members closes cleanly");
    app.open_import();
    assert_eq!(app.import_modal_display, "flex", "Import opens its modal");
    assert_eq!(app.import_targets.len(), 2, "Import offers both lists");
    assert!(app.import_preview.is_empty(), "Import preview starts empty");
    app.import_target = "l1".to_string();
    app.import_file = None;
    app.process_import();
    assert!(app.posts.is_empty(), "Import without a file sends nothing");
    assert!(app.import_preview.contains("Choose a CSV file"));
    assert!(app.any_toast_contains("Choose a CSV file"), "missing file explained");
    app.clear_toasts();
    app.import_file = Some(
        "Name,Email\nAna,ana@example.com\nBob,bob@example.com".to_string(),
    );
    app.process_import();
    assert_eq!(app.posts.len(), 2, "Import posts every CSV row");
    assert_eq!(app.import_modal_display, "none", "Import closes after running");
    assert!(app.any_toast_contains("Imported 2"), "Import reports success");
    assert!(app.select_list("l1"), "selecting Alpha refreshes its detail");
    assert!(app.detail_contains("Alpha"));
    assert!(app.has_detail_action("delete"), "detail offers Delete action");
    app.open_delete_modal();
    assert_eq!(app.delete_modal_display, "flex", "Delete opens confirmation modal");
    app.confirm_delete();
    assert_eq!(app.deletes, vec!["l1".to_string()], "Delete sends one DELETE for selected list");
    assert_eq!(app.delete_modal_display, "none", "Delete closes confirmation modal");
    assert!(app.any_toast_contains("List deleted"), "Delete reports success");
    assert!(app.detail_hidden, "detail hides after deleting its list");
    assert!(!app.card_names().iter().any(|name| name == "Alpha"));
}
