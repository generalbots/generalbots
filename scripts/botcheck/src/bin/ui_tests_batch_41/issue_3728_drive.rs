use super::support::OrAssert;
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Content {
    pub html: String,
    pub attrs: BTreeMap<String, String>,
}

impl Content {
    fn new() -> Self {
        Self {
            html: String::new(),
            attrs: BTreeMap::new(),
        }
    }

    fn set_attr(&mut self, key: &str, value: &str) {
        self.attrs.insert(key.to_string(), value.to_string());
    }

    fn remove_attr(&mut self, key: &str) {
        self.attrs.remove(key);
    }
}

#[derive(Clone)]
struct FirstPage {
    navigation_id: usize,
    bucket: String,
    path: String,
    scope: String,
    page: Value,
}

enum DiscoverResult {
    Ok(Option<FirstPage>),
    Failed,
}

pub struct DriveModel {
    window_bot: String,
    user_bucket: Option<String>,
    current_bucket: String,
    current_gborg_bucket: Option<String>,
    current_gborg_branch: Option<String>,
    pub current_path: String,
    current_scope: String,
    pub current_tab: String,
    current_backend: String,
    listing_generation: usize,
    listing_scope_key: String,
    pub calls: Vec<String>,
    pub rendered: Vec<Vec<String>>,
    pub content: Content,
    page: Value,
    status: u16,
}

impl DriveModel {
    pub fn new(page: Value, status: u16, bucket: Option<&str>) -> Self {
        Self {
            window_bot: "acme".to_string(),
            user_bucket: bucket.map(str::to_string),
            current_bucket: String::new(),
            current_gborg_bucket: None,
            current_gborg_branch: None,
            current_path: String::new(),
            current_scope: "user".to_string(),
            current_tab: "branchdrive".to_string(),
            current_backend: "otterio".to_string(),
            listing_generation: 0,
            listing_scope_key: String::new(),
            calls: Vec::new(),
            rendered: Vec::new(),
            content: Content::new(),
            page,
            status,
        }
    }

    fn begin_listing_request(&mut self) -> usize {
        self.listing_generation += 1;
        self.listing_generation
    }

    fn effective_bucket(&self) -> String {
        self.current_gborg_bucket
            .clone()
            .unwrap_or_else(|| self.current_bucket.clone())
    }

    fn listing_key(tab: &str, backend: &str, bucket: &str, path: &str, scope: &str) -> String {
        [tab, backend, bucket, path, scope].join("\u{0}")
    }

