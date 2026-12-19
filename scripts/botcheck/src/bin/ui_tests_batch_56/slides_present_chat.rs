const DECK: &str = "deck-3833";
const REVISION: &str = "rev-7";

#[derive(Clone, Debug)]
struct SlideElement {
    kind: String,
    text: String,
}

#[derive(Clone, Debug)]
struct Slide {
    id: String,
    index: usize,
    elements: Vec<SlideElement>,
}

impl Slide {
    fn title(&self) -> String {
        for element in &self.elements {
            if element.kind == "title" && !element.text.trim().is_empty() {
                return element.text.trim().chars().take(120).collect();
            }
        }
        self.elements
            .iter()
            .find(|element| !element.text.trim().is_empty())
            .map(|element| element.text.trim().chars().take(120).collect())
            .unwrap_or_default()
    }

    fn body(&self, title: &str) -> String {
        let parts: Vec<String> = self
            .elements
            .iter()
            .filter(|element| element.kind != "title")
            .map(|element| element.text.trim().to_string())
            .filter(|text| !text.is_empty() && text != title)
            .collect();
        parts.join(" · ")
    }
}

#[derive(Clone, Debug)]
struct Payload {
    source: String,
    context: String,
    question: String,
    notes: Option<String>,
    notes_key: Option<String>,
}

#[derive(Clone, Debug)]
struct NotesPanel {
    status: String,
    body: String,
}

#[derive(Clone, Debug)]
struct Build {
    draft: String,
    has_slide: bool,
    load_entity_chat: bool,
    notes_response: String,
}

