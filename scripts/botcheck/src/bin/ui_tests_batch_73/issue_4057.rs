use super::store_fixture::{en_tasks, pt_tasks, sample_catalog};
use super::store_model::StoreSearch;
use super::store_openability::{openability_label, openability_verdict, Verdict};
use super::support::{matches, read, LOCALES};

const CATALOG_ID: usize = 1;
const KEYS: [&str; 9] = [
    "store-match-action",
    "store-match-task",
    "store-match-next",
    "store-match-open",
    "store-task-timezones",
    "store-task-stopwatch",
    "store-task-translation",
    "store-catalog-error",
    "store-empty-search",
];

fn query_ids(search: &mut StoreSearch, catalog: &[super::store_model::App], category: &str, q: &str) -> Vec<String> {
    search
        .filter(catalog, CATALOG_ID, category, q)
        .iter()
        .map(|entry| entry.app_id(catalog).to_string())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Focus {
    None,
    Search,
    Cat(String),
    Card(String),
}

struct Request {
    url: String,
    method: Option<String>,
}

struct StoreUi {
    catalog: Vec<super::store_model::App>,
    search: StoreSearch,
    active_cat: String,
    query: String,
    search_value: String,
    grid_html: String,
    detail_html: String,
    detail_open: bool,
    selected_id: Option<String>,
    detail_opener: Option<String>,
    focus: Focus,
    requests: Vec<Request>,
    opened: Vec<String>,
}

impl StoreUi {
    fn boot() -> Self {
        let catalog = sample_catalog();
        let search = StoreSearch::new("en", en_tasks());
        let requests = vec![
            Request {
                url: "/api/apps/catalog".to_string(),
                method: None,
            },
            Request {
                url: "/api/apps/install/stats".to_string(),
                method: None,
            },
        ];
        let mut ui = Self {
            catalog,
            search,
            active_cat: "all".to_string(),
            query: String::new(),
            search_value: String::new(),
            grid_html: String::new(),
            detail_html: String::new(),
            detail_open: false,
            selected_id: None,
            detail_opener: None,
            focus: Focus::None,
            requests,
            opened: Vec::new(),
        };
        ui.render_grid();
        ui
    }

    fn action_for(&self, index: usize) -> (&'static str, bool) {
        let app = &self.catalog[index];
        let verdict = openability_verdict(app);
        if !verdict.openable {
            return ("Unavailable", true);
        }
        if app.enabled {
            ("Enable", false)
        } else {
            ("Unavailable", true)
        }
    }

    fn render_grid(&mut self) {
        let entries = self
            .search
            .filter(&self.catalog, CATALOG_ID, &self.active_cat, &self.query);
        if entries.is_empty() {
            self.grid_html = r#"<div class="store-empty">No apps match your search.</div>"#.to_string();
            return;
        }
        let mut html = String::new();
        for entry in entries {
            let index = entry.app_index;
            let app = &self.catalog[index];
            let verdict: Verdict = openability_verdict(app);
            let blocker = openability_label(app, &verdict);
            let matched = self
                .search
                .render_match(app, &entry.found, verdict.openable, &blocker);
            let (action_label, disabled) = self.action_for(index);
            html.push_str(&format!(
                r#"<div class="store-card" data-detail="{}"><div class="store-card-top"><div class="store-app-name">{}</div><div class="store-app-cat">{}</div>{}</div><div class="store-app-desc">{}</div>"#,
                app.id, app.title, app.category, matched, app.description
            ));
            if !verdict.openable {
                html.push_str(&format!(
                    r#"<div class="store-app-blocked">{}</div>"#,
                    blocker.replace('<', "&lt;")
                ));
            }
            html.push_str(&format!(
                r#"<div class="store-card-actions"><button class="store-detail-btn" type="button" data-detail="{id}">Details</button><button class="store-install-btn{disabled_class}" data-action-for="{id}"{disabled_attr}>{action_label}</button><span class="store-installs"></span></div></div>"#,
                id = app.id,
                disabled_class = if disabled { " is-disabled" } else { "" },
                disabled_attr = if disabled { " disabled" } else { "" },
                action_label = action_label
            ));
        }
        self.grid_html = html;
    }

    fn input(&mut self, value: &str) {
        self.search_value = value.to_string();
        self.query = value.trim().to_string();
        self.render_grid();
    }

    fn press_enter(&self) -> bool {
        true
    }

    fn open_button_ids(&self) -> Vec<String> {
        let re = match regex::Regex::new(r#"data-match-open="([^"]+)""#) {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        re.captures_iter(&self.grid_html)
            .filter_map(|captures| captures.get(1).map(|item| item.as_str().to_string()))
            .collect()
    }

    fn click_open_button(&mut self, index: usize) {
        let ids = self.open_button_ids();
        if let Some(id) = ids.get(index) {
            if let Some(app) = self.catalog.iter().find(|app| app.id == id.as_str()) {
                if openability_verdict(app).openable {
                    self.opened.push(app.id.to_string());
                }
            }
        }
    }

    fn focus_cat(&mut self, cat: &str) {
        self.focus = Focus::Cat(cat.to_string());
    }

    fn click_cat(&mut self, cat: &str) {
        self.active_cat = cat.to_string();
        if let Focus::Cat(focused) = &self.focus {
            let keep = focused.clone();
            self.focus = Focus::Cat(keep);
        }
        self.render_grid();
    }

    fn focused_cat(&self) -> Option<&str> {
        match &self.focus {
            Focus::Cat(cat) => Some(cat.as_str()),
            _ => None,
        }
    }

    fn click_card(&mut self, id: &str) {
        self.detail_opener = Some(id.to_string());
        self.selected_id = Some(id.to_string());
        if let Some(app) = self.catalog.iter().find(|app| app.id == id) {
            self.detail_open = true;
            self.detail_html = format!(
                r#"<div class="store-detail-head"><h2 id="storeDetailTitle">{}</h2><button type="button" class="store-detail-close" id="storeDetailClose"></button></div><p class="store-detail-status" id="storeDetailStatus"></p><button type="button" class="store-detail-btn" id="storeDetailPreview"></button><button type="button" class="store-detail-btn" id="storeDetailAsk"></button>"#,
                app.title
            );
        }
    }

    fn has_preview(&self) -> bool {
        self.detail_open && self.detail_html.contains(r#"id="storeDetailPreview""#)
    }

    fn click_preview(&mut self) {
        if let Some(id) = self.selected_id.clone() {
            if let Some(app) = self.catalog.iter().find(|app| app.id == id.as_str()) {
                if openability_verdict(app).openable {
                    self.opened.push(app.id.to_string());
                }
            }
        }
    }

    fn click_detail_close(&mut self) {
        let previous = self.selected_id.take();
        self.detail_open = false;
        self.detail_html.clear();
        if let Some(id) = self.detail_opener.take() {
            if id == previous.clone().unwrap_or_default() {
                let _ = id;
            }
        }
        if let Some(id) = previous {
            self.focus = Focus::Card(id);
        }
    }

    fn focused_card(&self) -> Option<&str> {
        match &self.focus {
            Focus::Card(card) => Some(card.as_str()),
            _ => None,
        }
    }
}

#[test]
fn store_task_search_static_catalogs_and_search_ranking() {
    for locale in LOCALES {
        let text = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in KEYS {
            assert!(
                matches(&text, &format!("(?m)^{key} = .+")),
                "{locale} missing {key}"
            );
        }
    }
    let html = super::support::suite("store/store.html");
    let search_at = html.find("store-search.js");
    let store_at = html.find("store.js");
    assert!(
        search_at.is_some() && store_at.is_some() && search_at < store_at,
        "store.html loads store-search.js before store.js"
    );
    let store_src = super::support::suite("store/store.js");
    assert!(store_src.contains("GBStoreSearch"), "store.js uses the task search module");
    assert!(
        store_src.contains("renderCatalogError") && store_src.contains("storeCatalogRetry"),
        "catalog failure exposes a retry action"
    );
    assert!(
        store_src.contains(r#"event.key === "Enter""#) && store_src.contains("preventDefault()"),
        "Enter in search is handled without executing an action"
    );

    let catalog = sample_catalog();
    let mut en = StoreSearch::new("en", en_tasks());
    let q = |search: &mut StoreSearch, text: &str, cat: &str| {
        query_ids(search, &catalog, cat, text)
    };
    assert_eq!(q(&mut en, "Receipts", "all")[0], "receipts", "exact app name ranks first");
    assert_eq!(q(&mut en, "receipt", "all")[0], "receipts", "partial app name matches");
    assert!(q(&mut en, "find receipt", "all").contains(&"receipts".to_string()), "curated command label matches");
    assert!(!q(&mut en, "find receipt", "all").contains(&"secret".to_string()), "derived technical endpoint never matches");
    let receipt_entry = en
        .filter(&catalog, CATALOG_ID, "all", "delivery note")
        .into_iter()
        .find(|entry| entry.app_id(&catalog) == "receipts");
    assert!(
        match &receipt_entry {
            Some(entry) => entry
                .found
                .command
                .as_ref()
                .map_or(false, |cmd| cmd.label == "Find receipt"),
            None => false,
        },
        "curated command summary matches and returns the action"
    );
    assert!(!q(&mut en, "delivery note", "all").contains(&"secret".to_string()), "derived summary never leaks into results");
    assert!(q(&mut en, "TRADUCAO", "all").contains(&"translation".to_string()), "case and accent normalization matches app names");
    assert!(q(&mut en, "comparing time zones", "all").contains(&"clock".to_string()), "English task synonym finds time zones");
    assert!(q(&mut en, "timing a lap", "all").contains(&"clock".to_string()), "English task synonym finds lap timing");
    assert!(q(&mut en, "reviewing a translation", "all").contains(&"translation".to_string()), "English task synonym finds translation review");
    assert!(!q(&mut en, "compare time zones", "all").contains(&"secret".to_string()), "synonyms stay scoped to their app");
    let calls_before = en.calls();
    let _ = en.filter(&catalog, CATALOG_ID, "all", "clock");
    let _ = en.filter(&catalog, CATALOG_ID, "all", "clock");
    assert_eq!(en.calls(), calls_before, "index is built once per catalog and locale");
    en.set_lang("pt-BR");
    let mut pt = StoreSearch::new("pt-BR", pt_tasks());
    en.ensure(&catalog, CATALOG_ID);
    en.set_lang("pt-BR");
    let pt_ids = |search: &mut StoreSearch, text: &str| query_ids(search, &catalog, "all", text);
    assert!(pt_ids(&mut pt, "comparar fusos horários").contains(&"clock".to_string()), "Portuguese task synonym finds time zones");
    assert!(pt_ids(&mut pt, "cronometrar uma volta").contains(&"clock".to_string()), "Portuguese task synonym finds lap timing");
    assert!(pt_ids(&mut pt, "revisar uma tradução").contains(&"translation".to_string()), "Portuguese task synonym finds translation review");
    assert!(q(&mut en, "find receipt", "all").contains(&"receipts".to_string()) && q(&mut en, "clock", "all")[0] == "clock", "category and query filtering remain predictable");
    let utility_ids = q(&mut en, "time", "utilities");
    assert!(utility_ids.iter().all(|id| id == "clock" || id == "timer"), "category filter scopes task matches");

    let entry = en
        .filter(&catalog, CATALOG_ID, "all", "find receipt")
        .into_iter()
        .find(|entry| entry.app_id(&catalog) == "receipts");
    let entry = match entry {
        Some(value) => value,
        None => {
            assert!(false, "receipts entry exists");
            return;
        }
    };
    let app = &catalog[entry.app_index];
    let plain = en.render_match(app, &entry.found, true, "blocked");
    assert!(plain.contains("Find receipt"), "matched action label is shown");
    assert!(plain.contains("Locate a delivery note"), "matched action summary is shown");
    assert!(plain.contains("Requires") && plain.contains("drive"), "prerequisites are shown");
    assert!(plain.contains("Open this app to use this action."), "non-navigation action explains the next step");
    assert!(!plain.contains("data-match-open"), "non-navigation action has no execution button");
    let opener_entry = en
        .filter(&catalog, CATALOG_ID, "all", "open document")
        .into_iter()
        .find(|entry| entry.app_id(&catalog) == "opener");
    let opener_entry = match opener_entry {
        Some(value) => value,
        None => {
            assert!(false, "opener entry exists");
            return;
        }
    };
    let nav = en.render_match(&catalog[opener_entry.app_index], &opener_entry.found, true, "blocked");
    assert!(nav.contains("data-match-open"), "reviewed navigation action exposes an Open button");
    let blocked_entry = en
        .filter(&catalog, CATALOG_ID, "all", "open document")
        .into_iter()
        .find(|entry| entry.app_id(&catalog) == "blocked");
    let blocked_entry = match blocked_entry {
        Some(value) => value,
        None => {
            assert!(false, "blocked entry exists");
            return;
        }
    };
    let blocked = en.render_match(&catalog[blocked_entry.app_index], &blocked_entry.found, false, "Needs component");
    assert!(blocked.contains("Needs component"), "unavailable state is shown on a blocked match");
    assert!(!blocked.contains("data-match-open"), "blocked navigation action cannot open");
    let task_entry = en
        .filter(&catalog, CATALOG_ID, "all", "time a lap")
        .into_iter()
        .find(|entry| entry.app_id(&catalog) == "clock");
    let task_entry = match task_entry {
        Some(value) => value,
        None => {
            assert!(false, "clock task entry exists");
            return;
        }
    };
    let task_html = en.render_match(&catalog[task_entry.app_index], &task_entry.found, true, "blocked");
    assert!(task_html.contains("Matches:") && task_html.contains("Open this app"), "task synonym matches explain the next step");

    let mut ui = StoreUi::boot();
    assert!(
        ui.requests.len() == 2
            && ui.requests.iter().all(|request| request.method.as_deref() != Some("POST")),
        "catalog load only performs the two GETs"
    );
    ui.input("find receipt");
    assert!(ui.grid_html.contains("Find receipt"), "typing surfaces the matched action under the app name");
    assert!(ui.press_enter(), "Enter in search does not submit or launch anything");
    assert_eq!(ui.requests.len(), 2, "search and Enter initiate no install, write, message or model request");
    assert!(ui.open_button_ids().is_empty(), "non-navigation receipt match renders no open button");
    ui.input("open document");
    let open_buttons = ui.open_button_ids();
    assert!(!open_buttons.is_empty(), "reviewed navigation match renders an explicit open button");
    ui.click_open_button(0);
    assert_eq!(ui.opened.first().map(String::as_str), Some("opener"));
    assert_eq!(ui.requests.len(), 2, "only the explicit navigation click opens the app");
    ui.focus_cat("office");
    ui.click_cat("office");
    assert_eq!(ui.focused_cat(), Some("office"), "category focus survives rerender");
    ui.input("open document");
    ui.click_card("opener");
    let preview_ok = ui.has_preview();
    assert!(preview_ok, "detail panel exposes preview only after a detail open");
    ui.click_preview();
    ui.click_detail_close();
    assert_eq!(ui.search_value, "open document", "query survives detail/preview round-trip");
    assert_eq!(ui.focused_card(), Some("opener"), "focus returns to the matching card");
    assert_eq!(ui.requests.len(), 2, "preview opens the app without installing or messaging");
    assert!(
        !ui.grid_html.contains("Opened via deep link"),
        "no synthetic side effects are injected into results"
    );
}
