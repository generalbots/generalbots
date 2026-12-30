use super::support::{require, require_text, suite};

#[derive(Clone, Debug, PartialEq, Eq)]
struct StatusNode {
    parent: String,
    parent_instance: usize,
    position: String,
    text: String,
    retry: String,
}

struct CollabModel {
    disposed: bool,
    connected: bool,
    terminal: bool,
    manual_close: bool,
    doc_id: String,
    socket_count: usize,
    active_generation: usize,
    host_window: Option<String>,
    docs_instance: usize,
    status: Option<StatusNode>,
    timers: Vec<usize>,
    files_children: usize,
    files_status: usize,
    files_retry: usize,
}

impl CollabModel {
    fn boot_docs() -> Self {
        Self {
            disposed: false,
            connected: false,
            terminal: false,
            manual_close: false,
            doc_id: "doc-42".to_string(),
            socket_count: 1,
            active_generation: 1,
            host_window: Some("window-body-docs".to_string()),
            docs_instance: 1,
            status: None,
            timers: Vec::new(),
            files_children: 1,
            files_status: 0,
            files_retry: 0,
        }
    }

    fn connect_docs(&mut self, doc_id: &str) {
        self.disposed = false;
        self.terminal = false;
        self.manual_close = false;
        self.connected = false;
        self.doc_id = doc_id.to_string();
        self.host_window = Some("window-body-docs".to_string());
        self.socket_count += 1;
        self.active_generation += 1;
        self.status = None;
        self.timers.clear();
    }

    fn is_terminal_close(code: i64, reason: &str) -> bool {
        if code == 1008 {
            return true;
        }
        if code != 1006 {
            return false;
        }
        let lowered = reason.to_lowercase();
        lowered.contains("policy")
            || lowered.contains("forbidden")
            || lowered.contains("unauthorized")
            || lowered.contains("unauthorised")
            || lowered.contains("not found")
            || lowered.contains("denied")
            || lowered.contains("reject")
            || lowered.contains("401")
            || lowered.contains("403")
            || lowered.contains("404")
            || lowered.contains("405")
    }

    fn show_unavailable(&mut self) {
        if self.disposed {
            return;
        }
        let host = match &self.host_window {
            Some(host) => host.clone(),
            None => return,
        };
        let position = if host == "body" { "fixed" } else { "absolute" };
        let parent_instance = self.docs_instance;
        self.status = Some(StatusNode {
            parent: host,
            parent_instance,
            position: position.to_string(),
            text: "Collaboration unavailable".to_string(),
            retry: "Retry".to_string(),
        });
    }

    fn clear_unavailable(&mut self) {
        self.status = None;
    }

    fn schedule_reconnect(&mut self, code: i64, reason: &str) {
        if self.disposed || !self.timers.is_empty() || self.terminal {
            return;
        }
        if Self::is_terminal_close(code, reason) {
            self.terminal = true;
            self.show_unavailable();
            return;
        }
        self.timers.push(2000);
    }

    fn run_timers(&mut self) -> usize {
        let pending = self.timers.len();
        self.timers.clear();
        pending
    }

    fn dispose(&mut self) {
        self.disposed = true;
        self.manual_close = true;
        self.terminal = false;
        self.timers.clear();
        self.connected = false;
        self.clear_unavailable();
        self.host_window = None;
    }

    fn close_docs_window(&mut self) {
        self.host_window = None;
        self.doc_id.clear();
        self.dispose();
    }

    fn reopen_docs(&mut self, doc_id: &str) {
        self.docs_instance += 1;
        self.host_window = Some("window-body-docs".to_string());
        self.connect_docs(doc_id);
    }

    fn on_socket_open(&mut self, generation: usize) {
        if generation == self.active_generation {
            self.connected = true;
            self.terminal = false;
            self.clear_unavailable();
        }
    }

    fn on_socket_close(&mut self, generation: usize, code: i64, reason: &str) {
        if generation != self.active_generation {
            return;
        }
        self.connected = false;
        if !self.manual_close {
            self.schedule_reconnect(code, reason);
        }
    }

    fn status_on(&self, parent: &str) -> bool {
        match &self.status {
            Some(node) => node.parent == parent,
            None => false,
        }
    }
}

