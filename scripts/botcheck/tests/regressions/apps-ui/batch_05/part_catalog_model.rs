use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 2. integrations_catalog.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Default)]
pub(crate) struct CatalogNode {
    pub(crate) inner_html: String,
    pub(crate) text_content: String,
    pub(crate) attributes: BTreeMap<String, String>,
    pub(crate) classes: HashSet<String>,
}

impl CatalogNode {
    pub(crate) fn set_attribute(&mut self, key: &str, value: &str) {
        self.attributes.insert(key.to_string(), value.to_string());
    }

    pub(crate) fn remove_attribute(&mut self, key: &str) {
        self.attributes.remove(key);
    }
}

#[derive(Default)]
pub(crate) struct CatalogRoot {
    pub(crate) nodes: BTreeMap<String, CatalogNode>,
}

impl CatalogRoot {
    pub(crate) fn with_selectors(selectors: &[&str]) -> Self {
        let mut root = Self::default();
        for selector in selectors {
            root.nodes.insert((*selector).to_string(), CatalogNode::default());
        }
        root
    }

    pub(crate) fn node(&self, selector: &str) -> CatalogNode {
        self.nodes.get(selector).cloned().unwrap_or_default()
    }

    pub(crate) fn node_mut(&mut self, selector: &str) -> &mut CatalogNode {
        self.nodes
            .entry(selector.to_string())
            .or_insert_with(CatalogNode::default)
    }

    pub(crate) fn html(&self, selector: &str) -> String {
        self.nodes
            .get(selector)
            .map(|node| node.inner_html.clone())
            .unwrap_or_default()
    }

    pub(crate) fn text(&self, selector: &str) -> String {
        self.nodes
            .get(selector)
            .map(|node| node.text_content.clone())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CatalogAction {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) verb: String,
    pub(crate) summary: String,
    pub(crate) implemented: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct CatalogProvider {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) strategy: String,
    pub(crate) status: String,
    pub(crate) priority: String,
    pub(crate) module: String,
    pub(crate) official_docs: String,
    pub(crate) credentials_url: String,
    pub(crate) auth_method: String,
    pub(crate) actions: Vec<CatalogAction>,
    pub(crate) action_count: u64,
    pub(crate) llm_available: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct CatalogCategory {
    pub(crate) value: String,
    pub(crate) label: String,
    pub(crate) count: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogState {
    pub(crate) uid: String,
    pub(crate) providers: Vec<CatalogProvider>,
    pub(crate) categories: Vec<CatalogCategory>,
    pub(crate) connectors: Vec<CatalogConnection>,
    pub(crate) status_filter: String,
    pub(crate) search: String,
    pub(crate) category: String,
    pub(crate) view: String,
    pub(crate) explore_touched: bool,
    pub(crate) catalog_status: String,
    pub(crate) connected_status: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogConnection {
    pub(crate) id: String,
    pub(crate) display_name: String,
    pub(crate) provider_slug: String,
    pub(crate) auth_kind: String,
    pub(crate) status: String,
    pub(crate) granted_scopes: Vec<String>,
    pub(crate) visibility: String,
    pub(crate) credential_version: u64,
    pub(crate) expires_at: Option<String>,
}

pub(crate) fn catalog_base_provider(id: &str) -> CatalogProvider {
    CatalogProvider {
        id: id.to_string(),
        name: id.to_uppercase(),
        category: "productivity".to_string(),
        strategy: "integrate".to_string(),
        status: "partial".to_string(),
        priority: "must".to_string(),
        module: "Core".to_string(),
        official_docs: String::new(),
        credentials_url: String::new(),
        auth_method: "api_key".to_string(),
        actions: Vec::new(),
        action_count: 0,
        llm_available: true,
    }
}

pub(crate) fn catalog_create_state(root: &mut CatalogRoot) -> CatalogState {
    for selector in [
        "[data-catalog-view]",
        "[data-category-filters]",
        "[data-category-panel]",
        "[data-explore-notice]",
        "[data-result-status]",
        "[data-catalog-health]",
        "[data-catalog-health-text]",
        "[data-connected-view]",
        "[data-connected-status]",
        "[data-global-live]",
        "[data-category][aria-selected=\"true\"]",
    ] {
        root.node_mut(selector);
    }
    CatalogState {
        uid: "integrations-1".to_string(),
        status_filter: "all".to_string(),
        category: "all".to_string(),
        view: "grid".to_string(),
        catalog_status: "loading".to_string(),
        connected_status: "loading".to_string(),
        ..CatalogState::default()
    }
}

pub(crate) fn catalog_has_must(providers: &[CatalogProvider]) -> bool {
    providers
        .iter()
        .any(|provider| provider.priority.to_lowercase() == "must")
}

pub(crate) fn catalog_preferred_status_filter(
    providers: &[CatalogProvider],
    preview_flag: Option<bool>,
) -> &'static str {
    let preview_off = preview_flag == Some(false);
    if preview_off && catalog_has_must(providers) {
        "must"
    } else {
        "all"
    }
}

pub(crate) fn catalog_normalize_provider(source: &Value) -> CatalogProvider {
    let source = source.as_object();
    let get = |key: &str| -> Option<String> {
        source
            .and_then(|obj| obj.get(key))
            .and_then(|value| value.as_str())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let id = get("id")
        .or_else(|| get("name"))
        .unwrap_or_else(|| "provider".to_string());
    let name = get("name").unwrap_or_else(|| title_case(&id, "Provider"));
    let actions: Vec<CatalogAction> = source
        .and_then(|obj| obj.get("actions"))
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .map(|item| CatalogAction {
                    name: item["name"].as_str().unwrap_or("").to_string(),
                    label: item["label"].as_str().unwrap_or("").to_string(),
                    verb: item["verb"].as_str().unwrap_or("").to_string(),
                    summary: item["summary"].as_str().unwrap_or("").to_string(),
                    implemented: item["implemented"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();
    let action_count = source
        .and_then(|obj| obj.get("action_count"))
        .and_then(|value| value.as_f64())
        .filter(|value| value.is_finite())
        .map(|value| value as u64)
        .unwrap_or(actions.len() as u64);
    let auth_method = source
        .and_then(|obj| obj.get("auth"))
        .and_then(|auth| auth.get("method"))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    CatalogProvider {
        id,
        name,
        category: get("category").unwrap_or_else(|| "Other".to_string()),
        strategy: get("strategy").unwrap_or_else(|| "Review capabilities and setup guidance.".to_string()),
        status: get("status").unwrap_or_else(|| "planned".to_string()),
        priority: get("priority").unwrap_or_else(|| "standard".to_string()),
        module: get("module").unwrap_or_else(|| "Core".to_string()),
        official_docs: get("official_docs").unwrap_or_default(),
        credentials_url: get("credentials_url").unwrap_or_default(),
        auth_method,
        actions,
        action_count,
        llm_available: source
            .and_then(|obj| obj.get("llm_available"))
            .and_then(|value| value.as_bool())
            == Some(true),
    }
}

