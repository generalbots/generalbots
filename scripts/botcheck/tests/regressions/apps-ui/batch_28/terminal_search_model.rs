#[derive(Clone)]
struct SearchMatch {
    row: usize,
    col: usize,
    len: usize,
}

#[derive(Clone, Default)]
struct Search {
    query: String,
    matches: Vec<SearchMatch>,
    index: i64,
}

#[derive(Clone)]
struct Term {
    lines: Vec<String>,
    rows: usize,
    base_y: usize,
    viewport_y: usize,
    written: String,
    disable_stdin: bool,
    selection: Option<(usize, usize, usize)>,
}

impl Term {
    fn new() -> Self {
        Self {
            lines: Vec::new(),
            rows: 24,
            base_y: 0,
            viewport_y: 0,
            written: String::new(),
            disable_stdin: false,
            selection: None,
        }
    }
}

#[derive(Clone)]
struct Tab {
    term: Term,
    state: String,
    pending: usize,
    search: Search,
    ws_open: bool,
    ws_closed: bool,
}

struct TerminalApp {
    tabs: Vec<Tab>,
    active: i64,
    label_seq: usize,
    max_tabs: usize,
    find_bar_hidden: bool,
    find_input: String,
    find_count: String,
    live_count: String,
    live_count_hidden: bool,
    live_btn_disabled: bool,
    disconnect_hidden: bool,
    reconnect_hidden: bool,
    reconnect_is_connected: bool,
    active_element: String,
    connections: usize,
    sent: usize,
}

