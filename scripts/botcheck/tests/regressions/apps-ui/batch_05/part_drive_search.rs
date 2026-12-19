use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 4. integrations_drive_search.test.js
// ─────────────────────────────────────────────────────────────────────────────

pub(crate) fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

pub(crate) fn decode_uri_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("00");
                match u8::from_str_radix(hex, 16) {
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
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

pub(crate) fn files_query(base: &str, params: &[(&str, Option<String>)]) -> String {
    let parts: Vec<String> = params
        .iter()
        .filter_map(|(key, value)| {
            let value = value.as_ref()?;
            if value.is_empty() {
                return None;
            }
            Some(format!(
                "{}={}",
                encode_uri_component(key),
                encode_uri_component(value)
            ))
        })
        .collect();
    if parts.is_empty() {
        base.to_string()
    } else {
        format!("{}?{}", base, parts.join("&"))
    }
}

pub(crate) fn parse_url_params(url: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let query = match url.split_once('?') {
        Some((_, query)) => query,
        None => return map,
    };
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(
            decode_uri_component(key),
            decode_uri_component(value),
        );
    }
    map
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DriveNode {
    pub(crate) provider: String,
    pub(crate) folder_id: String,
    pub(crate) drive_id: String,
    pub(crate) site_id: String,
    pub(crate) collection: String,
    pub(crate) label: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DriveFilesState {
    pub(crate) provider: String,
    pub(crate) query: String,
    pub(crate) next_page_token: String,
    pub(crate) node: Option<DriveNode>,
    pub(crate) crumbs: Vec<DriveNode>,
    pub(crate) items: Vec<Value>,
    pub(crate) has_more: bool,
    pub(crate) can_write: bool,
    pub(crate) status: String,
    pub(crate) error: String,
    pub(crate) error_code: String,
    pub(crate) request: u64,
    pub(crate) selected: HashSet<String>,
    pub(crate) preview_item: Option<Value>,
    pub(crate) preview_status: String,
}

pub(crate) fn files_browse_url(state: &DriveFilesState, node: &DriveNode) -> String {
    let search = state.query.clone();
    let nonempty = |value: &str| -> Option<String> {
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    };
    match node.provider.as_str() {
        "gdrive" => {
            let folder_id = if !search.is_empty() {
                String::new()
            } else if !node.folder_id.is_empty() {
                node.folder_id.clone()
            } else {
                "root".to_string()
            };
            files_query(
                "/api/external-drives/gdrive/browse",
                &[
                    ("folder_id", nonempty(&folder_id)),
                    ("drive_id", nonempty(&node.drive_id)),
                    ("q", nonempty(&search)),
                    (
                        "drive_wide",
                        if !search.is_empty() {
                            Some("true".to_string())
                        } else {
                            None
                        },
                    ),
                    ("page_token", nonempty(&state.next_page_token)),
                ],
            )
        }
        "onedrive" => {
            if node.collection == "shared" {
                files_query(
                    "/api/external-drives/onedrive/shared",
                    &[("page_token", nonempty(&state.next_page_token))],
                )
            } else {
                let folder_id = if !node.folder_id.is_empty() {
                    node.folder_id.clone()
                } else if !search.is_empty() {
                    String::new()
                } else {
                    "root".to_string()
                };
                files_query(
                    "/api/external-drives/onedrive/browse",
                    &[
                        ("folder_id", nonempty(&folder_id)),
                        ("q", nonempty(&search)),
                        ("page_token", nonempty(&state.next_page_token)),
                    ],
                )
            }
        }
        "sharepoint" => files_query(
            "/api/external-drives/sharepoint/browse",
            &[
                ("drive_id", nonempty(&node.drive_id)),
                ("folder_id", nonempty(&node.folder_id)),
                ("page_token", nonempty(&state.next_page_token)),
            ],
        ),
        _ => String::new(),
    }
}

pub(crate) fn files_browse(
    state: &mut DriveFilesState,
    node: &DriveNode,
    append: bool,
    fetch: &mut dyn FnMut(&str) -> Value,
) {
    state.request += 1;
    state.node = Some(node.clone());
    if !append {
        state.next_page_token.clear();
        state.crumbs = vec![node.clone()];
        state.selected.clear();
        state.preview_item = None;
        state.preview_status = "idle".to_string();
    }
    state.status = "loading".to_string();
    state.error.clear();
    state.error_code.clear();
    let url = files_browse_url(state, node);
    let payload = fetch(&url);
    let entries: Vec<Value> = payload
        .get("items")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| {
            let id = item
                .get("id")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let name = item
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            !id.is_empty() && !name.is_empty()
        })
        .collect();
    if append {
        state.items.extend(entries);
    } else {
        state.items = entries;
    }
    state.next_page_token = payload
        .get("next_page_token")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    state.has_more = payload
        .get("has_more")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
        || !state.next_page_token.is_empty();
    state.can_write = payload
        .get("can_write")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let more_search =
        node.provider == "gdrive" && !state.query.is_empty() && state.has_more;
    state.status = if !state.items.is_empty() || more_search {
        "ready".to_string()
    } else {
        "empty".to_string()
    };
}

#[derive(Clone, Debug)]
pub(crate) struct DriveEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) is_folder: bool,
    pub(crate) provider: String,
}

pub(crate) fn drive_clear_search_fields(state: &mut DriveFilesState, search_value: &mut String) {
    state.query.clear();
    *search_value = String::new();
}

pub(crate) fn files_open_entry(
    state: &mut DriveFilesState,
    entry: &DriveEntry,
    search_value: &mut String,
) -> Option<(DriveNode, Vec<DriveNode>)> {
    if !entry.is_folder {
        return None;
    }
    let node = DriveNode {
        provider: state
            .node
            .as_ref()
            .map(|node| node.provider.clone())
            .unwrap_or_else(|| entry.provider.clone()),
        folder_id: entry.id.clone(),
        drive_id: state
            .node
            .as_ref()
            .map(|node| node.drive_id.clone())
            .unwrap_or_default(),
        site_id: state
            .node
            .as_ref()
            .map(|node| node.site_id.clone())
            .unwrap_or_default(),
        collection: state
            .node
            .as_ref()
            .map(|node| node.collection.clone())
            .unwrap_or_default(),
        label: entry.name.clone(),
    };
    let mut crumbs = state.crumbs.clone();
    if node.provider == "gdrive" && !state.query.is_empty() {
        drive_clear_search_fields(state, search_value);
        crumbs.clear();
    }
    crumbs.push(node.clone());
    Some((node, crumbs))
}

