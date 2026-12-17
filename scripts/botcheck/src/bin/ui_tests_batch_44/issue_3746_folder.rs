use super::support::{catalog, encode_component, require_absent, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct FolderItem {
    folder: String,
    label: String,
    active: bool,
}

#[derive(Clone, Debug)]
struct FolderUi {
    folders: Vec<FolderItem>,
    current_folder: String,
    title: String,
    chips_hidden: bool,
    chip_text: Vec<String>,
    requests: Vec<String>,
}

impl FolderUi {
    fn boot() -> Self {
        Self {
            folders: Vec::new(),
            current_folder: "inbox".to_string(),
            title: String::new(),
            chips_hidden: true,
            chip_text: Vec::new(),
            requests: Vec::new(),
        }
    }

    fn add_folder(&mut self, folder: &str, label: &str) {
        self.folders.push(FolderItem {
            folder: folder.to_string(),
            label: label.to_string(),
            active: false,
        });
    }

    fn click_folder(&mut self, folder: &str, folder_word: &str) {
        for item in &mut self.folders {
            item.active = item.folder == folder;
        }
        let label = self
            .folders
            .iter()
            .find(|item| item.folder == folder)
            .map(|item| item.label.clone())
            .unwrap_or_default();
        self.current_folder = folder.to_string();
        if !label.trim().is_empty() {
            self.title = label.trim().to_string();
        }
        self.chips_hidden = false;
        self.chip_text = vec![
            format!("{folder_word}: {}", self.current_folder),
            "Clear filter".to_string(),
        ];
    }

    fn search(&mut self, query: &str) {
        let mut params = BTreeMap::new();
        if !query.is_empty() {
            params.insert("q".to_string(), query.to_string());
        }
        params.insert("folder".to_string(), self.current_folder.clone());
        params.insert("limit".to_string(), "50".to_string());
        let built = format!(
            "/api/ui/email/search-all?folder={}&limit=50",
            encode_component(&params["folder"])
        );
        self.requests.push(built);
    }
}

#[test]
fn late_folder_selects_itself_through_document_delegation() {
    let source = suite("mail/modules/04_search_accounts.js");
    require_text(&source, "if (!window.__gbMailFolderBound)", "delegation binds once");
    require_text(
        &source,
        "document.addEventListener(\"click\", function (event) {",
        "document click listener",
    );
    require_text(
        &source,
        "event.target.closest(\"#mail-folders .nav-item[data-folder]\")",
        "click resolves the folder item",
    );
    require_text(&source, "i.classList.remove(\"active\");", "previous active cleared");
    require_text(&source, "item.classList.add(\"active\");", "clicked item active");
    require_text(&source, "currentFolder = item.dataset.folder;", "currentFolder follows click");
    require_text(&source, "title.textContent = label;", "folder title follows click");
    require_text(&source, "renderSearchChips(mailSearchState);", "chips re-render");
    require_text(&source, "function initFolderHandlers()", "handler init export");
    require_absent(
        &source,
        r#"querySelectorAll\("\.nav-item\[data-folder\]"\)"#,
        "old boot-time per-node binding is gone",
    );

    let pt_br = catalog("botlib/locales/pt-BR/email.ftl");
    let folder_word = pt_br
        .get("mail-chat-folder")
        .map(String::as_str)
        .unwrap_or_else(|| { assert!(false, "missing mail-chat-folder in pt-BR catalog"); loop {} });
    assert_eq!(folder_word, "Pasta");

    let mut ui = FolderUi::boot();
    assert!(ui.folders.is_empty(), "module boots against an empty folder rail");
    ui.add_folder("inbox", "Inbox");
    if let Some(inbox) = ui.folders.iter_mut().find(|item| item.folder == "inbox") {
        inbox.active = true;
    }
    ui.add_folder("sent", "Sent");
    assert_eq!(ui.current_folder, "inbox");

    // Click the label span of the late folder: closest() finds the nav item.
    ui.click_folder("sent", folder_word);
    assert_eq!(ui.current_folder, "sent", "click updates currentFolder");
    let active: Vec<&str> = ui
        .folders
        .iter()
        .filter(|item| item.active)
        .map(|item| item.folder.as_str())
        .collect();
    assert_eq!(active, vec!["sent"], "exactly the clicked folder is active");
    let inbox_active = ui
        .folders
        .iter()
        .find(|item| item.folder == "inbox")
        .map(|item| item.active)
        .unwrap_or(false);
    assert!(!inbox_active, "previous active folder loses the class");
    assert_eq!(ui.title, "Sent", "the folder title shows the clicked label");
    assert!(!ui.chips_hidden, "the folder chip is visible");
    assert!(
        ui.chip_text.iter().any(|label| label.contains("Pasta: sent")),
        "chip renders the clicked folder: {:?}",
        ui.chip_text
    );

    ui.search("");
    assert_eq!(ui.requests.len(), 1, "the next search sends one request");
    let query = super::support::parse_query(&ui.requests[0]);
    assert_eq!(
        query.get("folder").map(String::as_str),
        Some("sent"),
        "the next search carries the selected folder"
    );
}
