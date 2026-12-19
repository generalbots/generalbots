use std::collections::VecDeque;

const DECK: &str = "deck-3834";
const REVISION: &str = "rev-8";

#[derive(Clone, Debug)]
struct Panel {
    status: String,
    body: String,
    body_hidden: bool,
}

#[derive(Clone, Debug)]
struct Snapshot {
    id: String,
    index: usize,
    stable_id: String,
    deck: String,
    revision: String,
}

#[derive(Clone, Debug)]
struct Payload {
    source: String,
    question: String,
    notes: Option<String>,
    notes_key: Option<String>,
}

#[derive(Clone, Debug)]
struct Fixture {
    slide_id: String,
    slide_index: usize,
    slide_title: String,
    stable_delivery: Option<String>,
    script: VecDeque<Result<String, String>>,
    next_result: Option<Result<String, String>>,
    pending: bool,
    phase: String,
    notes: String,
    snapshot: Option<Snapshot>,
    panel: Option<Panel>,
    status: String,
    fetch_calls: Vec<String>,
    delivered: Vec<Payload>,
    sent: Vec<String>,
}

impl Fixture {
    fn build(script: &[Result<String, String>]) -> Self {
        Self {
            slide_id: "2".to_string(),
            slide_index: 2,
            slide_title: "Quarterly results".to_string(),
            stable_delivery: None,
            script: script.iter().cloned().collect(),
            next_result: None,
            pending: false,
            phase: String::new(),
            notes: String::new(),
            snapshot: None,
            panel: None,
            status: String::new(),
            fetch_calls: Vec::new(),
            delivered: Vec::new(),
            sent: Vec::new(),
        }
    }

    fn stable_id(&self) -> String {
        self.stable_delivery
            .clone()
            .unwrap_or_else(|| self.slide_id.clone())
    }

    fn active_id(&self) -> String {
        self.stable_id()
    }

    fn revision(&self) -> String {
        REVISION.to_string()
    }

    fn set_slide(&mut self, id: usize, title: &str) {
        self.slide_id = id.to_string();
        self.slide_index = id;
        self.slide_title = title.to_string();
    }

    fn panel_text(&self, selector: &str) -> String {
        let panel = match &self.panel {
            Some(panel) => panel,
            None => return String::new(),
        };
        match selector {
            ".sl-present-notes-status" => panel.status.clone(),
            ".sl-present-notes-body" => panel.body.clone(),
            _ => String::new(),
        }
    }

    fn body_hidden(&self) -> bool {
        self.panel
            .as_ref()
            .map(|panel| panel.body_hidden)
            .unwrap_or(false)
    }

    fn render(&mut self, phase: &str) {
        let status = match phase {
            "loading" => "Loading speaker notes…",
            "ready" => "Review the speaker notes before adding them to Chat.",
            "removed" => "Speaker notes removed. The draft will open without them.",
            "empty" => "No speaker notes for this slide. Continue without them.",
            _ => "Could not load the speaker notes.",
        };
        let body = if phase == "ready" {
            self.notes.clone()
        } else {
            String::new()
        };
        self.panel = Some(Panel {
            status: status.to_string(),
            body,
            body_hidden: phase != "ready",
        });
    }

    fn start(&mut self) -> bool {
        if self.pending {
            self.status = "Speaker notes are still loading.".to_string();
            return false;
        }
        self.pending = true;
        self.phase = "loading".to_string();
        self.notes.clear();
        self.next_result = self.script.pop_front();
        let stable = self.stable_id();
        let mut url = format!(
            "/api/slides/presenter/notes?presentation_id={DECK}&slide_index={}&slide_id={stable}",
            self.slide_index
        );
        let rev = self.revision();
        if !rev.is_empty() {
            url.push_str(&format!("&revision={rev}"));
        }
        self.fetch_calls.push(url);
        self.snapshot = Some(Snapshot {
            id: self.slide_id.clone(),
            index: self.slide_index,
            stable_id: stable,
            deck: DECK.to_string(),
            revision: rev,
        });
        self.render("loading");
        self.status = "Loading speaker notes…".to_string();
        true
    }

    fn open(&mut self, with_notes: bool) -> bool {
        if !with_notes {
            let slide_id = self.active_id();
            return self.stage(&slide_id, "");
        }
        self.start()
    }

    fn is_current(&self) -> bool {
        let snapshot = match &self.snapshot {
            Some(snapshot) => snapshot,
            None => return false,
        };
        if snapshot.deck != DECK {
            return false;
        }
        if !snapshot.revision.is_empty()
            && !self.revision().is_empty()
            && snapshot.revision != self.revision()
        {
            return false;
        }
        if !snapshot.stable_id.is_empty() && !self.stable_id().is_empty() {
            return snapshot.stable_id == self.stable_id();
        }
        snapshot.id == self.slide_id && snapshot.index == self.slide_index
    }

