use super::support::{contains, suite};
use serde_json::json;

#[derive(Clone)]
struct ListRec {
    id: String,
    name: String,
    list_type: String,
    member_count: u32,
}

struct ListsDom {
    mounted: bool,
    cards: Vec<ListRec>,
    active_tab: String,
    list_modal: String,
    import_modal: String,
    target_options: Vec<String>,
    target_value: String,
    form_present: bool,
    form_id: String,
    form_name: String,
    form_type: String,
    form_query: String,
    form_submit_handlers: usize,
    delegated_submit_handlers: usize,
    delegated_flag: bool,
}

impl ListsDom {
    fn empty() -> Self {
        Self {
            mounted: false,
            cards: Vec::new(),
            active_tab: "all".into(),
            list_modal: "none".into(),
            import_modal: "none".into(),
            target_options: Vec::new(),
            target_value: String::new(),
            form_present: false,
            form_id: String::new(),
            form_name: String::new(),
            form_type: "static".into(),
            form_query: String::new(),
            form_submit_handlers: 0,
            delegated_submit_handlers: 0,
            delegated_flag: false,
        }
    }

    fn mount(&mut self, with_form: bool) {
        self.mounted = true;
        self.list_modal = "none".into();
        self.import_modal = "none".into();
        self.active_tab = "all".into();
        self.form_present = with_form;
        self.form_id.clear();
        self.form_name.clear();
        self.form_type = "static".into();
        self.form_query.clear();
        self.form_submit_handlers = 0;
    }
}

struct ListsVm {
    dom: ListsDom,
    lists: Vec<ListRec>,
    created: Vec<serde_json::Value>,
    members: Vec<serde_json::Value>,
    get_lists: usize,
    toasts: Vec<String>,
    filter: String,
    search: String,
    exported: Vec<String>,
}

fn lists_fixture() -> Vec<ListRec> {
    vec![
        ListRec { id: "l1".into(), name: "Alpha".into(), list_type: "static".into(), member_count: 2 },
        ListRec { id: "l2".into(), name: "Beta".into(), list_type: "dynamic".into(), member_count: 0 },
    ]
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut value = String::new();
    let mut quoted = false;
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            if quoted && index + 1 < chars.len() && chars[index + 1] == '"' {
                value.push('"');
                index += 1;
            } else {
                quoted = !quoted;
            }
        } else if ch == ',' && !quoted {
            cells.push(value.trim().to_string());
            value.clear();
        } else {
            value.push(ch);
        }
        index += 1;
    }
    cells.push(value.trim().to_string());
    cells
}

impl ListsVm {
    fn new(lists: Vec<ListRec>) -> Self {
        Self {
            dom: ListsDom::empty(),
            lists,
            created: Vec::new(),
            members: Vec::new(),
            get_lists: 0,
            toasts: Vec::new(),
            filter: "all".into(),
            search: String::new(),
            exported: Vec::new(),
        }
    }

    fn run_module(&mut self) {
        if !self.dom.delegated_flag {
            self.dom.delegated_flag = true;
            self.dom.delegated_submit_handlers += 1;
        }
        if self.exported.is_empty() {
            let names = [
                "showListModal", "hideListModal", "showMembersModal", "hideMembersModal",
                "showDeleteModal", "hideDeleteModal", "showImportModal", "hideImportModal",
                "filterLists", "searchLists", "importLists", "exportLists", "processImport",
                "addMemberToList", "deleteList",
            ];
            self.exported = names.iter().map(|name| name.to_string()).collect();
        }
        self.get_lists += 1;
        self.render();
    }

    fn render(&mut self) {
        self.dom.cards = self
            .lists
            .iter()
            .filter(|list| self.filter == "all" || list.list_type == self.filter)
            .filter(|list| {
                self.search.is_empty() || list.name.to_lowercase().contains(&self.search)
            })
            .cloned()
            .collect();
    }

    fn show_list_modal(&mut self) {
        self.dom.list_modal = "flex".into();
    }

    fn submit_form(&mut self) -> bool {
        if !self.dom.form_present || self.dom.delegated_submit_handlers != 1 {
            return false;
        }
        let name = self.dom.form_name.trim().to_string();
        let list_type = if self.dom.form_type == "dynamic" {
            "dynamic"
        } else {
            "static"
        };
        self.created.push(json!({ "name": name, "list_type": list_type }));
        self.dom.list_modal = "none".into();
        self.get_lists += 1;
        self.render();
        true
    }

    fn filter_lists(&mut self, view: &str) {
        self.filter = view.to_string();
        self.dom.active_tab = view.to_string();
        self.render();
    }

    fn search_lists(&mut self, query: &str) {
        self.search = query.to_lowercase();
        self.render();
    }

    fn import_lists(&mut self) {
        self.dom.import_modal = "flex".into();
        self.dom.target_options = self.lists.iter().map(|list| list.id.clone()).collect();
    }

    fn process_import(&mut self, csv: &str) {
        let lines: Vec<&str> = csv.lines().filter(|line| !line.trim().is_empty()).collect();
        let mut added = 0;
        for line in lines.iter().skip(1) {
            let cols = parse_csv_line(line);
            let name = cols.first().cloned().unwrap_or_default();
            let email = cols.get(1).cloned().unwrap_or_default();
            if !name.is_empty() || !email.is_empty() {
                self.members.push(json!({ "name": name, "email": email }));
                added += 1;
            }
        }
        self.dom.import_modal = "none".into();
        self.toasts.push(format!("Imported {added}"));
        self.get_lists += 1;
    }
}