impl Default for Build {
    fn default() -> Self {
        Self {
            draft: String::new(),
            has_slide: true,
            load_entity_chat: true,
            notes_response: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
struct Fixture {
    deck: String,
    revision: String,
    has_helper: bool,
    canvas: Option<Slide>,
    thumb: Option<Slide>,
    input: String,
    has_chip: bool,
    delivered: Vec<Payload>,
    sent: Vec<String>,
    focus_calls: Vec<String>,
    fetch_calls: Vec<String>,
    status: String,
    notes_response: String,
    notes_panel: Option<NotesPanel>,
    notes_snapshot: Option<Slide>,
    notes_ready: Option<String>,
    notes_loading: bool,
}

fn canvas_slide(id: &str, title: &str, body: &str) -> Slide {
    let index = id.parse::<usize>().unwrap_or(0);
    Slide {
        id: id.to_string(),
        index,
        elements: vec![
            SlideElement {
                kind: "title".to_string(),
                text: title.to_string(),
            },
            SlideElement {
                kind: "text".to_string(),
                text: body.to_string(),
            },
        ],
    }
}

impl Fixture {
    fn build(options: Build) -> Self {
        let mut thumb = None;
        let mut canvas = None;
        if options.has_slide {
            thumb = Some(canvas_slide("2", "Quarterly results", ""));
            canvas = Some(canvas_slide(
                "2",
                "Quarterly results",
                "Revenue grew 12%",
            ));
        }
        Self {
            deck: DECK.to_string(),
            revision: REVISION.to_string(),
            has_helper: options.load_entity_chat,
            canvas,
            thumb,
            input: options.draft,
            has_chip: false,
            delivered: Vec::new(),
            sent: Vec::new(),
            focus_calls: Vec::new(),
            fetch_calls: Vec::new(),
            status: String::new(),
            notes_response: options.notes_response,
            notes_panel: None,
            notes_snapshot: None,
            notes_ready: None,
            notes_loading: false,
        }
    }

    fn active_slide(&self) -> Option<Slide> {
        let canvas = self.canvas.as_ref()?;
        let index = canvas.id.parse::<usize>().ok()?;
        let matching_thumb = self
            .thumb
            .as_ref()
            .filter(|thumb| thumb.id == canvas.id);
        let canvas_title = canvas.title();
        let thumb_title = matching_thumb.map(Slide::title).unwrap_or_default();
        let title = if !thumb_title.is_empty() {
            thumb_title
        } else if !canvas_title.is_empty() {
            canvas_title
        } else {
            format!("Slide {}", index + 1)
        };
        let mut slide = canvas.clone();
        slide.index = index;
        if slide.body(&title).is_empty() {
            if let Some(thumb) = matching_thumb {
                let body = thumb.body(&title);
                if let Some(body_element) = slide
                    .elements
                    .iter_mut()
                    .find(|element| element.kind != "title")
                {
                    body_element.text = body;
                }
            }
        }
        if let Some(title_element) = slide
            .elements
            .iter_mut()
            .find(|element| element.kind == "title")
        {
            title_element.text = title;
        }
        Some(Slide {
            id: index.to_string(),
            index,
            elements: slide.elements,
        })
    }

    fn set_slide(&mut self, id: usize, title: &str) {
        if let Some(canvas) = self.canvas.as_mut() {
            canvas.id = id.to_string();
            canvas.index = id;
            if let Some(element) = canvas.elements.iter_mut().find(|e| e.kind == "title") {
                element.text = title.to_string();
            }
        }
    }

    fn set_body_text(&mut self, text: &str) {
        if let Some(canvas) = self.canvas.as_mut() {
            if let Some(element) = canvas.elements.iter_mut().find(|e| e.kind != "title") {
                element.text = text.to_string();
            }
        }
    }

    fn fail(&mut self, message: &str) -> bool {
        self.status = message.to_string();
        false
    }

    fn context_with(slide: &Slide, base: &str) -> String {
        let body = slide.body(&slide.title());
        let excerpt = body.split_whitespace().collect::<Vec<_>>().join(" ");
        if excerpt.is_empty() {
            return base.to_string();
        }
        let before = "slide text: ";
        let separator = " · ";
        let room = 240usize
            .saturating_sub(base.chars().count() + separator.chars().count() + before.chars().count())
            .saturating_sub(1);
        if room < 12 {
            return base.to_string();
        }
        let chars: Vec<char> = excerpt.chars().collect();
        let text = if chars.len() > room {
            let mut cut: String = chars[..room].iter().collect();
            cut = cut.trim_end().to_string();
            cut.push('…');
            cut
        } else {
            excerpt
        };
        format!("{base}{separator}{before}{text}")
    }

    fn stage(&mut self, slide: &Slide, notes: &str) -> bool {
        if !self.has_helper {
            return self.fail("Could not open the chat.");
        }
        let deck_id = self.deck.clone();
        let source = format!(
            "slides:{}:slide:{}",
            deck_id.chars().take(40).collect::<String>(),
            slide.id
        );
        let slide_label = format!("Slide {} — {}", slide.index + 1, slide.title());
        let deck_short: String = deck_id.chars().take(8).collect();
        let mut base = format!(
            "Deck {deck_short} · revision {} · {slide_label} · private draft",
            self.revision
        );
        if !notes.is_empty() {
            base.push_str(" · speaker notes included");
        }
        let context = Self::context_with(slide, &base);
        let question = format!(
            "Help me present slide {} — {}. What should I emphasise, and what question might the audience ask?",
            slide.index + 1,
            slide.title()
        );
        let access_ok = self
            .active_slide()
            .map(|current| current.id == slide.id)
            .unwrap_or(false);
        if !access_ok {
            return self.fail("This selection is no longer available. Choose it again to ask about it.");
        }
        let payload = Payload {
            source: source.clone(),
            context: context.clone(),
            question: question.clone(),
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
        };
        if self.has_chip {
            self.delivered.push(payload);
            self.focus_calls.push("chat".to_string());
        } else {
            let mut text = format!("Context: {context}\n{question}");
            if !notes.is_empty() {
                text.push_str("\n\nSpeaker notes (private draft):\n");
                text.push_str(notes);
            }
            if self.input.trim().is_empty() {
                self.input = text;
            } else {
                self.input = format!("{text}\n{}", self.input);
            }
            self.focus_calls.push("chat".to_string());
        }
        if notes.is_empty() {
            self.status = format!(
                "Slide {} is ready to discuss in Chat. Review the draft before sending.",
                slide.index + 1
            );
        } else {
            self.status = format!(
                "Slide {} is ready to discuss in Chat with its speaker notes. Review the draft before sending.",
                slide.index + 1
            );
        }
        true
    }

    fn start_notes(&mut self, slide: &Slide) -> bool {
        if self.notes_loading {
            self.status = "Speaker notes are still loading.".to_string();
            return false;
        }
        let url = format!(
            "/api/slides/presenter/notes?presentation_id={}&slide_index={}&slide_id={}&revision={}",
            self.deck, slide.index, slide.id, self.revision
        );
        self.fetch_calls.push(url);
        self.notes_loading = true;
        self.notes_snapshot = Some(slide.clone());
        self.notes_panel = Some(NotesPanel {
            status: "Loading speaker notes…".to_string(),
            body: String::new(),
        });
        self.status = "Loading speaker notes…".to_string();
        true
    }

    fn open(&mut self, with_notes: bool) -> bool {
        let slide = match self.active_slide() {
            Some(slide) => slide,
            None => return self.fail("Select a slide, then try again."),
        };
        if !with_notes {
            return self.stage(&slide, "");
        }
        self.start_notes(&slide)
    }

    fn flush(&mut self) {
        if !self.notes_loading {
            return;
        }
        self.notes_loading = false;
        let snapshot = match self.notes_snapshot.clone() {
            Some(snapshot) => snapshot,
            None => return,
        };
        let current = self.active_slide();
        let same = current
            .as_ref()
            .map(|slide| slide.id == snapshot.id && slide.index == snapshot.index)
            .unwrap_or(false);
        if !same {
            self.notes_panel = None;
            self.notes_snapshot = None;
            self.notes_ready = None;
            self.status = "The deck changed, so the draft was not created.".to_string();
            return;
        }
        let notes = self.notes_response.trim().to_string();
        if notes.is_empty() {
            if let Some(panel) = self.notes_panel.as_mut() {
                panel.status =
                    "No speaker notes for this slide. Continue without them.".to_string();
            }
            self.status = "No speaker notes for this slide.".to_string();
            return;
        }
        self.notes_ready = Some(notes.clone());
        if let Some(panel) = self.notes_panel.as_mut() {
            panel.status =
                "Review the speaker notes before adding them to Chat.".to_string();
            panel.body = notes;
        }
        self.status =
            "Speaker notes included. Review them before adding them to the draft.".to_string();
    }

    fn add_notes(&mut self) -> bool {
        if self.notes_loading {
            self.status = "Speaker notes are still loading.".to_string();
            return false;
        }
        let snapshot = match self.notes_snapshot.clone() {
            Some(snapshot) => snapshot,
            None => return false,
        };
        let current = match self.active_slide() {
            Some(current) => current,
            None => {
                self.status = "The deck changed, so the draft was not created.".to_string();
                return false;
            }
        };
        if current.id != snapshot.id || current.index != snapshot.index {
            self.notes_panel = None;
            self.notes_snapshot = None;
            self.notes_ready = None;
            self.status = "The deck changed, so the draft was not created.".to_string();
            return false;
        }
        let notes = self.notes_ready.take().unwrap_or_default();
        let ok = self.stage(&current, &notes);
        if ok {
            self.notes_panel = None;
            self.notes_snapshot = None;
        }
        ok
    }
}


#[cfg(test)]
#[path = "slides_present_chat_tests.rs"]
mod tests;