    fn fail_stale(&mut self) {
        self.pending = false;
        self.snapshot = None;
        self.phase.clear();
        self.panel = None;
        self.status = "The deck changed, so the draft was not created.".to_string();
    }

    fn flush(&mut self) {
        if !self.pending {
            return;
        }
        if !self.is_current() {
            self.fail_stale();
            return;
        }
        let result = self.next_result.take();
        self.pending = false;
        match result {
            Some(Ok(notes)) => {
                let clean = notes.trim().to_string();
                self.notes = clean;
                if self.notes.is_empty() {
                    self.phase = "empty".to_string();
                    self.render("empty");
                    self.status = "No speaker notes for this slide.".to_string();
                } else {
                    self.phase = "ready".to_string();
                    self.render("ready");
                    self.status =
                        "Speaker notes included. Review them before adding them to the draft."
                            .to_string();
                }
            }
            _ => {
                self.phase = "error".to_string();
                self.render("error");
                self.status = "Could not load the speaker notes.".to_string();
            }
        }
    }

    fn stage(&mut self, slide_id: &str, notes: &str) -> bool {
        let source = format!("slides:{DECK}:slide:{slide_id}");
        let question = format!(
            "Help me present slide {} — {}. What should I emphasise, and what question might the audience ask?",
            self.slide_index + 1,
            self.slide_title
        );
        self.delivered.push(Payload {
            source: source.clone(),
            question,
            notes: if notes.is_empty() {
                None
            } else {
                Some(notes.to_string())
            },
            notes_key: if notes.is_empty() {
                None
            } else {
                Some(source)
            },
        });
        self.panel = None;
        true
    }

    fn finish(&mut self) {
        self.pending = false;
        self.snapshot = None;
        self.phase.clear();
        self.panel = None;
    }

    fn add_notes(&mut self) -> bool {
        if !matches!(self.phase.as_str(), "ready" | "removed" | "empty") {
            self.status = "Speaker notes are still loading.".to_string();
            return false;
        }
        if !self.is_current() {
            self.fail_stale();
            return false;
        }
        let slide_id = self.active_id();
        let notes = if self.phase == "ready" {
            self.notes.clone()
        } else {
            String::new()
        };
        let ok = self.stage(&slide_id, &notes);
        if ok {
            self.finish();
        }
        ok
    }

    fn continue_without_notes(&mut self) -> bool {
        if !matches!(self.phase.as_str(), "ready" | "removed" | "empty") {
            self.status = "Speaker notes are still loading.".to_string();
            return false;
        }
        if !self.is_current() {
            self.fail_stale();
            return false;
        }
        let slide_id = self.active_id();
        let ok = self.stage(&slide_id, "");
        if ok {
            self.finish();
        }
        ok
    }

    fn remove_notes(&mut self) -> bool {
        if self.phase != "ready" {
            return false;
        }
        self.notes.clear();
        self.phase = "removed".to_string();
        self.render("removed");
        self.status = "Speaker notes removed. The draft will open without them.".to_string();
        true
    }

    fn retry(&mut self) -> bool {
        if matches!(self.slide_id.as_str(), "") {
            self.pending = false;
            self.panel = None;
            self.status = "Select a slide, then try again.".to_string();
            return false;
        }
        self.start()
    }

    fn cancel(&mut self) -> bool {
        self.pending = false;
        self.snapshot = None;
        self.phase.clear();
        self.panel = None;
        self.status = "Speaker notes review closed.".to_string();
        true
    }
}

fn chip_block(notes: &str) -> String {
    if notes.is_empty() {
        String::new()
    } else {
        format!("Speaker notes (private draft):\n{notes}")
    }
}

fn chip_seed(input: &mut String, notes: &str) {
    let text = chip_block(notes);
    if text.is_empty() || input.contains(&text) {
        return;
    }
    if input.trim().is_empty() {
        *input = text;
    } else {
        *input = format!("{}\n\n{text}", input.trim_end());
    }
}

fn chip_remove(input: &mut String, notes: &str) {
    let text = chip_block(notes);
    if let Some(at) = input.find(&text) {
        *input = input[..at].trim_end().to_string();
        return;
    }
    let label = "Speaker notes (private draft):";
    if let Some(at) = input.rfind(label) {
        *input = input[..at].trim_end().to_string();
    }
}


#[cfg(test)]
#[path = "slides_present_notes_tests.rs"]
mod tests;