impl TerminalApp {
    fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: -1,
            label_seq: 0,
            max_tabs: 10,
            find_bar_hidden: true,
            find_input: String::new(),
            find_count: "0 / 0".to_string(),
            live_count: String::new(),
            live_count_hidden: true,
            live_btn_disabled: true,
            disconnect_hidden: false,
            reconnect_hidden: true,
            reconnect_is_connected: true,
            active_element: String::new(),
            connections: 0,
            sent: 0,
        }
    }

    fn boot() -> Self {
        let mut app = Self::new();
        app.add_tab();
        app
    }

    fn active_usize(&self) -> usize {
        if self.active < 0 {
            0
        } else {
            self.active as usize
        }
    }

    fn connect(&mut self, index: usize) {
        self.connections += 1;
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.state = "connected".to_string();
            tab.ws_open = true;
        }
    }

    fn add_tab(&mut self) -> usize {
        if self.tabs.len() >= self.max_tabs {
            return self.tabs.len().saturating_sub(1);
        }
        let index = self.tabs.len();
        self.label_seq += 1;
        self.tabs.push(Tab {
            term: Term::new(),
            state: "connecting".to_string(),
            pending: 0,
            search: Search {
                query: String::new(),
                matches: Vec::new(),
                index: -1,
            },
            ws_open: false,
            ws_closed: false,
        });
        self.switch_tab(index);
        self.connect(index);
        self.render_tabs_after_connect();
        index
    }

    fn render_tabs_after_connect(&mut self) {
        self.update_toolbar();
    }

    fn switch_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index as i64;
        self.sync_find();
        self.update_toolbar();
        self.active_element = format!("term:{index}");
    }

    fn switch_relative(&mut self, delta: i64) {
        if self.tabs.is_empty() {
            return;
        }
        let len = self.tabs.len() as i64;
        let next = (self.active + delta).rem_euclid(len) as usize;
        self.switch_tab(next);
    }

    fn sync_find(&mut self) {
        let index = self.active_usize();
        if let Some(tab) = self.tabs.get(index) {
            self.find_input = tab.search.query.clone();
        }
        self.update_find_count();
    }

    fn update_find_count(&mut self) {
        let index = self.active_usize();
        let (has_query, total, pos) = match self.tabs.get(index) {
            Some(tab) => (
                !tab.search.query.is_empty(),
                tab.search.matches.len(),
                tab.search.index,
            ),
            None => (false, 0, -1),
        };
        if !has_query {
            self.find_count = "0 / 0".to_string();
        } else if total == 0 {
            self.find_count = "No matches".to_string();
        } else {
            self.find_count = format!("{} / {}", pos + 1, total);
        }
    }

    fn find_matches(lines: &[String], query: &str) -> Vec<SearchMatch> {
        let mut out = Vec::new();
        if query.is_empty() {
            return out;
        }
        let needle = query.to_lowercase();
        let step = needle.chars().count().max(1);
        for (row, line) in lines.iter().enumerate() {
            let text = line.to_lowercase();
            let mut from = 0usize;
            while let Some(found) = text[from..].find(&needle) {
                let index = from + found;
                out.push(SearchMatch {
                    row,
                    col: index,
                    len: query.chars().count(),
                });
                from = index + step;
                if from > text.len() {
                    break;
                }
            }
        }
        out
    }

    fn run_search(&mut self) {
        let index = self.active_usize();
        let query = self.find_input.clone();
        let lines = match self.tabs.get(index) {
            Some(tab) => tab.term.lines.clone(),
            None => return,
        };
        let matches = Self::find_matches(&lines, &query);
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.search.query = query;
            tab.search.index = if matches.is_empty() { -1 } else { 0 };
            tab.search.matches = matches;
        }
        self.update_find_count();
        let count = self.tabs.get(index).map(|t| t.search.matches.len()).unwrap_or(0);
        if count > 0 {
            self.goto_match(index, 0);
        } else if let Some(tab) = self.tabs.get_mut(index) {
            tab.term.selection = None;
        }
    }

    fn goto_match(&mut self, tab_index: usize, match_index: usize) {
        if let Some(tab) = self.tabs.get_mut(tab_index) {
            if let Some(found) = tab.search.matches.get(match_index).cloned() {
                tab.term.selection = Some((found.col, found.row, found.len));
            }
        }
    }

    fn step_match(&mut self, delta: i64) {
        if self.find_bar_hidden {
            return;
        }
        let index = self.active_usize();
        let total = match self.tabs.get(index) {
            Some(tab) => tab.search.matches.len(),
            None => return,
        };
        if total == 0 {
            self.run_search();
            return;
        }
        let current = self.tabs[index].search.index;
        let next = (current + delta + total as i64) % total as i64;
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.search.index = next;
        }
        self.goto_match(index, next as usize);
        self.update_find_count();
    }

    fn update_live(&mut self) {
        let index = self.active_usize();
        let pending = self.tabs.get(index).map(|t| t.pending).unwrap_or(0);
        if pending > 0 {
            self.live_count = format!("{pending} new");
            self.live_count_hidden = false;
        } else {
            self.live_count.clear();
            self.live_count_hidden = true;
        }
        self.live_btn_disabled = pending == 0;
    }

    fn update_toolbar(&mut self) {
        let state = self.tabs.get(self.active_usize()).map(|t| t.state.clone());
        let can_disconnect = matches!(
            state.as_deref(),
            Some("connected") | Some("connecting")
        );
        let can_reconnect = matches!(
            state.as_deref(),
            Some("disconnected") | Some("error") | Some("unavailable")
        );
        self.disconnect_hidden = !can_disconnect;
        self.reconnect_hidden = !can_reconnect;
        self.update_live();
    }

    fn write_output(&mut self, tab_index: usize, text: &str) {
        let at_bottom = {
            let Some(tab) = self.tabs.get_mut(tab_index) else {
                return;
            };
            let at_bottom = tab.term.viewport_y >= tab.term.base_y;
            tab.term.written.push_str(text);
            at_bottom
        };
        if !at_bottom {
            let breaks = text.split('\n').count().saturating_sub(1);
            let added = if breaks > 0 { breaks } else { 1 };
            if let Some(tab) = self.tabs.get_mut(tab_index) {
                tab.pending += added;
            }
            self.update_live();
        } else if self.tabs.get(tab_index).map(|t| t.pending > 0).unwrap_or(false) {
            if let Some(tab) = self.tabs.get_mut(tab_index) {
                tab.pending = 0;
            }
            self.update_live();
        }
    }

    fn return_to_live(&mut self) {
        let index = self.active_usize();
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.pending = 0;
            tab.term.viewport_y = tab.term.base_y;
        }
        self.active_element = format!("term:{index}");
        self.update_live();
    }

    fn disconnect(&mut self) {
        let index = self.active_usize();
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        tab.state = "disconnected".to_string();
        if tab.ws_open {
            tab.ws_closed = true;
        }
        tab.ws_open = false;
        tab.term.disable_stdin = true;
        tab.term
            .written
            .push_str("Disconnected. Input is disabled; choose Reconnect to start a new shell.");
        self.update_toolbar();
        if !self.reconnect_hidden {
            self.active_element = "termReconnect".to_string();
        }
    }

    fn reconnect(&mut self) {
        let index = self.active_usize();
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.term.disable_stdin = false;
            tab.term
                .written
                .push_str("Starting a new shell — previous commands are not resent.");
        }
        self.connect(index);
        self.render_tabs_after_connect();
    }

    fn open_find(&mut self) {
        let index = self.active_usize();
        self.find_bar_hidden = false;
        if let Some(tab) = self.tabs.get(index) {
            self.find_input = tab.search.query.clone();
        }
        self.active_element = "termFindInput".to_string();
        self.run_search();
    }

    fn close_find(&mut self) {
        self.find_bar_hidden = true;
        self.active_element = format!("term:{}", self.active_usize());
    }

    fn handle_root_key(&mut self, key: &str, ctrl: bool, shift: bool) -> bool {
        let modifier = ctrl || key == "Meta";
        if modifier && !shift && (key == "f" || key == "F") {
            self.open_find();
            true
        } else if modifier && !shift && (key == "t" || key == "T") {
            self.add_tab();
            true
        } else if modifier && !shift && (key == "w" || key == "W") {
            true
        } else if modifier && shift && (key == "d" || key == "D") {
            self.disconnect();
            true
        } else if modifier && key == "PageDown" {
            self.switch_relative(1);
            true
        } else if modifier && key == "PageUp" {
            self.switch_relative(-1);
            true
        } else if modifier && shift && (key == "e" || key == "E") {
            self.return_to_live();
            true
        } else if key == "F3" {
            self.step_match(if shift { -1 } else { 1 });
            true
        } else {
            false
        }
    }
}


#[path = "terminal_keyboard_contract.rs"]
mod terminal_keyboard_contract;