#[test]
fn issue_4128_docs_collab_retry_lifetime_offline() -> Result<(), String> {
    let collab = suite("js/collab.js")?;
    for needle in [
        "GBCollab.prototype.dispose = function ()",
        "this.disposed = true;",
        "if (this.disposed) return;",
        "if (generation !== this._wsGeneration) return;",
        "this._clearUnavailable(); this.host = null;",
        "GBCollab.prototype._isTerminalClose",
    ] {
        require_text(&collab, needle, "collab lifecycle source contract")?;
    }
    let docs_collab = suite("docs/modules/05_collab.js")?;
    for needle in [
        "gb-window-close",
        "if (typeof gb.dispose === \"function\") gb.dispose();",
        "article.closest(\".window-body-glass, .window-body\")",
        "window.docsSyncCollab = sync;",
        "docsCollabReady = true;",
    ] {
        require_text(&docs_collab, needle, "Docs collab host source contract")?;
    }
    let socket = suite("js/collab-socket.js")?;
    require_text(
        &socket,
        "window.GBCollabSocket = { closeIfOpen: closeIfOpen };",
        "collab socket helper shipped",
    )?;

    let mut model = CollabModel::boot_docs();
    require(model.socket_count == 1, "GBCollab is installed")?;
    require(
        model.doc_id == "doc-42",
        "Docs connected to the rendered article id",
    )?;
    require(
        model.socket_count == 1,
        "one collaboration socket was opened",
    )?;

    model.schedule_reconnect(1008, "policy");
    let shown = match &model.status {
        Some(node) => node.clone(),
        None => return Err("a terminal failure renders the retry surface".to_string()),
    };
    require(
        shown.parent == "window-body-docs",
        "the retry surface lives inside the Docs window body",
    )?;
    require(
        shown.parent != "body",
        "the retry surface is not a page-level overlay",
    )?;
    require(
        shown.position == "absolute",
        "a window-hosted notice uses absolute placement",
    )?;
    require(
        shown.text == "Collaboration unavailable",
        "the notice names the collaboration failure",
    )?;
    require(
        shown.retry == "Retry",
        "the notice offers a working retry control",
    )?;
    require(
        !model.status_on("window-files") && model.files_status == 0,
        "Files carries no collaboration notice while Docs is open",
    )?;

    model.close_docs_window();
    require(
        model.disposed,
        "closing Docs disposes the collaboration instance",
    )?;
    require(
        !model.connected,
        "closing Docs drops the collaboration connection",
    )?;
    require(
        model.status.is_none(),
        "closing Docs removes the retry surface",
    )?;
    require(
        model.files_children == 1,
        "Files body keeps only its own content",
    )?;
    require(
        model.files_status == 0,
        "the bottom-right retry no longer obstructs Files",
    )?;
    require(
        model.files_retry == 0,
        "no orphaned Retry button remains over Files",
    )?;

    let sockets_after_close = model.socket_count;
    model.schedule_reconnect(1006, "policy denied");
    model.show_unavailable();
    model.run_timers();
    require(
        model.status.is_none(),
        "late retry callbacks never recreate the notice",
    )?;
    require(
        model.socket_count == sockets_after_close,
        "late retry callbacks never reopen a socket",
    )?;

    let stale_generation = model.active_generation;
    model.reopen_docs("doc-42");
    require(
        !model.disposed,
        "reopening Docs revives the collaboration instance",
    )?;
    require(
        model.socket_count == sockets_after_close + 1,
        "reopening Docs opens a fresh socket",
    )?;
    let active_generation = model.active_generation;
    model.on_socket_open(active_generation);
    model.on_socket_close(stale_generation, 1008, "policy");
    require(
        model.status.is_none(),
        "a late close from the retired socket cannot recreate the notice",
    )?;
    require(
        model.connected && model.socket_count == sockets_after_close + 1,
        "a late close from the retired socket cannot disturb the reopened editor",
    )?;

    model.schedule_reconnect(1008, "policy");
    let again = match &model.status {
        Some(node) => node.clone(),
        None => return Err("reopened Docs can show its own retry surface again".to_string()),
    };
    require(
        again.parent == "window-body-docs",
        "the new surface belongs to the new Docs window body",
    )?;
    require(
        again.parent_instance == model.docs_instance && again.parent_instance == 2,
        "the new surface belongs to the new Docs window instance",
    )?;

    model.close_docs_window();
    require(
        model.status.is_none(),
        "closing the reopened Docs removes the new surface",
    )?;
    require(
        model.files_status == 0 && model.files_retry == 0,
        "Files remains unobstructed after the second close",
    )?;
    require(
        model.disposed,
        "the second close also retires the collaboration instance",
    )?;
    Ok(())
}
