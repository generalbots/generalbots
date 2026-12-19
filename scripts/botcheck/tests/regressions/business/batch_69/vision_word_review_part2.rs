use super::*;

impl WordReview {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.states.clear();
        self.records.clear();
    }

    pub fn state_for(&mut self, record: &Value) -> String {
        let key = run_key(record);
        if !self.states.contains_key(&key) {
            self.states.insert(
                key.clone(),
                ReviewState {
                    threshold: 0.6,
                    current: None,
                    reviewed: BTreeSet::new(),
                    edits: BTreeMap::new(),
                    trail: Vec::new(),
                    redo: Vec::new(),
                    seq: 0,
                },
            );
        }
        self.records.insert(key.clone(), record.clone());
        key
    }

    pub fn state(&self, key: &str) -> Option<&ReviewState> {
        self.states.get(key)
    }

    pub fn state_mut(&mut self, key: &str) -> Option<&mut ReviewState> {
        self.states.get_mut(key)
    }

    pub fn pending_words<'a>(&self, words: &'a [Word], key: &str) -> Vec<&'a Word> {
        let state = match self.states.get(key) {
            Some(value) => value,
            None => return Vec::new(),
        };
        words
            .iter()
            .filter(|word| {
                matches!(word.confidence, Some(confidence) if confidence < state.threshold)
                    && !state.reviewed.contains(&word.id)
            })
            .collect()
    }

    pub fn unscored_words<'a>(&self, words: &'a [Word], key: &str) -> Vec<&'a Word> {
        let state = match self.states.get(key) {
            Some(value) => value,
            None => return Vec::new(),
        };
        words
            .iter()
            .filter(|word| word.confidence.is_none() && !state.reviewed.contains(&word.id))
            .collect()
    }

    pub fn current_word<'a>(&self, words: &'a [Word], key: &str) -> Option<&'a Word> {
        let state = self.states.get(key)?;
        if let Some(current) = state.current.as_ref() {
            if let Some(word) = words.iter().find(|word| &word.id == current) {
                return Some(word);
            }
        }
        self.pending_words(words, key)
            .first()
            .copied()
            .or_else(|| self.unscored_words(words, key).first().copied())
    }

    pub fn display_of(&self, word: Option<&Word>, key: &str) -> String {
        let word = match word {
            Some(value) => value,
            None => return String::new(),
        };
        match self.states.get(key).and_then(|state| state.edits.get(&word.id)) {
            Some(value) => value.clone(),
            None => word.text.clone(),
        }
    }

    pub fn reviewed_text(&mut self, record: &Value) -> String {
        let key = self.state_for(record);
        let mut text = text_of(record);
        let words = normalize_words(record);
        let state = match self.states.get(&key) {
            Some(value) => value,
            None => return text,
        };
        let mut edits: Vec<&Word> = words
            .iter()
            .filter(|word| state.edits.contains_key(&word.id) && word.start.is_some())
            .collect();
        edits.sort_by(|a, b| b.start.cmp(&a.start));
        for word in edits {
            let start = match word.start {
                Some(value) => value,
                None => continue,
            };
            let end = match word.end {
                Some(value) => value,
                None => continue,
            };
            let replacement = match state.edits.get(&word.id) {
                Some(value) => value.clone(),
                None => continue,
            };
            let prefix = match text.get(..start) {
                Some(value) => value.to_string(),
                None => continue,
            };
            let suffix = match text.get(end..) {
                Some(value) => value.to_string(),
                None => continue,
            };
            text = format!("{prefix}{replacement}{suffix}");
        }
        text
    }

    pub fn correct_word(
        &mut self,
        key: &str,
        words: &[Word],
        id: &str,
        text: &str,
    ) -> Option<TrailEntry> {
        let word = words.iter().find(|word| word.id == id)?.clone();
        let record = self.records.get(key)?;
        let run_id = run_id_of(record);
        let digest = digest_of(record);
        let state = self.states.get_mut(key)?;
        let previous = state.edits.get(id).cloned();
        let was_reviewed = state.reviewed.contains(id);
        let mut entry = TrailEntry {
            kind: "correct".to_string(),
            word_id: id.to_string(),
            index: word.index,
            original: word.text.clone(),
            previous: previous.clone(),
            current: text.to_string(),
            was_reviewed,
            run_id,
            digest,
            seq: 0,
        };
        state.edits.insert(id.to_string(), text.to_string());
        state.reviewed.insert(id.to_string());
        self.push_trail(key, &mut entry);
        if let Some(state) = self.states.get_mut(key) {
            state.current = None;
        }
        Some(entry)
    }

    fn push_trail(&mut self, key: &str, entry: &mut TrailEntry) {
        if let Some(state) = self.states.get_mut(key) {
            state.seq += 1;
            entry.seq = state.seq;
            state.trail.push(entry.clone());
            state.redo.clear();
        }
    }

    pub fn undo(&mut self, key: &str) -> Option<TrailEntry> {
        let state = self.states.get_mut(key)?;
        let entry = state.trail.pop()?;
        if let Some(previous) = entry.previous.clone() {
            state.edits.insert(entry.word_id.clone(), previous);
        } else {
            state.edits.remove(&entry.word_id);
        }
        if entry.was_reviewed {
            state.reviewed.insert(entry.word_id.clone());
        } else {
            state.reviewed.remove(&entry.word_id);
        }
        state.current = Some(entry.word_id.clone());
        state.redo.push(entry.clone());
        Some(entry)
    }

    pub fn redo(&mut self, key: &str) -> Option<TrailEntry> {
        let state = self.states.get_mut(key)?;
        let mut entry = state.redo.pop()?;
        if entry.kind == "correct" {
            state
                .edits
                .insert(entry.word_id.clone(), entry.current.clone());
        } else {
            state.edits.remove(&entry.word_id);
        }
        state.reviewed.insert(entry.word_id.clone());
        state.seq += 1;
        entry.seq = state.seq;
        state.trail.push(entry.clone());
        state.current = None;
        Some(entry)
    }

    fn corrections(&self, record: &Value, key: &str) -> Vec<Value> {
        let words = normalize_words(record);
        let state = match self.states.get(key) {
            Some(value) => value,
            None => return Vec::new(),
        };
        state
            .trail
            .iter()
            .filter(|entry| entry.kind == "correct")
            .map(|entry| {
                let page = words
                    .iter()
                    .find(|word| word.id == entry.word_id)
                    .and_then(|word| word.page);
                json!({
                    "word_id": entry.word_id,
                    "index": entry.index,
                    "page": page,
                    "original": entry.original,
                    "current": entry.current,
                    "seq": entry.seq
                })
            })
            .collect()
    }

    pub fn serialize(&mut self, record: &Value) -> Value {
        let key = self.state_for(record);
        let threshold = match self.states.get(&key) {
            Some(state) => state.threshold,
            None => 0.6,
        };
        let reviewed_text = self.reviewed_text(record);
        let corrections = self.corrections(record, &key);
        json!({
            "run_id": run_id_of(record),
            "digest": digest_of(record),
            "threshold": threshold,
            "engine_text": text_of(record),
            "reviewed_text": reviewed_text,
            "corrections": corrections
        })
    }

    fn word_location(word: &Word) -> String {
        match word.box_ {
            None => "No source area was recorded for this word.".to_string(),
            Some(box_) => format!(
                "Source area: left {}%, top {}%, width {}%, height {}%",
                (box_.x * 100.0).round() as i64,
                (box_.y * 100.0).round() as i64,
                (box_.width * 100.0).round() as i64,
                (box_.height * 100.0).round() as i64
            ),
        }
    }

    pub fn render(&mut self, record: &Value) -> String {
        let key = self.state_for(record);
        self.render_with_key(record, &key)
    }

    fn render_with_key(&self, record: &Value, key: &str) -> String {
        let words = normalize_words(record);
        if words.is_empty() {
            return String::new();
        }
        let state = match self.states.get(key) {
            Some(value) => value,
            None => return String::new(),
        };
        let pending = self.pending_words(&words, key);
        let unscored = self.unscored_words(&words, key);
        let current = self.current_word(&words, key);
        let progress = if !pending.is_empty() {
            format!("{} to review", pending.len())
        } else if !unscored.is_empty() {
            "These words have no engine score, so they are not ranked. Select one and check it against the source.".to_string()
        } else {
            "No uncertain words left in this run.".to_string()
        };
        let mut html = String::new();
        html.push_str("<section class=\"vision-word-review\" data-vision-word-review");
        html.push_str(&format!(
            " data-run-key=\"{}\" aria-labelledby=\"heading\">",
            run_key(record)
        ));
        html.push_str("<div class=\"vision-word-review-head\"><h4>Review uncertain words</h4>");
        html.push_str(&format!(
            "<p class=\"vision-word-review-progress\" role=\"status\" aria-live=\"polite\">{progress}</p></div>"
        ));
        html.push_str("<div class=\"vision-word-review-threshold\"></div>");
        if let Some(word) = current {
            let value = self.display_of(Some(word), key);
            let confidence = match word.confidence {
                Some(score) => format!("Engine score: {}%", (score * 100.0).round() as i64),
                None => "No score".to_string(),
            };
            html.push_str("<div class=\"vision-word-review-body\">");
            html.push_str(&format!(
                "<p>Word {} of {} · {confidence}</p>",
                word.index + 1,
                words.len()
            ));
            html.push_str(&format!(
                "<label>Current text<input data-vision-word-input data-word-id=\"{}\" value=\"{}\"></label>",
                word.id, value
            ));
            html.push_str(&format!(
                "<div><span>Original text</span><code>{}</code></div>",
                word.text
            ));
            html.push_str(&format!(
                "<p class=\"vision-word-review-location\">{}</p>",
                Self::word_location(word)
            ));
            html.push_str("<div class=\"vision-word-review-actions\"></div></div>");
        }
        if !unscored.is_empty() {
            html.push_str("<div class=\"vision-word-review-unscored\">");
            html.push_str("<h5>Words without a score</h5>");
            html.push_str("<p class=\"vision-word-review-note\">These words have no engine score, so they are not ranked. Select one and check it against the source.</p>");
            html.push_str("<ul>");
            for word in &unscored {
                html.push_str(&format!("<li><code>{}</code></li>", word.text));
            }
            html.push_str("</ul></div>");
        }
        if !state.trail.is_empty() {
            html.push_str("<div class=\"vision-word-review-trail\" role=\"group\">");
            html.push_str("<h5>Correction trail</h5><ul>");
            for entry in &state.trail {
                if entry.kind == "keep" {
                    html.push_str("<li>Keep original</li>");
                } else {
                    html.push_str(&format!(
                        "<li><code>{}</code> → <code>{}</code></li>",
                        entry.original, entry.current
                    ));
                }
            }
            html.push_str("</ul></div>");
        }
        html.push_str("</section>");
        html
    }

    pub fn focus_box(&mut self, record: &Value) -> FocusBox {
        let key = self.state_for(record);
        let words = normalize_words(record);
        let word = self.current_word(&words, &key);
        match word.and_then(|word| word.box_.map(|box_| (word, box_))) {
            None => FocusBox {
                hidden: true,
                left: String::new(),
                top: String::new(),
                width: String::new(),
                height: String::new(),
            },
            Some((_, box_)) => FocusBox {
                hidden: false,
                left: format!("{}%", box_.x * 100.0),
                top: format!("{}%", box_.y * 100.0),
                width: format!("{}%", box_.width * 100.0),
                height: format!("{}%", box_.height * 100.0),
            },
        }
    }

    pub fn render_analysis(&mut self, record: &Value) -> String {
        let key = self.state_for(record);
        let mut html = String::new();
        html.push_str("<div class=\"vision-outcome\">");
        let text = text_of(record);
        if !text.trim().is_empty() {
            html.push_str(&format!(
                "<section class=\"vision-text-review\"><textarea id=\"visionRecognizedText\">{text}</textarea></section>"
            ));
        }
        let review = self.render_with_key(record, &key);
        html.push_str(&review);
        html.push_str("<details class=\"vision-raw\"><summary>Server record</summary><pre></pre></details>");
        html.push_str("</div>");
        html
    }
}
