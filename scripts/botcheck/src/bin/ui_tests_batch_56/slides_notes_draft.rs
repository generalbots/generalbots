const DECK: &str = "deck-3834";
const REVISION: &str = "rev-8";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Payload {
    source: String,
    context: String,
    question: String,
    notes: Option<String>,
    notes_key: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Bound {
    source: String,
    notes: String,
    notes_key: String,
}

#[derive(Clone, Debug)]
struct Ctx {
    source: String,
    context: String,
    question: String,
    notes: String,
    notes_key: String,
}

#[derive(Clone, Debug)]
struct Review {
    source: String,
    context: String,
    question: String,
    cross_app: bool,
    notes: Option<String>,
    notes_key: Option<String>,
}

#[derive(Clone, Debug)]
struct ChatAbout {
    input: String,
    ctx: Option<Ctx>,
}

impl ChatAbout {
    fn new(input: &str) -> Self {
        Self {
            input: input.to_string(),
            ctx: None,
        }
    }

    fn bind(payload: &Payload) -> Bound {
        let source = payload
            .source
            .trim()
            .chars()
            .take(120)
            .collect::<String>();
        let notes = payload.notes.clone().unwrap_or_default();
        let key = payload
            .notes_key
            .clone()
            .unwrap_or_default()
            .trim()
            .to_string();
        let key = if key.is_empty() {
            source.clone()
        } else {
            key
        };
        if notes.is_empty() || key.is_empty() || key != source {
            return Bound {
                source,
                notes: String::new(),
                notes_key: String::new(),
            };
        }
        Bound {
            source,
            notes,
            notes_key: key,
        }
    }

    fn block(notes: &str) -> String {
        if notes.is_empty() {
            String::new()
        } else {
            format!("Speaker notes (private draft):\n{notes}")
        }
    }

    fn seed_notes(&mut self, notes: &str) {
        let text = Self::block(notes);
        if self.input.contains(&text) || text.is_empty() {
            return;
        }
        if self.input.trim().is_empty() {
            self.input = text;
        } else {
            self.input = format!("{}\n\n{text}", self.input.trim_end());
        }
    }

    fn remove_block(&mut self, notes: &str) {
        let text = Self::block(notes);
        if let Some(at) = self.input.find(&text) {
            self.input = self.input[..at].trim_end().to_string();
            return;
        }
        let label = "Speaker notes (private draft):";
        if let Some(at) = self.input.rfind(label) {
            self.input = self.input[..at].trim_end().to_string();
        }
    }

    fn consume(&mut self, payload: &Payload) {
        let bound = Self::bind(payload);
        if let Some(previous) = &self.ctx {
            if !previous.notes.is_empty()
                && (bound.notes_key != previous.notes_key || bound.notes != previous.notes)
            {
                let notes = previous.notes.clone();
                self.remove_block(&notes);
            }
        }
        self.ctx = Some(Ctx {
            source: if bound.source.is_empty() {
                String::new()
            } else {
                bound.source.clone()
            },
            context: payload.context.trim().to_string(),
            question: payload.question.clone(),
            notes: bound.notes,
            notes_key: bound.notes_key,
        });
        let ctx = self.ctx.clone().unwrap_or_else(|| { assert!(false, "ctx"); unreachable!() });
        if !ctx.question.is_empty() && self.input.trim().is_empty() {
            self.input = ctx.question.clone();
        }
        if !ctx.notes.is_empty() {
            self.seed_notes(&ctx.notes);
        }
    }

    fn review(&self) -> Option<Review> {
        let ctx = self.ctx.as_ref()?;
        let source = if !ctx.source.is_empty() {
            ctx.source.clone()
        } else {
            ctx.notes_key.clone()
        };
        let (notes, notes_key) = if !ctx.notes.is_empty() {
            (
                Some(ctx.notes.clone()),
                Some(if !ctx.notes_key.is_empty() {
                    ctx.notes_key.clone()
                } else {
                    source.clone()
                }),
            )
        } else {
            (None, None)
        };
        Some(Review {
            source,
            context: ctx.context.clone(),
            question: ctx.question.clone(),
            cross_app: true,
            notes,
            notes_key,
        })
    }

    fn remove_notes(&mut self) {
        let (notes, had_notes) = match self.ctx.as_ref() {
            Some(ctx) => (ctx.notes.clone(), !ctx.notes.is_empty()),
            None => (String::new(), false),
        };
        if !had_notes {
            return;
        }
        self.remove_block(&notes);
        if let Some(ctx) = self.ctx.as_mut() {
            ctx.notes.clear();
            ctx.notes_key.clear();
        }
    }
}

#[derive(Clone, Debug)]
struct StageCall {
    slide: String,
    notes: String,
}

#[derive(Clone, Debug)]
struct Fixture {
    notes_response: String,
    input: String,
    stage_calls: Vec<StageCall>,
    delivered: Vec<Payload>,
    sent: Vec<String>,
    chat: ChatAbout,
    notes_loading: bool,
    notes_ready: Option<String>,
    notes_snapshot_id: Option<String>,
}

impl Fixture {
    fn build(notes: &str) -> Self {
        Self {
            notes_response: notes.to_string(),
            input: String::new(),
            stage_calls: Vec::new(),
            delivered: Vec::new(),
            sent: Vec::new(),
            chat: ChatAbout::new(""),
            notes_loading: false,
            notes_ready: None,
            notes_snapshot_id: None,
        }
    }

    fn active_slide_id(&self) -> String {
        "2".to_string()
    }

    fn open(&mut self, with_notes: bool) -> bool {
        if with_notes {
            if self.notes_loading {
                return false;
            }
            self.notes_loading = true;
            self.notes_snapshot_id = Some(self.active_slide_id());
            self.notes_ready = None;
            return true;
        }
        let id = self.active_slide_id();
        self.stage(&id, "")
    }

    fn flush(&mut self) {
        if !self.notes_loading {
            return;
        }
        self.notes_loading = false;
        let text = self.notes_response.trim().to_string();
        self.notes_ready = Some(text);
    }

    fn is_pending(&self) -> bool {
        self.notes_loading
    }

    fn stage(&mut self, slide_id: &str, notes: &str) -> bool {
        self.stage_calls.push(StageCall {
            slide: slide_id.to_string(),
            notes: notes.to_string(),
        });
        let question = "Help me present slide 3 — Quarterly results. What should I emphasise, and what question might the audience ask?".to_string();
        let source = format!("slides:{DECK}:slide:{slide_id}");
        let context = format!(
            "Deck deck-383 · revision {REVISION} · Slide 3 — Quarterly results · private draft{}",
            if notes.is_empty() {
                ""
            } else {
                " · speaker notes included"
            }
        );
        let payload = Payload {
            source,
            context,
            question,
            notes: if notes.is_empty() {
                None
            } else {
                Some(notes.to_string())
            },
            notes_key: if notes.is_empty() {
                None
            } else {
                Some(format!("slides:{DECK}:slide:{slide_id}"))
            },
        };
        self.delivered.push(payload.clone());
        self.chat.consume(&payload);
        self.input = self.chat.input.clone();
        true
    }

    fn add_notes(&mut self) -> bool {
        if self.notes_loading {
            return false;
        }
        let snapshot = match &self.notes_snapshot_id {
            Some(id) => id.clone(),
            None => return false,
        };
        if snapshot != self.active_slide_id() {
            return false;
        }
        let notes = self.notes_ready.take().unwrap_or_default();
        self.stage(&self.active_slide_id(), &notes)
    }

    fn continue_without_notes(&mut self) -> bool {
        if self.notes_loading {
            return false;
        }
        let id = self.active_slide_id();
        self.stage(&id, "")
    }

    fn direct_handoff(&mut self, source: &str, context: &str, question: &str, notes: &str, notes_key: &str) {
        let payload = Payload {
            source: source.chars().take(120).collect(),
            context: context.to_string(),
            question: question.to_string(),
            notes: if notes.is_empty() {
                None
            } else {
                Some(notes.to_string())
            },
            notes_key: if notes.is_empty() {
                None
            } else {
                Some(notes_key.chars().take(120).collect())
            },
        };
        self.delivered.push(payload.clone());
        self.chat.consume(&payload);
        self.input = self.chat.input.clone();
    }
}


#[cfg(test)]
#[path = "slides_notes_draft_tests.rs"]
mod tests;
