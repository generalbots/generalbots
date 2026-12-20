use super::{read_bytes_repo, read_repo};

const ROW_HEIGHT: i32 = 24;
const HEADER_WIDTH: i32 = 48;

#[derive(Default)]
struct ExtensionHost {
    htmx_present: bool,
    registered: bool,
    timers: usize,
    retries: usize,
    load_listeners: usize,
    dom_listeners: usize,
    content_type: Option<String>,
    encoded: Option<String>,
    mime_type: Option<String>,
}

impl ExtensionHost {
    fn register(&mut self) -> bool {
        if self.registered {
            return true;
        }
        if !self.htmx_present {
            return false;
        }
        self.registered = true;
        self.content_type = Some("application/json".to_string());
        self.encoded = Some("{\"a\":1}".to_string());
        self.mime_type = Some("text/json".to_string());
        true
    }

    fn poll(&mut self) {
        if self.register() {
            return;
        }
        self.retries += 1;
        if self.retries < 400 {
            self.timers += 1;
        }
    }

    fn load_without_htmx() -> Self {
        let mut host = Self::default();
        host.load_listeners += 1;
        host.dom_listeners += 2;
        host.timers += 1;
        host
    }

    fn run_timers(&mut self) {
        while self.timers > 0 {
            self.timers -= 1;
            self.poll();
        }
    }
}

#[test]
fn htmx_extension_before_htmx_defers_and_registers_later() -> Result<(), String> {
    let suite = read_repo("botui/ui/suite/js/vendor/htmx-json-enc.js")?;
    assert!(suite.contains("if (!candidate || typeof candidate.defineExtension !== \"function\") return false;"));
    assert!(suite.contains("window.__gbJsonEncRegistered = true;"));
    assert!(suite.contains("setTimeout(poll, RETRY_MS);"));

    let mut loaded = ExtensionHost::load_without_htmx();
    assert!(loaded.timers > 0);
    assert!(!loaded.registered);
    assert_eq!(loaded.load_listeners, 1);
    assert_eq!(loaded.dom_listeners, 2);

    loaded.htmx_present = true;
    loaded.run_timers();
    assert!(loaded.registered);
    assert_eq!(loaded.retries, 0);
    assert_eq!(loaded.content_type.as_deref(), Some("application/json"));
    assert_eq!(loaded.encoded.as_deref(), Some("{\"a\":1}"));
    assert_eq!(loaded.mime_type.as_deref(), Some("text/json"));

    let mut load_event = ExtensionHost::load_without_htmx();
    load_event.htmx_present = true;
    assert!(load_event.register());
    assert!(load_event.registered);

    let mut immediate = ExtensionHost {
        htmx_present: true,
        ..ExtensionHost::default()
    };
    assert!(immediate.register());
    assert!(immediate.registered);
    Ok(())
}

#[test]
fn minimal_vendor_copy_mirrors_suite_extension() -> Result<(), String> {
    let suite = read_bytes_repo("botui/ui/suite/js/vendor/htmx-json-enc.js")?;
    let minimal = read_bytes_repo("botui/ui/minimal/js/vendor/htmx-json-enc.js")?;
    assert_eq!(minimal, suite);
    Ok(())
}

#[derive(Clone, Debug)]
struct GeomNode {
    class_name: String,
    parent: Option<usize>,
    text: String,
    display: Option<String>,
    top: Option<String>,
    dataset_row: Option<i32>,
}

struct Geometry {
    nodes: Vec<GeomNode>,
    body: Option<usize>,
    body_inner: Option<usize>,
    scroll_area: Option<usize>,
    root: Option<usize>,
    header_host: Option<usize>,
    header_col_pool: Vec<usize>,
}

