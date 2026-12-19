use super::docs_page_model::{
    page_frame, page_setup_markup, p_text, read_page_settings, strip_markers, take_page_setup,
    Article, PageSettings, Saved,
};
pub use super::docs_page_model::{margin_limit, Geometry};
use super::docs_page_model::{normalize_margin, normalize_orientation, normalize_size};
use std::collections::BTreeMap;

struct DialogState {
    article_index: usize,
    doc_id: String,
    settings: PageSettings,
}

pub struct DocsEnv {
    pub articles: Vec<Article>,
    active: Option<usize>,
    pub saves: Vec<Saved>,
    pub pl_size: String,
    pub pl_orient: String,
    pub pl_margins: String,
    pub pl_margins_max: String,
    pub pl_size_aria_invalid: String,
    pub pl_orient_aria_invalid: String,
    pub pl_margins_aria_invalid: String,
    pub pl_error_hidden: bool,
    pub pl_error_text: String,
    pub modal_open: bool,
    pub modal_html: String,
    dialog_state: Option<DialogState>,
}

impl DocsEnv {
    pub fn new() -> Self {
        Self {
            articles: Vec::new(),
            active: None,
            saves: Vec::new(),
            pl_size: String::new(),
            pl_orient: String::new(),
            pl_margins: String::new(),
            pl_margins_max: String::new(),
            pl_size_aria_invalid: String::new(),
            pl_orient_aria_invalid: String::new(),
            pl_margins_aria_invalid: String::new(),
            pl_error_hidden: true,
            pl_error_text: String::new(),
            modal_open: false,
            modal_html: String::new(),
            dialog_state: None,
        }
    }

    pub fn make_article(&mut self, html: Option<&str>, doc_id: &str) -> usize {
        let mut dataset = BTreeMap::new();
        dataset.insert("docId".to_string(), doc_id.to_string());
        let content = match html {
            Some(value) => value.to_string(),
            None => "<p>Test</p>".to_string(),
        };
        self.articles.push(Article {
            doc_id: doc_id.to_string(),
            html: content,
            dataset,
            style_width: String::new(),
            style_min_height: String::new(),
            style_padding: String::new(),
            connected: false,
        });
        self.articles.len() - 1
    }

    pub fn open(&mut self, index: usize) -> usize {
        if let Some(previous) = self.active {
            if let Some(article) = self.articles.get_mut(previous) {
                article.connected = false;
            }
        }
        if let Some(article) = self.articles.get_mut(index) {
            article.connected = true;
        }
        self.active = Some(index);
        index
    }

    pub fn open_dialog(&mut self) {
        let index = match self.active {
            Some(index) => index,
            None => return,
        };
        let article = match self.articles.get(index) {
            Some(article) => article,
            None => return,
        };
        let settings = read_page_settings(article);
        let limit = margin_limit(&settings.size, &settings.orientation);
        let doc_id = match article.dataset.get("docId") {
            Some(value) => value.clone(),
            None => article.doc_id.clone(),
        };
        self.pl_size = settings.size.clone();
        self.pl_orient = settings.orientation.clone();
        self.pl_margins = settings.margin_px.to_string();
        self.pl_margins_max = limit.to_string();
        self.pl_size_aria_invalid.clear();
        self.pl_orient_aria_invalid.clear();
        self.pl_margins_aria_invalid.clear();
        self.pl_error_hidden = true;
        self.pl_error_text.clear();
        self.modal_open = true;
        self.modal_html = "<div class=\"docs-modal\"></div>".to_string();
        self.dialog_state = Some(DialogState {
            article_index: index,
            doc_id,
            settings,
        });
    }

    pub fn close_dialog(&mut self) {
        self.modal_open = false;
        self.modal_html.clear();
        self.dialog_state = None;
    }

    pub fn set_fields(&mut self, size: &str, orientation: &str, margin: &str) {
        self.pl_size = size.to_string();
        self.pl_orient = orientation.to_string();
        self.pl_margins = margin.to_string();
    }

    fn show_error(&mut self, text: &str, field_id: &str) {
        self.pl_error_text = text.to_string();
        self.pl_error_hidden = false;
        self.pl_size_aria_invalid = (field_id == "pl-size").to_string();
        self.pl_orient_aria_invalid = (field_id == "pl-orient").to_string();
        self.pl_margins_aria_invalid = (field_id == "pl-margins").to_string();
    }