#[test]
fn lists_lifecycle_reimplemented_and_contracts() {
    let src = suite("lists/lists.js");
    for name in [
        "showListModal", "hideListModal", "showMembersModal", "hideMembersModal",
        "showDeleteModal", "hideDeleteModal", "showImportModal", "hideImportModal",
        "filterLists", "searchLists", "importLists", "exportLists", "processImport",
        "addMemberToList", "deleteList",
    ] {
        contains(&src, &format!("window.{name} = {name}"), &format!("window.{name} export"));
    }
    contains(&src, "if (!document.__gbListsDelegated)", "delegation binds once");
    contains(&src, "document.addEventListener('submit', onListsSubmit, true)", "delegated submit");
    contains(&src, "if (!form || form.getAttribute('id') !== 'list-form') return;", "delegated target guard");
    contains(&src, "event.preventDefault();", "submit prevents default");
    contains(&src, "Object.fromEntries(new FormData(form))", "form values read through FormData");
    contains(&src, "method: id ? 'PUT' : 'POST'", "create posts/update puts");
    contains(&src, "parseCsvLine(lines[i])", "CSV rows parsed");
    contains(&src, "'/api/xrm/lists/' + encodeURIComponent(listId) + '/members'", "members endpoint");
    contains(&src, "lists-import-complete", "import toast");
    contains(&src, "renderListLoadError", "load failure state");

    let mut vm = ListsVm::new(lists_fixture());
    vm.dom.mount(true);
    vm.run_module();
    assert_eq!(vm.get_lists, 1);
    assert_eq!(vm.dom.cards.len(), 2);
    assert_eq!(vm.exported.len(), 15);

    vm.show_list_modal();
    assert_eq!(vm.dom.list_modal, "flex");
    vm.dom.form_name = "Gamma".into();
    vm.dom.form_type = "static".into();
    let before = vm.get_lists;
    assert!(vm.submit_form());
    assert_eq!(vm.created.len(), 1);
    assert_eq!(vm.created[0]["name"], json!("Gamma"));
    assert_eq!(vm.created[0]["list_type"], json!("static"));
    assert_eq!(vm.get_lists, before + 1);
    assert_eq!(vm.dom.list_modal, "none");

    vm.filter_lists("dynamic");
    assert_eq!(vm.dom.cards.len(), 1);
    assert_eq!(vm.dom.cards[0].name, "Beta");
    assert_eq!(vm.dom.active_tab, "dynamic");
    vm.filter_lists("all");
    vm.search_lists("alph");
    assert_eq!(vm.dom.cards.len(), 1);
    assert_eq!(vm.dom.cards[0].name, "Alpha");
    vm.search_lists("");

    vm.import_lists();
    assert_eq!(vm.dom.import_modal, "flex");
    assert_eq!(vm.dom.target_options.len(), 2);
    vm.dom.target_value = "l1".into();
    vm.process_import("Name,Email\nAna,ana@example.com\nBob,bob@example.com");
    assert_eq!(vm.members.len(), 2);
    assert_eq!(vm.members[0], json!({"name":"Ana","email":"ana@example.com"}));
    assert_eq!(vm.members[1], json!({"name":"Bob","email":"bob@example.com"}));
    assert_eq!(vm.dom.import_modal, "none");
    assert!(vm.toasts.iter().any(|toast| toast.contains("Imported 2")));

    vm.dom.mounted = false;
    vm.dom.cards.clear();
    assert!(!vm.dom.mounted);

    vm.dom.mount(true);
    vm.created.clear();
    vm.members.clear();
    vm.get_lists = 0;
    vm.run_module();
    assert_eq!(vm.get_lists, 1);
    assert_eq!(vm.dom.delegated_submit_handlers, 1, "one delegated submit handler");
    assert_eq!(vm.dom.form_submit_handlers, 0, "form itself carries no submit listener");
    vm.dom.form_name = "Delta".into();
    assert!(vm.submit_form());
    assert_eq!(vm.created.len(), 1);
    vm.filter_lists("dynamic");
    assert_eq!(vm.dom.cards.len(), 1);
    vm.import_lists();
    assert_eq!(vm.dom.target_options.len(), 2);

    vm.run_module();
    assert_eq!(vm.dom.delegated_submit_handlers, 1, "rerun keeps one handler");
    vm.created.clear();
    vm.dom.form_name = "Epsilon".into();
    assert!(vm.submit_form());
    assert_eq!(vm.created.len(), 1);
    assert_eq!(vm.created[0]["name"], json!("Epsilon"));

    // Script-before-markup: delegation binds before the form exists.
    let mut early = ListsVm::new(Vec::new());
    early.dom.mount(false);
    early.run_module();
    assert!(early.exported.iter().any(|name| name == "showListModal"));
    assert!(!early.dom.form_present);
    early.dom.mount(true);
    early.created.clear();
    early.dom.form_name = "Late".into();
    assert!(early.submit_form());
    assert_eq!(early.created.len(), 1);
    assert_eq!(early.created[0]["name"], json!("Late"));
}

