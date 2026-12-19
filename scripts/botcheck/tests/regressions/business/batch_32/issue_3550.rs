use crate::business::batch_32::batch_common::common::{ensure, read_suite};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct Block {
    content: String,
}

#[derive(Clone, Debug)]
struct Page {
    title: String,
    blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
struct PendingSave {
    page_id: String,
    blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
struct GetEntry {
    url: String,
    ticket: i64,
    resolved: bool,
}

struct WorkspaceEnv {
    title_value: String,
    title_disabled: bool,
    rendered_blocks: Vec<String>,
    status_text: String,
    current_page_id: Option<String>,
    current_blocks: Vec<Block>,
    save_timer: Option<usize>,
    next_timer: usize,
    timers: Vec<usize>,
    pending_save: Option<PendingSave>,
    page_request_seq: i64,
    gets: Vec<GetEntry>,
    puts: Vec<(String, Value)>,
}

impl WorkspaceEnv {
    fn new() -> Self {
        Self {
            title_value: String::new(),
            title_disabled: false,
            rendered_blocks: Vec::new(),
            status_text: String::new(),
            current_page_id: None,
            current_blocks: Vec::new(),
            save_timer: None,
            next_timer: 0,
            timers: Vec::new(),
            pending_save: None,
            page_request_seq: 0,
            gets: Vec::new(),
            puts: Vec::new(),
        }
    }

    fn status(&mut self, text: &str) {
        self.status_text = text.to_string();
    }

    fn set_editor_busy(&mut self, busy: bool) {
        self.title_disabled = busy;
    }

    fn render_blocks(&mut self, blocks: &[Block]) {
        self.current_blocks = blocks.to_vec();
        if self.current_blocks.is_empty() {
            self.current_blocks.push(Block {
                content: String::new(),
            });
        }
        self.rendered_blocks = self
            .current_blocks
            .iter()
            .map(|block| block.content.clone())
            .collect();
    }

    fn first_block_text(&self) -> String {
        self.rendered_blocks
            .first()
            .cloned()
            .unwrap_or_default()
    }

    fn save_page(&mut self, blocks: &[Block], page_id: &str) -> bool {
        let target = if page_id.is_empty() {
            match &self.current_page_id {
                Some(id) => id.clone(),
                None => return false,
            }
        } else {
            page_id.to_string()
        };
        let url = format!("/api/ui/pages/{target}/editor");
        let body = json!({
            "blocks": blocks
                .iter()
                .map(|block| json!({ "content": block.content.clone() }))
                .collect::<Vec<_>>()
        });
        self.puts.push((url, body));
        self.status("Saved");
        true
    }

    fn clear_timer(&mut self, id: usize) {
        self.timers.retain(|timer| *timer != id);
    }

    fn flush_pending_save(&mut self) -> bool {
        let Some(timer) = self.save_timer.take() else {
            return true;
        };
        self.clear_timer(timer);
        let Some(save) = self.pending_save.take() else {
            return true;
        };
        self.save_page(&save.blocks, &save.page_id)
    }

    fn open_workspace_page(&mut self, page_id: &str) {
        if page_id.is_empty() {
            return;
        }
        self.page_request_seq += 1;
        let ticket = self.page_request_seq;
        self.set_editor_busy(true);
        self.status("Opening page…");
        if !self.flush_pending_save() {
            self.set_editor_busy(false);
            self.status("Could not open page");
            return;
        }
        let url = format!("/api/ui/pages/{page_id}/editor");
        self.gets.push(GetEntry {
            url,
            ticket,
            resolved: false,
        });
    }

    fn resolve_get(&mut self, page_id: &str, page: Page) {
        let marker = format!("/pages/{page_id}/editor");
        let Some(entry) = self
            .gets
            .iter_mut()
            .find(|entry| !entry.resolved && entry.url.contains(&marker))
        else {
            return;
        };
        entry.resolved = true;
        if entry.ticket != self.page_request_seq {
            return;
        }
        self.current_page_id = Some(page_id.to_string());
        self.title_value = if page.title.is_empty() {
            "Untitled".to_string()
        } else {
            page.title
        };
        self.render_blocks(&page.blocks);
        self.set_editor_busy(false);
        self.status("Opened");
    }