    fn api_list(&mut self, params: &[(&str, String)]) -> Result<Value, (u16, String)> {
        let query = params
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("&");
        let url = format!("/api/files/list?{query}");
        self.calls.push(url);
        if self.status == 200 {
            return Ok(self.page.clone());
        }
        let message = self
            .page
            .get("message")
            .or_else(|| self.page.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("OK");
        Err((self.status, format!("HTTP {}: {}", self.status, message)))
    }

    fn discover(&mut self, navigation_id: usize) -> DiscoverResult {
        if !self.current_bucket.is_empty() {
            return DiscoverResult::Ok(None);
        }
        if let Some(bucket) = self.user_bucket.clone() {
            self.current_bucket = bucket.clone();
            if bucket.find(".gborg").map(|index| index > 0).unwrap_or(false) {
                self.current_gborg_bucket = Some(bucket.clone());
                self.current_gborg_branch = Some(bucket.replace(".gborg", ""));
            } else {
                self.current_gborg_bucket = None;
                self.current_gborg_branch = None;
            }
            return DiscoverResult::Ok(None);
        }
        let bot = self.window_bot.clone();
        if !bot.is_empty() {
            let org_bucket = format!("{bot}.gborg");
            let path = format!("{bot}.gbai/{bot}.gbdrive");
            let scope = "bot".to_string();
            let params = vec![
                ("bucket", org_bucket.clone()),
                ("path", path.clone()),
                ("scope", scope.clone()),
                ("limit", "200".to_string()),
            ];
            let page = match self.api_list(&params) {
                Ok(value) => Some(value),
                Err((status, message)) => {
                    let lower = message.to_lowercase();
                    let legacy_layout = status == 403
                        || status == 404
                        || lower.contains("nosuchbucket")
                        || lower.contains("no such bucket")
                        || lower.contains("bucket does not exist");
                    if !legacy_layout {
                        return DiscoverResult::Failed;
                    }
                    None
                }
            };
            if !self.current_bucket.is_empty() {
                return DiscoverResult::Ok(None);
            }
            self.current_gborg_branch = Some(bot.clone());
            self.current_gborg_bucket = if page.is_some() {
                Some(org_bucket.clone())
            } else {
                None
            };
            self.current_bucket = self
                .current_gborg_bucket
                .clone()
                .unwrap_or_else(|| format!("{bot}.gbai"));
            return match page {
                Some(page) => DiscoverResult::Ok(Some(FirstPage {
                    navigation_id,
                    bucket: org_bucket,
                    path,
                    scope,
                    page,
                })),
                None => DiscoverResult::Ok(None),
            };
        }
        DiscoverResult::Ok(None)
    }

    fn build_path_branch_drive(&self) -> String {
        if let Some(branch) = &self.current_gborg_branch {
            if self.current_bucket.find(".gborg").map(|index| index > 0).unwrap_or(false) {
                let bot = self.window_bot.clone();
                return format!("{branch}.gbai/{bot}.gbdrive");
            }
            return format!("{branch}.gbdrive");
        }
        if self.current_bucket.find(".gbai").map(|index| index > 0).unwrap_or(false) {
            return self.current_bucket.replace(".gbai", ".gbdrive");
        }
        String::new()
    }

    pub fn load_branch_drive_tab(&mut self) {
        let navigation_id = self.begin_listing_request();
        self.content.set_attr("aria-busy", "true");
        self.content.html = "<div class=\"loading-state\"></div>".to_string();
        let first_page = if self.current_bucket.is_empty() {
            match self.discover(navigation_id) {
                DiscoverResult::Ok(value) => value,
                DiscoverResult::Failed => {
                    self.content.html = "<div class=\"empty-state\" role=\"alert\"><h3>This list could not be loaded</h3><button type=\"button\">Retry</button></div>".to_string();
                    self.content.remove_attr("aria-busy");
                    return;
                }
            }
        } else {
            None
        };
        if navigation_id != self.listing_generation {
            return;
        }
        let path = self.build_path_branch_drive();
        if !path.is_empty() {
            self.current_path = path.clone();
            self.current_scope = "bot".to_string();
            let bucket = self
                .current_gborg_bucket
                .clone()
                .unwrap_or_else(|| self.current_bucket.clone());
            self.load_files(Some(&path), Some(&bucket), first_page);
        } else {
            self.current_path = String::new();
            self.current_scope = "user".to_string();
            let bucket = self.current_bucket.clone();
            self.load_files(Some(""), Some(&bucket), None);
        }
    }

    fn is_current(&self, generation: usize, target_key: &str) -> bool {
        if generation != self.listing_generation {
            return false;
        }
        let bucket = self.effective_bucket();
        Self::listing_key(
            &self.current_tab,
            &self.current_backend,
            &bucket,
            &self.current_path,
            &self.current_scope,
        ) == target_key
            && self.listing_scope_key == target_key
    }

    fn load_files(
        &mut self,
        path: Option<&str>,
        bucket: Option<&str>,
        first_page: Option<FirstPage>,
    ) {
        if let Some(value) = path {
            self.current_path = value.to_string();
        }
        if let Some(value) = bucket {
            self.current_bucket = value.to_string();
        }
        let use_first = first_page
            .as_ref()
            .map(|page| page.navigation_id == self.listing_generation)
            .unwrap_or(false);
        let generation = self.begin_listing_request();
        self.content.set_attr("aria-busy", "true");
        self.content.html = "<div class=\"loading-state\"></div>".to_string();
        if self.current_bucket.is_empty() {
            if let DiscoverResult::Ok(_) = self.discover(generation) {
                if generation != self.listing_generation {
                    return;
                }
            }
        }
        let effective = self.effective_bucket();
        let target_key = Self::listing_key(
            &self.current_tab,
            &self.current_backend,
            &effective,
            &self.current_path,
            &self.current_scope,
        );
        self.listing_scope_key = target_key.clone();
        let mut params: Vec<(&str, String)> = Vec::new();
        if !effective.is_empty() {
            params.push(("bucket", effective.clone()));
        }
        if !self.current_path.is_empty() {
            params.push(("path", self.current_path.clone()));
        }
        let scope = if self.current_scope.is_empty() {
            "user".to_string()
        } else {
            self.current_scope.clone()
        };
        params.push(("scope", scope.clone()));
        params.push(("limit", "200".to_string()));

        let matching = use_first
            && first_page
                .as_ref()
                .map(|first| {
                    self.current_backend == "otterio"
                        && first.bucket == effective
                        && first.path == self.current_path
                        && first.scope == scope
                })
                .unwrap_or(false);
        let page_result = if matching {
            Ok(first_page.or_assert("matching first page").page)
        } else {
            self.api_list(&params)
        };
        match page_result {
            Ok(page) => {
                if !self.is_current(generation, &target_key) {
                    return;
                }
                let items: Vec<Value> = if let Some(array) = page.as_array() {
                    array.clone()
                } else {
                    page.get("items")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default()
                };
                let names: Vec<String> = items
                    .iter()
                    .filter_map(|item| item.get("name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect();
                self.rendered.push(names);
                self.content.html = "rows".to_string();
                if generation == self.listing_generation {
                    self.content.remove_attr("aria-busy");
                }
            }
            Err((_, message)) => {
                if !self.is_current(generation, &target_key) {
                    return;
                }
                let retry = "Retry";
                self.content.html = format!(
                    "<div class=\"empty-state\" role=\"alert\" aria-live=\"assertive\"><h3>This list could not be loaded</h3><p>{}</p><button class=\"btn-primary\">{}</button></div>",
                    message, retry
                );
                self.content.remove_attr("aria-busy");
            }
        }
    }

    pub fn refresh(&mut self) {
        self.load_files(None, None, None);
    }
}
