use super::shared_guard::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// ── grant store fixture ─────────────────────────────────────────────────────
#[derive(Clone)]
struct GrantLink {
    role: String,
    resource_id: String,
    expires_at: Option<i64>,
    revoked: bool,
}

#[derive(Clone)]
struct SharedDocument {
    id: String,
    title: String,
    content: String,
}

pub struct GrantStore {
    links: HashMap<String, GrantLink>,
    documents: HashMap<String, SharedDocument>,
    writes: u32,
    now: i64,
}

impl GrantStore {
    pub fn new() -> Self {
        Self {
            links: HashMap::new(),
            documents: HashMap::new(),
            writes: 0,
            now: 0,
        }
    }

    pub fn grant(&mut self, token: &str, resource_id: &str, role: &str) {
        self.links.insert(
            token.to_string(),
            GrantLink {
                role: role.to_string(),
                resource_id: resource_id.to_string(),
                expires_at: None,
                revoked: false,
            },
        );
    }

    pub fn revoke(&mut self, token: &str) {
        if let Some(link) = self.links.get_mut(token) {
            link.revoked = true;
        }
    }

    fn resolve(&self, token: &str) -> Option<GrantLink> {
        let link = self.links.get(token)?;
        if link.revoked {
            return None;
        }
        if let Some(expires) = link.expires_at {
            if self.now >= expires {
                return None;
            }
        }
        Some(link.clone())
    }

    pub fn edit(&mut self, resource_id: &str, text: &str) -> bool {
        self.writes += 1;
        match self.documents.get_mut(resource_id) {
            Some(doc) => {
                doc.content = text.to_string();
                true
            }
            None => false,
        }
    }

    pub fn put_document(&mut self, id: &str, title: &str, content: &str) {
        self.documents.insert(
            id.to_string(),
            SharedDocument {
                id: id.to_string(),
                title: title.to_string(),
                content: content.to_string(),
            },
        );
    }

    pub fn fetch_for(&self, token: &str) -> Response {
        let Some(link) = self.resolve(token) else {
            return Response::new(404, json!({}));
        };
        let Some(doc) = self.documents.get(&link.resource_id) else {
            return Response::new(404, json!({}));
        };
        Response::new(
            200,
            json!({
                "id": doc.id.clone(),
                "title": doc.title.clone(),
                "content": doc.content.clone(),
                "role": link.role.clone(),
                "read_only": true,
            }),
        )
    }

    pub fn writes(&self) -> u32 {
        self.writes
    }
}

pub struct Seen {
    pub rendered: u32,
    pub revoked: u32,
    pub errors: u32,
    pub live: Vec<String>,
}

pub struct Viewer {
    pub node: Rc<RefCell<Node>>,
    pub seen: Rc<RefCell<Seen>>,
    pub env: SharedLinkEnv,
    pub watch: Rc<RefCell<WatchState>>,
}

pub fn make_viewer(store: Rc<RefCell<GrantStore>>, token: &str) -> Viewer {
    let node = Rc::new(RefCell::new(Node::new()));
    let seen = Rc::new(RefCell::new(Seen {
        rendered: 0,
        revoked: 0,
        errors: 0,
        live: Vec::new(),
    }));
    let token_owned = token.to_string();
    let store_fetch = store.clone();
    let fetch = fetch_fn(move |_url: &str| {
        store_fetch.borrow().fetch_for(&token_owned)
    });
    let mut env = SharedLinkEnv::new(fetch);

    let doc_cb = {
        let seen = seen.clone();
        let node = node.clone();
        doc_cb(move |doc: &Value| {
            let content = doc.get("content").and_then(Value::as_str).unwrap_or("");
            let mut s = seen.borrow_mut();
            s.rendered += 1;
            s.live.push(content.to_string());
            let mut n = node.borrow_mut();
            n.child = Some(Child {
                text: Some(content.to_string()),
            });
            n.hidden = false;
        })
    };
    let revoked_cb = {
        let seen = seen.clone();
        let node = node.clone();
        void_cb(move || {
            seen.borrow_mut().revoked += 1;
            clear_node(&node);
        })
    };
    let error_cb = {
        let seen = seen.clone();
        err_cb(move |_| {
            seen.borrow_mut().errors += 1;
        })
    };
    let callbacks = Callbacks {
        on_document: Some(doc_cb),
        on_revoked: Some(revoked_cb),
        on_error: Some(error_cb),
    };
    let watch = env.watch(WatchOptions {
        endpoint: "/api/docs/shared/".to_string(),
        token: token.to_string(),
        callbacks,
        interval_ms: 5000,
        fetch: None,
    });
    Viewer {
        node,
        seen,
        env,
        watch,
    }
}

pub fn viewer_check(viewer: &mut Viewer, endpoint: &str, token: &str) -> bool {
    let node = viewer.node.clone();
    let callbacks = Callbacks {
        on_document: Some(doc_cb(move |doc: &Value| {
            let content = doc.get("content").and_then(Value::as_str).unwrap_or("");
            let mut n = node.borrow_mut();
            n.child = Some(Child {
                text: Some(content.to_string()),
            });
        })),
        ..Default::default()
    };
    viewer.env.check(CheckOptions {
        endpoint: endpoint.to_string(),
        token: token.to_string(),
        callbacks,
        fetch: None,
    })
}