    fn schedule_block_save(&mut self) {
        let Some(page_id) = self.current_page_id.clone() else {
            return;
        };
        self.pending_save = Some(PendingSave {
            page_id,
            blocks: self.current_blocks.clone(),
        });
        if let Some(timer) = self.save_timer.take() {
            self.clear_timer(timer);
        }
        self.next_timer += 1;
        let timer = self.next_timer;
        self.timers.push(timer);
        self.save_timer = Some(timer);
    }

    fn dispatch_blocks_input_block(&mut self) {
        self.schedule_block_save();
    }

    fn run_timers(&mut self) {
        let run = std::mem::take(&mut self.timers);
        for timer in run {
            if self.save_timer == Some(timer) {
                self.save_timer = None;
                if let Some(save) = self.pending_save.take() {
                    let _ = self.save_page(&save.blocks, &save.page_id);
                }
            }
        }
    }
}

pub fn issue_3550_late_get_dropped() -> Result<(), String> {
    let mut state = WorkspaceEnv::new();
    state.open_workspace_page("p1");
    state.open_workspace_page("p2");
    ensure(
        state
            .gets
            .iter()
            .any(|entry| entry.url.contains("/pages/p2/editor") && !entry.resolved),
        "a GET for p2 is in flight",
    )?;
    state.resolve_get(
        "p2",
        Page {
            title: "Second".to_string(),
            blocks: vec![Block {
                content: "second page".to_string(),
            }],
        },
    );
    ensure(
        state.title_value == "Second",
        "the second page renders first",
    )?;
    ensure(
        !state.title_disabled && state.status_text == "Opened",
        "the editor finishes loading",
    )?;
    state.resolve_get(
        "p1",
        Page {
            title: "First".to_string(),
            blocks: vec![Block {
                content: "first page".to_string(),
            }],
        },
    );
    ensure(
        state.title_value == "Second",
        "the late first-page answer is dropped",
    )?;
    ensure(
        state.first_block_text() == "second page",
        "blocks keep the current page content",
    )?;
    Ok(())
}

pub fn issue_3550_debounced_save_page_bound() -> Result<(), String> {
    let mut state = WorkspaceEnv::new();
    state.open_workspace_page("p1");
    state.resolve_get(
        "p1",
        Page {
            title: "First".to_string(),
            blocks: vec![Block {
                content: "original text".to_string(),
            }],
        },
    );
    state.dispatch_blocks_input_block();
    state.open_workspace_page("p2");
    state.resolve_get(
        "p2",
        Page {
            title: "Second".to_string(),
            blocks: vec![Block {
                content: "second page".to_string(),
            }],
        },
    );
    state.run_timers();
    ensure(
        state.puts.len() == 1,
        "exactly one debounced save is sent",
    )?;
    let (url, body) = &state.puts[0];
    ensure(
        url.contains("/pages/p1/editor"),
        format!("the save is bound to the edited page, got {url}"),
    )?;
    ensure(
        !state
            .puts
            .iter()
            .any(|(put_url, _)| put_url.contains("/pages/p2/editor")),
        "the newly selected page is never saved with the old edits",
    )?;
    ensure(
        body.get("blocks")
            .and_then(Value::as_array)
            .and_then(|blocks| blocks.first())
            .and_then(|block| block.get("content"))
            .and_then(Value::as_str)
            == Some("original text"),
        "the saved payload keeps the edit from the original page",
    )?;
    Ok(())
}

pub fn issue_3550_source_contracts() -> Result<(), String> {
    let source = read_suite("workspace/workspace-inline.js")?;
    for needle in [
        "var pageRequestSeq = 0;",
        "var ticket = ++pageRequestSeq;",
        "if (ticket !== pageRequestSeq) return;",
        "pendingSave = { pageId: pageId, blocks: collectBlocks() };",
        "savePage({ blocks: save.blocks }, save.pageId)",
        "window.openWorkspacePage = openWorkspacePage;",
    ] {
        ensure(
            source.contains(needle),
            format!("workspace-inline.js carries {needle}"),
        )?;
    }
    Ok(())
}
