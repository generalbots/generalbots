//! Rust state machine for the #3803 sidebar inspector loader
//! (`01_sidebar_panel.js`) with deferred fragment replies.

use super::common::strip_tags;

fn panel_label(panel: &str) -> &'static str {
    match panel {
        "named-ranges" => "Named Ranges",
        "charts" => "Charts",
        "validations" => "Validations",
        "conditional-formats" => "Conditional Formatting",
        "external-links" => "External Links",
        "protection" => "Protection",
        "array-formulas" => "Array Formulas",
        "advanced-ranges" => "Advanced Actions",
        _ => "",
    }
}

#[derive(Default)]
struct PanelState {
    version: u64,
    book: String,
    closed: bool,
}

#[derive(Default)]
struct BodyState {
    html: String,
    text: String,
    aria_busy: Option<String>,
    retry: Option<String>,
    close_button: bool,
}

impl BodyState {
    fn clear(&mut self) {
        self.html.clear();
        self.text.clear();
        self.aria_busy = None;
        self.retry = None;
        self.close_button = false;
    }
}

struct SidebarWindow {
    sheet_id_binding: String,
    loaded_sheet: Option<String>,
    grid_html: String,
    drawer_hidden: bool,
    drawer_aria_hidden: String,
    title: String,
    body: BodyState,
    state: PanelState,
}

impl SidebarWindow {
    fn book_for(&self) -> String {
        let id = match &self.loaded_sheet {
            Some(id) => id.clone(),
            None => self.sheet_id_binding.clone(),
        };
        if id.is_empty() {
            "current".to_string()
        } else {
            id
        }
    }
}

struct SidebarCall {
    panel: String,
    method: String,
}

struct PendingReq {
    window: usize,
    panel: String,
    version: u64,
    book: String,
    aborted: bool,
}

pub struct SidebarEnv {
    windows: Vec<SidebarWindow>,
    calls: Vec<SidebarCall>,
    pending: Vec<PendingReq>,
}