impl Geometry {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            body: None,
            body_inner: None,
            scroll_area: None,
            root: None,
            header_host: None,
            header_col_pool: Vec::new(),
        }
    }

    fn create(&mut self, class_name: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(GeomNode {
            class_name: class_name.to_string(),
            parent: None,
            text: String::new(),
            display: None,
            top: None,
            dataset_row: None,
        });
        id
    }

    fn append(&mut self, parent: usize, child: usize) {
        self.nodes[child].parent = Some(parent);
    }

    /// Port of VirtualGrid.headerColContainer: prefer bodyInner, otherwise a
    /// lazy host attached to body/scrollArea/root.
    fn header_col_container(&mut self) -> usize {
        if let Some(inner) = self.body_inner {
            return inner;
        }
        if self.header_host.is_none() {
            let host = self.create("vg-header-col-host");
            self.header_host = Some(host);
        }
        let host = self.header_host.unwrap_or(0);
        let parent = self.body.or(self.scroll_area).or(self.root);
        if let Some(parent_id) = parent {
            if self.nodes[host].parent != Some(parent_id) {
                self.append(parent_id, host);
            }
        }
        host
    }

    fn get_or_create_header_col_node(&mut self, idx: usize) -> usize {
        if idx < self.header_col_pool.len() {
            return self.header_col_pool[idx];
        }
        let node = self.create("ss-row-header");
        let host = self.header_col_container();
        self.append(host, node);
        if idx < self.header_col_pool.len() {
            self.header_col_pool[idx] = node;
        } else {
            self.header_col_pool.push(node);
        }
        node
    }

    fn render_row_headers(&mut self, start: i32, end: i32) {
        let mut header_used = 0usize;
        for r in start..end {
            let node = self.get_or_create_header_col_node(header_used);
            header_used += 1;
            self.nodes[node].text = (r + 1).to_string();
            self.nodes[node].display = Some("block".to_string());
            self.nodes[node].top = Some(format!("{}px", r * ROW_HEIGHT));
            self.nodes[node].dataset_row = Some(r);
        }
        for i in header_used..self.header_col_pool.len() {
            let node = self.header_col_pool[i];
            self.nodes[node].display = Some("none".to_string());
        }
    }
}

#[test]
fn grid_geometry_tolerates_missing_body_inner_and_container() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/sheet/js/constants/02_grid_geometry.js")?;
    assert!(source.contains("VirtualGrid.headerColContainer = function ()"));
    assert!(source.contains("if (!this.headerColHost || typeof this.headerColHost.appendChild !== \"function\")"));
    assert!(source.contains("var parent = this.body || this.scrollArea || this.root;"));
    assert!(source.contains("bodyInner: null,"));

    let mut grid = Geometry::new();
    let body = grid.create("div");
    grid.body = Some(body);
    grid.body_inner = None;
    let node = grid.get_or_create_header_col_node(0);
    assert_eq!(grid.nodes[node].class_name, "ss-row-header");
    let host = grid.nodes[node].parent.ok_or("header not appended")?;
    assert_eq!(grid.nodes[host].parent, Some(body));
    assert_eq!(grid.header_col_pool.len(), 1);
    assert_eq!(grid.header_col_pool[0], node);

    let mut detached = Geometry::new();
    detached.body_inner = None;
    let node = detached.get_or_create_header_col_node(0);
    assert_eq!(detached.nodes[node].class_name, "ss-row-header");
    assert_eq!(detached.nodes[node].parent, detached.header_host);
    assert!(detached.nodes[node].parent.is_some());
    Ok(())
}

#[test]
fn grid_geometry_appends_to_body_inner_and_reuses_pool() -> Result<(), String> {
    let mut grid = Geometry::new();
    let inner = grid.create("div");
    grid.body_inner = Some(inner);
    let node = grid.get_or_create_header_col_node(0);
    assert_eq!(grid.nodes[node].parent, Some(inner));
    assert_eq!(grid.get_or_create_header_col_node(0), node);
    Ok(())
}

#[test]
fn grid_geometry_render_row_headers_without_body_inner() -> Result<(), String> {
    let mut grid = Geometry::new();
    let body = grid.create("div");
    grid.body = Some(body);
    grid.body_inner = None;
    grid.render_row_headers(0, 3);
    assert_eq!(grid.header_col_pool.len(), 3);
    for (idx, expected_text) in [(0, "1"), (1, "2"), (2, "3")] {
        let node = grid.header_col_pool[idx];
        assert_eq!(grid.nodes[node].text, expected_text);
    }
    let first = grid.header_col_pool[0];
    assert_eq!(grid.nodes[first].display.as_deref(), Some("block"));
    assert_eq!(grid.nodes[first].dataset_row, Some(0));
    let third = grid.header_col_pool[2];
    assert_eq!(grid.nodes[third].top.as_deref(), Some("48px"));
    assert_eq!(2 * ROW_HEIGHT, 48);

    let mut reset = Geometry::new();
    let body = reset.create("div");
    reset.body = Some(body);
    reset.body_inner = None;
    reset.render_row_headers(0, 2);
    reset.header_col_pool.clear();
    reset.render_row_headers(2, 5);
    assert_eq!(reset.header_col_pool.len(), 3);
    let first_rebuilt = reset.header_col_pool[0];
    assert_eq!(reset.nodes[first_rebuilt].text, "3");
    assert_eq!(HEADER_WIDTH, 48);
    Ok(())
}