    fn apply_page_settings(&mut self, index: usize, settings: &PageSettings) {
        let (width, height) = page_frame(&settings.size, &settings.orientation);
        let markup = page_setup_markup(settings);
        if let Some(article) = self.articles.get_mut(index) {
            article.style_width = format!("{width}px");
            article.style_min_height = format!("{height}px");
            article.style_padding = format!("{}px", settings.margin_px);
            article
                .dataset
                .insert("pageSize".to_string(), settings.size.clone());
            article
                .dataset
                .insert("pageOrient".to_string(), settings.orientation.clone());
            article.dataset.insert(
                "pageMarginPx".to_string(),
                settings.margin_px.to_string(),
            );
            article
                .dataset
                .insert("pageH".to_string(), height.to_string());
            article.html = format!("{markup}{}", strip_markers(&article.html));
        }
    }

    pub fn apply_page_layout(&mut self) {
        let size = normalize_size(&self.pl_size);
        let orientation = normalize_orientation(&self.pl_orient);
        let margin = normalize_margin(&self.pl_margins);
        if size.is_empty() {
            self.show_error("Choose A4 or Letter paper.", "pl-size");
            return;
        }
        if orientation.is_empty() {
            self.show_error("Choose portrait or landscape orientation.", "pl-orient");
            return;
        }
        let margin_px = match margin {
            Some(value) => value,
            None => {
                self.show_error(
                    "Margins must be a whole number of pixels between 0 and 500.",
                    "pl-margins",
                );
                return;
            }
        };
        let limit = margin_limit(&size, &orientation);
        if margin_px > limit {
            self.show_error(
                &format!(
                    "Margins must leave room for the text: at most {limit} px on this page."
                ),
                "pl-margins",
            );
            return;
        }
        let fields = PageSettings {
            size,
            orientation,
            margin_px,
        };
        let state = match self.dialog_state.as_ref() {
            Some(state) => state,
            None => {
                self.close_dialog();
                return;
            }
        };
        let article_index = state.article_index;
        let state_doc_id = state.doc_id.clone();
        let state_settings = state.settings.clone();
        let article = match self.articles.get(article_index) {
            Some(article) => article,
            None => {
                self.close_dialog();
                return;
            }
        };
        let doc_mismatch = match article.dataset.get("docId") {
            Some(id) => !id.is_empty() && !state_doc_id.is_empty() && id != &state_doc_id,
            None => false,
        };
        if !article.connected || doc_mismatch {
            self.close_dialog();
            return;
        }
        if state_settings == fields {
            self.close_dialog();
            return;
        }
        self.apply_page_settings(article_index, &fields);
        self.close_dialog();
        let article = match self.articles.get(article_index) {
            Some(article) => article.clone(),
            None => return,
        };
        let body = format!(
            "{}{}",
            page_setup_markup(&fields),
            strip_markers(&article.html)
        );
        let id = match article.dataset.get("docId") {
            Some(value) => value.clone(),
            None => String::new(),
        };
        self.saves.push(Saved { id, body });
    }

    pub fn docs_after_content_load(&mut self, index: usize) {
        let stored = match self.articles.get_mut(index) {
            Some(article) => take_page_setup(article),
            None => return,
        };
        if let Some(settings) = stored {
            self.apply_page_settings(index, &settings);
        } else if let Some(article) = self.articles.get_mut(index) {
            if !article.dataset.contains_key("pageH") {
                article.dataset.insert("pageH".to_string(), "1123".to_string());
            }
        }
    }

    pub fn geometry(&self, index: usize) -> Geometry {
        match self.articles.get(index) {
            Some(article) => Geometry {
                width: article.style_width.clone(),
                height: article.style_min_height.clone(),
                padding: article.style_padding.clone(),
            },
            None => Geometry {
                width: String::new(),
                height: String::new(),
                padding: String::new(),
            },
        }
    }

    pub fn style(&self, index: usize) -> (String, String, String) {
        match self.articles.get(index) {
            Some(article) => (
                article.style_width.clone(),
                article.style_min_height.clone(),
                article.style_padding.clone(),
            ),
            None => (String::new(), String::new(), String::new()),
        }
    }

    pub fn dataset_value(&self, index: usize, key: &str) -> Option<String> {
        self.articles
            .get(index)
            .and_then(|article| article.dataset.get(key).cloned())
    }

    pub fn marker_count(&self, index: usize) -> usize {
        match self.articles.get(index) {
            Some(article) => super::docs_page_model::marker_count(&article.html),
            None => 0,
        }
    }

    pub fn content_text(&self, index: usize) -> String {
        match self.articles.get(index) {
            Some(article) => p_text(&article.html),
            None => String::new(),
        }
    }

    pub fn save_body(&self, save_index: usize) -> String {
        match self.saves.get(save_index) {
            Some(save) => save.body.clone(),
            None => String::new(),
        }
    }

    pub fn save_id(&self, save_index: usize) -> String {
        match self.saves.get(save_index) {
            Some(save) => save.id.clone(),
            None => String::new(),
        }
    }
}