impl SidebarEnv {
    pub fn new() -> Self {
        let grid = "<div class=\"vg-scroll\" data-grid=\"1\">A1</div>".to_string();
        let mut windows = Vec::new();
        for index in 0..2 {
            let book = format!("book-{}", index + 1);
            windows.push(SidebarWindow {
                sheet_id_binding: book.clone(),
                loaded_sheet: Some(book),
                grid_html: grid.clone(),
                drawer_hidden: true,
                drawer_aria_hidden: "true".to_string(),
                title: String::new(),
                body: BodyState::default(),
                state: PanelState {
                    closed: true,
                    ..PanelState::default()
                },
            });
        }
        Self {
            windows,
            calls: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub fn calls_len(&self) -> usize {
        self.calls.len()
    }

    pub fn grid_html(&self, window: usize) -> &str {
        &self.windows[window].grid_html
    }

    pub fn body_text(&self, window: usize) -> &str {
        &self.windows[window].body.text
    }

    pub fn body_html(&self, window: usize) -> &str {
        &self.windows[window].body.html
    }

    pub fn title(&self, window: usize) -> &str {
        &self.windows[window].title
    }

    pub fn drawer_open(&self, window: usize) -> bool {
        !self.windows[window].drawer_hidden
    }

    pub fn drawer_aria_hidden(&self, window: usize) -> &str {
        &self.windows[window].drawer_aria_hidden
    }

    pub fn aria_busy(&self, window: usize) -> Option<&str> {
        self.windows[window].body.aria_busy.as_deref()
    }

    pub fn retry(&self, window: usize) -> Option<&str> {
        self.windows[window].body.retry.as_deref()
    }

    pub fn close_button(&self, window: usize) -> bool {
        self.windows[window].body.close_button
    }

    pub fn fragments(&self, panel: &str) -> usize {
        self.calls.iter().filter(|call| call.panel == panel).count()
    }

    pub fn last_method(&self, panel: &str) -> Option<&str> {
        self.calls
            .iter()
            .rev()
            .find(|call| call.panel == panel)
            .map(|call| call.method.as_str())
    }

    pub fn set_workbook(&mut self, window: usize, id: &str) {
        self.windows[window].loaded_sheet = Some(id.to_string());
        self.windows[window].sheet_id_binding = id.to_string();
    }

    pub fn set_empty_workbook(&mut self, window: usize) {
        self.windows[window].loaded_sheet = None;
        self.windows[window].sheet_id_binding = "current".to_string();
    }

    fn abort_pending(&mut self, window: usize, keep_version: Option<u64>) {
        for pending in &mut self.pending {
            if pending.window == window {
                let keep = match keep_version {
                    Some(version) => pending.version == version,
                    None => false,
                };
                if !keep {
                    pending.aborted = true;
                }
            }
        }
    }

    pub fn open_panel(&mut self, window: usize, panel: &str) {
        let version = self.windows[window].state.version + 1;
        self.abort_pending(window, Some(version));
        let book = self.windows[window].book_for();
        let loaded = self.windows[window].loaded_sheet.clone();
        {
            let win = &mut self.windows[window];
            win.state.version = version;
            win.state.book = book.clone();
            win.state.closed = false;
            win.title = panel_label(panel).to_string();
            win.drawer_hidden = false;
            win.drawer_aria_hidden = "false".to_string();
            win.body.html = "<div class=\"sheet-inspector-state\" role=\"status\"><p class=\"sheet-inspector-message\">Loading...</p></div>".to_string();
            win.body.text = "Loading...".to_string();
            win.body.aria_busy = Some("true".to_string());
            win.body.retry = None;
            win.body.close_button = true;
        }
        if loaded.is_none() {
            let win = &mut self.windows[window];
            win.body.html = "<div class=\"sheet-inspector-state\" role=\"alert\"><p class=\"sheet-inspector-message\">Load a spreadsheet first.</p></div>".to_string();
            win.body.text = "Load a spreadsheet first.".to_string();
            win.body.aria_busy = None;
            win.body.retry = None;
            win.body.close_button = true;
            return;
        }
        self.calls.push(SidebarCall {
            panel: panel.to_string(),
            method: "POST".to_string(),
        });
        self.pending.push(PendingReq {
            window,
            panel: panel.to_string(),
            version,
            book,
            aborted: false,
        });
    }

    pub fn close(&mut self, window: usize) {
        self.windows[window].state.version += 1;
        self.abort_pending(window, None);
        let win = &mut self.windows[window];
        win.state.closed = true;
        win.state.book.clear();
        win.drawer_hidden = true;
        win.drawer_aria_hidden = "true".to_string();
        win.title.clear();
        win.body.clear();
    }

    fn take_pending(&mut self, panel: &str) -> Option<PendingReq> {
        let index = self.pending.iter().position(|pending| pending.panel == panel)?;
        Some(self.pending.remove(index))
    }

    pub fn reply(&mut self, panel: &str, html: &str, ok: bool, status: u16) {
        let pending = match self.take_pending(panel) {
            Some(pending) => pending,
            None => return,
        };
        if pending.aborted {
            return;
        }
        let window = pending.window;
        if self.windows[window].state.closed || self.windows[window].state.version != pending.version {
            return;
        }
        if self.windows[window].state.book != self.windows[window].book_for() {
            self.close(window);
            return;
        }
        if !ok {
            let reason = format!("HTTP {status}");
            let win = &mut self.windows[window];
            win.body.html = format!(
                "<div class=\"sheet-inspector-state\" role=\"alert\"><p class=\"sheet-inspector-message\">Error loading panel. {reason}</p></div>"
            );
            win.body.text = format!("Error loading panel. {reason}");
            win.body.aria_busy = None;
            win.body.retry = Some(panel.to_string());
            win.body.close_button = true;
            return;
        }
        let win = &mut self.windows[window];
        win.body.html = html.to_string();
        win.body.text = strip_tags(html);
        win.body.aria_busy = None;
        win.body.retry = None;
        win.body.close_button = false;
    }

    pub fn fail(&mut self, panel: &str, status: u16) {
        self.reply(panel, "", false, status);
    }

    pub fn reject(&mut self, panel: &str, message: &str) {
        let pending = match self.take_pending(panel) {
            Some(pending) => pending,
            None => return,
        };
        if pending.aborted {
            return;
        }
        let window = pending.window;
        if self.windows[window].state.closed || self.windows[window].state.version != pending.version {
            return;
        }
        if self.windows[window].state.book != self.windows[window].book_for() {
            self.close(window);
            return;
        }
        let win = &mut self.windows[window];
        win.body.html = format!(
            "<div class=\"sheet-inspector-state\" role=\"alert\"><p class=\"sheet-inspector-message\">Error loading panel. {message}</p></div>"
        );
        win.body.text = format!("Error loading panel. {message}");
        win.body.aria_busy = None;
        win.body.retry = Some(panel.to_string());
        win.body.close_button = true;
    }

    pub fn click_retry(&mut self, window: usize) {
        let panel = match self.windows[window].body.retry.clone() {
            Some(panel) => panel,
            None => return,
        };
        self.open_panel(window, &panel);
    }

    pub fn click_back(&mut self, window: usize) {
        if self.windows[window].body.close_button {
            self.close(window);
        }
    }

    pub fn press_escape(&mut self, window: usize) {
        if !self.windows[window].state.closed {
            self.close(window);
        }
    }

    pub fn invalidate_for_target(&mut self, target: &str) {
        let to_close: Vec<usize> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(_, win)| !win.state.closed && win.state.book.as_str() != target)
            .map(|(index, _)| index)
            .collect();
        for window in to_close {
            self.close(window);
        }
    }
}
