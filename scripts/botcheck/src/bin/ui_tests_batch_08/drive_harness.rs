use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct PageState {
    path: String,
    bucket: String,
    backend: String,
    local_root: String,
    scope: String,
    pub(super) items: Vec<Value>,
    pub(super) next_cursor: Option<String>,
    loading: bool,
}

pub(super) struct DriveHarness {
    current_tab: String,
    current_path: String,
    current_bucket: String,
    current_backend: String,
    current_local_root: String,
    current_scope: String,
    listing_generation: u64,
    listing_scope_key: String,
    pub(super) requests: Vec<String>,
    pub(super) response: Value,
    pub(super) content_html: String,
    pub(super) list_appended: String,
    pub(super) page_state: PageState,
    content_present: bool,
}

fn empty_page_state() -> PageState {
    PageState {
        path: String::new(),
        bucket: String::new(),
        backend: String::new(),
        local_root: String::new(),
        scope: String::new(),
        items: Vec::new(),
        next_cursor: None,
        loading: false,
    }
}

fn listing_key(tab: &str, backend: &str, bucket: &str, path: &str, scope: &str) -> String {
    [tab, backend, bucket, path, scope].join("\u{0000}")
}

pub(super) fn name_of(file: &Value) -> String {
    file.get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '*') {
            out.push(ch);
        } else if ch == ' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = String::from_utf8_lossy(&bytes[i + 1..i + 3]).to_string();
                match u8::from_str_radix(&hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn query_params(url: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let query = match url.split_once('?') {
        Some((_, value)) => value,
        None => return out,
    };
    for pair in query.split('&') {
        let mut split = pair.splitn(2, '=');
        let key = percent_decode(split.next().unwrap_or(""));
        let value = percent_decode(split.next().unwrap_or(""));
        if !key.is_empty() {
            out.insert(key, value);
        }
    }
    out
}

fn encode_params(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn page_payload(payload: &Value) -> (Vec<Value>, Option<String>) {
    if let Some(array) = payload.as_array() {
        return (array.clone(), None);
    }
    let items = payload
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let next_cursor = payload
        .get("next_cursor")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    (items, next_cursor)
}

impl DriveHarness {
    pub(super) fn new(response: Value) -> Self {
        Self {
            current_tab: "myfiles".to_string(),
            current_path: "Reports".to_string(),
            current_bucket: "bot.gbai".to_string(),
            current_backend: "otterio".to_string(),
            current_local_root: "home".to_string(),
            current_scope: "bot".to_string(),
            listing_generation: 0,
            listing_scope_key: String::new(),
            requests: Vec::new(),
            response,
            content_html: String::new(),
            list_appended: String::new(),
            page_state: empty_page_state(),
            content_present: true,
        }
    }

    fn effective_bucket(&self) -> String {
        self.current_bucket.clone()
    }

    fn begin_listing_request(&mut self) -> u64 {
        self.listing_generation += 1;
        self.listing_generation
    }

    fn current_target(&mut self, generation: u64, path: &str, scope: &str) -> (u64, String) {
        let bucket = self.effective_bucket();
        let key = listing_key(
            &self.current_tab,
            &self.current_backend,
            &bucket,
            path,
            scope,
        );
        self.listing_scope_key = key.clone();
        (generation, key)
    }

    fn is_current(&self, target: &(u64, String)) -> bool {
        if target.0 != self.listing_generation {
            return false;
        }
        let key = listing_key(
            &self.current_tab,
            &self.current_backend,
            &self.effective_bucket(),
            &self.current_path,
            &self.current_scope,
        );
        key == self.listing_scope_key
    }

    fn reset_page_state(&mut self) {
        let bucket = if self.effective_bucket().is_empty() {
            self.current_bucket.clone()
        } else {
            self.effective_bucket()
        };
        self.page_state = PageState {
            path: if self.current_path.is_empty() {
                String::new()
            } else {
                self.current_path.clone()
            },
            bucket,
            backend: if self.current_backend.is_empty() {
                "otterio".to_string()
            } else {
                self.current_backend.clone()
            },
            local_root: self.current_local_root.clone(),
            scope: if self.current_scope.is_empty() {
                "user".to_string()
            } else {
                self.current_scope.clone()
            },
            items: Vec::new(),
            next_cursor: None,
            loading: false,
        };
    }

    fn list_page_params(
        &self,
        backend: &str,
        bucket: &str,
        path: &str,
        scope: &str,
        local_root: &str,
        limit: Option<u64>,
        continuation: Option<&str>,
    ) -> Vec<(String, String)> {
        let mut params = Vec::new();
        if backend == "local" {
            params.push(("backend".to_string(), "local".to_string()));
            if !local_root.is_empty() {
                params.push(("root".to_string(), local_root.to_string()));
            }
            if !path.is_empty() {
                params.push(("path".to_string(), path.to_string()));
            }
        } else {
            if !bucket.is_empty() {
                params.push(("bucket".to_string(), bucket.to_string()));
            }
            if !path.is_empty() {
                params.push(("path".to_string(), path.to_string()));
            }
            params.push((
                "scope".to_string(),
                if scope.is_empty() {
                    "user".to_string()
                } else {
                    scope.to_string()
                },
            ));
        }
        params.push((
            "limit".to_string(),
            limit.unwrap_or(200).to_string(),
        ));
        if let Some(value) = continuation {
            if !value.is_empty() {
                params.push(("continuation".to_string(), value.to_string()));
            }
        }
        params
    }

    fn render_files(&mut self, files: &[Value], append: bool) {
        let mut folders: Vec<Value> = files
            .iter()
            .filter(|file| file.get("is_dir").and_then(Value::as_bool).unwrap_or(false))
            .cloned()
            .collect();
        let mut regular: Vec<Value> = files
            .iter()
            .filter(|file| !file.get("is_dir").and_then(Value::as_bool).unwrap_or(false))
            .cloned()
            .collect();
        folders.sort_by_key(name_of);
        regular.sort_by_key(name_of);
        let mut sorted = folders;
        sorted.extend(regular);
        let rows = sorted
            .iter()
            .map(|file| format!("<div class=\"file-row\">{}</div>", name_of(file)))
            .collect::<String>();
        if append {
            self.list_appended.push_str(&rows);
            return;
        }
        self.content_html = format!(
            "<div class=\"file-list\"><div class=\"file-list-header\">header</div>{rows}</div>"
        );
    }

    pub(super) fn load_files(&mut self, path: &str, bucket: &str) -> Result<(), String> {
        self.current_path = path.to_string();
        self.current_bucket = bucket.to_string();
        let generation = self.begin_listing_request();
        if !self.content_present {
            return Ok(());
        }
        self.content_html = "<div class=\"loading-state\">Loading files...</div>".to_string();
        self.current_backend = "otterio".to_string();
        let current_path = self.current_path.clone();
        let current_scope = self.current_scope.clone();
        let target = self.current_target(generation, &current_path, &current_scope);
        self.reset_page_state();
        let params = self.list_page_params(
            &self.current_backend,
            &self.effective_bucket(),
            &self.current_path,
            &self.current_scope,
            &self.current_local_root,
            None,
            None,
        );
        let url = format!("/list?{}", encode_params(&params));
        self.requests.push(url);
        let payload = self.response.clone();
        let (items, next_cursor) = page_payload(&payload);
        if !self.is_current(&target) {
            return Ok(());
        }
        self.page_state.items = items.clone();
        self.page_state.next_cursor = next_cursor;
        self.render_files(&items, false);
        Ok(())
    }

    pub(super) fn load_more_files(&mut self) -> Result<(), String> {
        if self.page_state.next_cursor.is_none() || self.page_state.loading {
            return Ok(());
        }
        if !self.content_present {
            return Ok(());
        }
        let request_path = self.page_state.path.clone();
        let request_bucket = self.page_state.bucket.clone();
        let request_backend = self.page_state.backend.clone();
        let request_local_root = self.page_state.local_root.clone();
        let request_scope = self.page_state.scope.clone();
        let continuation = match self.page_state.next_cursor.clone() {
            Some(value) => value,
            None => return Ok(()),
        };
        let generation = self.listing_generation;
        self.page_state.loading = true;
        let params = self.list_page_params(
            &request_backend,
            &request_bucket,
            &request_path,
            &request_scope,
            &request_local_root,
            None,
            Some(&continuation),
        );
        let url = format!("/list?{}", encode_params(&params));
        self.requests.push(url);
        let payload = self.response.clone();
        if generation != self.listing_generation
            || request_path != self.page_state.path
            || request_bucket != self.page_state.bucket
        {
            return Ok(());
        }
        let (items, next_cursor) = page_payload(&payload);
        self.page_state.items.extend(items.clone());
        self.page_state.next_cursor = next_cursor;
        self.page_state.loading = false;
        self.render_files(&items, true);
        Ok(())
    }
}
