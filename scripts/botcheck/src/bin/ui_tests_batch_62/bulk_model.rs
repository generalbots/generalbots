use super::support::fill_tokens;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub enum Provider {
    None,
    Dict(BTreeMap<String, String>),
}

impl Provider {
    pub fn catalog(entries: &[(&str, &str)]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in entries {
            map.insert((*key).to_string(), (*value).to_string());
        }
        Provider::Dict(map)
    }

    pub fn translate(&self, key: &str, fallback: &str, params: &[(&str, &str)]) -> String {
        let template = match self {
            Provider::None => fallback.to_string(),
            Provider::Dict(dictionary) => match dictionary.get(key) {
                Some(text) => text.clone(),
                None => fallback.to_string(),
            },
        };
        fill_tokens(&template, params)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SlideSpec {
    pub index: &'static str,
    pub key: Option<&'static str>,
    pub title: Option<&'static str>,
    pub image: bool,
    pub local: bool,
}

impl SlideSpec {
    pub fn index(index: &'static str) -> Self {
        Self {
            index,
            key: None,
            title: None,
            image: false,
            local: false,
        }
    }

    pub fn with_key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }

    pub fn with_title(mut self, title: &'static str) -> Self {
        self.title = Some(title);
        self
    }

    pub fn with_image(mut self) -> Self {
        self.image = true;
        self
    }

    pub fn local(mut self) -> Self {
        self.local = true;
        self
    }
}

#[derive(Clone, Debug)]
struct Thumb {
    index_attr: String,
    thumb_key: Option<String>,
    title: Option<String>,
    image: bool,
    local: bool,
    attached: bool,
}

#[derive(Clone, Debug)]
pub struct BulkRow {
    pub key: String,
    pub label: String,
    pub checked: bool,
}

#[derive(Clone, Debug)]
struct Entry {
    index: i64,
    key: String,
    thumb_idx: usize,
    title: String,
}

enum UndoAction {
    Move {
        before: Vec<usize>,
        selected_keys: Vec<String>,
    },
    Restore {
        order: Vec<usize>,
        selected_keys: Vec<String>,
    },
}

pub struct BulkWorld {
    pub provider: Provider,
    thumbs: Vec<Thumb>,
    rail_order: Vec<usize>,
    pub rows: Vec<BulkRow>,
    pub status: String,
    pub confirm_detail: Option<Vec<String>>,
    confirm_auto_apply: bool,
    pub empty_note: Option<String>,
    undo_stack: Vec<UndoAction>,
    pub a11y_summary: Option<String>,
}

fn short_title(title: &str) -> String {
    let chars = title.chars().collect::<Vec<_>>();
    if chars.len() > 60 {
        let prefix = chars[..57].iter().collect::<String>();
        format!("{}…", prefix.trim_end())
    } else {
        title.to_string()
    }
}

impl BulkWorld {
    pub fn new(provider: Provider) -> Self {
        Self {
            provider,
            thumbs: Vec::new(),
            rail_order: Vec::new(),
            rows: Vec::new(),
            status: String::new(),
            confirm_detail: None,
            confirm_auto_apply: false,
            empty_note: None,
            undo_stack: Vec::new(),
            a11y_summary: None,
        }
    }

    pub fn with_deck(provider: Provider, specs: &[SlideSpec]) -> Self {
        let mut world = Self::new(provider);
        world.deck(specs);
        world
    }

    pub fn deck(&mut self, specs: &[SlideSpec]) {
        self.thumbs.clear();
        self.rail_order.clear();
        for (index, spec) in specs.iter().enumerate() {
            let thumb = Thumb {
                index_attr: spec.index.to_string(),
                thumb_key: spec.key.map(str::to_string),
                title: spec.title.map(str::to_string),
                image: spec.image,
                local: spec.local,
                attached: true,
            };
            self.thumbs.push(thumb);
            self.rail_order.push(index);
        }
    }

    pub fn thumb_attached(&self, index: usize) -> bool {
        match self.thumbs.get(index) {
            Some(thumb) => thumb.attached,
            None => false,
        }
    }

    pub fn thumb_titles(&self) -> Vec<String> {
        self.thumbs
            .iter()
            .map(|thumb| match &thumb.title {
                Some(title) => title.trim().to_string(),
                None => String::new(),
            })
            .collect()
    }

    pub fn order_keys(&self) -> String {
        self.rail_order
            .iter()
            .filter_map(|index| self.thumbs.get(*index))
            .map(|thumb| match &thumb.thumb_key {
                Some(key) => key.clone(),
                None => thumb.index_attr.clone(),
            })
            .collect::<Vec<_>>()
            .join("")
    }

    fn row_key(thumb: &Thumb) -> String {
        match &thumb.thumb_key {
            Some(key) if !key.is_empty() => key.clone(),
            _ => thumb.index_attr.clone(),
        }
    }

    fn entries(&self) -> Vec<Entry> {
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        for (position, thumb_index) in self.rail_order.iter().enumerate() {
            let Some(thumb) = self.thumbs.get(*thumb_index) else {
                continue;
            };
            if thumb.local || thumb.index_attr.starts_with("local-") {
                continue;
            }
            let key = Self::row_key(thumb);
            if !seen.insert(key.clone()) {
                continue;
            }
            let index = match thumb.index_attr.parse::<i64>() {
                Ok(value) => value,
                Err(_) => position as i64,
            };
            let title = thumb
                .title
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            entries.push(Entry {
                index,
                key,
                thumb_idx: *thumb_index,
                title,
            });
        }
        entries
    }

    fn label_for(&self, entry: &Entry) -> String {
        let number = (entry.index + 1).to_string();
        if entry.title.is_empty() {
            self.provider.translate(
                "slides-outline-untitled",
                "Slide {n}",
                &[("n", number.as_str())],
            )
        } else {
            let title = short_title(&entry.title);
            self.provider.translate(
                "slides-outline-titled",
                "Slide {n} — {title}",
                &[("n", number.as_str()), ("title", title.as_str())],
            )
        }
    }

    fn render_rows(&mut self) {
        if self.rail_order.is_empty() && self.thumbs.is_empty() {
            self.rows.clear();
        }
        let entries = self.entries();
        self.rows = entries
            .iter()
            .map(|entry| BulkRow {
                key: entry.key.clone(),
                label: self.label_for(entry),
                checked: false,
            })
            .collect();
        self.empty_note = if self.rows.is_empty() {
            Some(self.provider.translate(
                "slides-outline-bulk-empty",
                "No slides loaded",
                &[],
            ))
        } else {
            None
        };
    }

    pub fn bulk_open(&mut self) {
        self.render_rows();
    }

    pub fn labels(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.label.clone()).collect()
    }

    pub fn checkbox_names(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.label.clone()).collect()
    }

    pub fn checked_keys(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| row.key.clone())
            .collect()
    }

    pub fn row_matches_label(&self, label: &str) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.label == label)
            .map(|(index, _)| index)
            .collect()
    }

    pub fn check_label(&mut self, label: &str) -> bool {
        let matches = self.row_matches_label(label);
        if matches.len() != 1 {
            return false;
        }
        self.rows[matches[0]].checked = true;
        true
    }

    pub fn stub_confirm(&mut self, apply: bool) {
        self.confirm_auto_apply = apply;
        self.confirm_detail = None;
    }

    fn selected_entries(&self) -> Vec<Entry> {
        let checked = self
            .rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| row.key.clone())
            .collect::<BTreeSet<_>>();
        if checked.is_empty() {
            return Vec::new();
        }
        self.entries()
            .into_iter()
            .filter(|entry| checked.contains(&entry.key))
            .collect()
    }

    fn reselect_keys(&mut self, keys: &[String]) {
        let wanted = keys.iter().cloned().collect::<BTreeSet<_>>();
        for row in &mut self.rows {
            if wanted.contains(&row.key) {
                row.checked = true;
            }
        }
    }

    fn selected_labels(&self, entries: &[Entry]) -> Vec<String> {
        entries.iter().map(|entry| self.label_for(entry)).collect()
    }

    pub fn press(&mut self, key: &str) {
        match key {
            "slides-outline-bulk-move-up" => self.move_selection(-1),
            "slides-outline-bulk-move-down" => self.move_selection(1),
            "slides-outline-bulk-delete" => self.confirm_delete(),
            "slides-outline-bulk-hide" => self.confirm_hide(),
            _ => {}
        }
    }

    fn confirm_action(&mut self, kind: &str) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-none",
                "Select at least one slide first",
                &[],
            );
            return;
        }
        let detail = self.selected_labels(&entries);
        self.confirm_detail = Some(detail);
        if !self.confirm_auto_apply {
            return;
        }
        let keys = entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect::<Vec<_>>();
        match kind {
            "delete" => self.apply_delete(&entries, &keys),
            "hide" => self.apply_hide(&entries),
            _ => {}
        }
    }

    fn confirm_delete(&mut self) {
        self.confirm_action("delete");
    }

    fn confirm_hide(&mut self) {
        self.confirm_action("hide");
    }

    fn apply_delete(&mut self, entries: &[Entry], keys: &[String]) {
        let before = self.rail_order.clone();
        for entry in entries {
            if let Some(thumb) = self.thumbs.get_mut(entry.thumb_idx) {
                thumb.attached = false;
            }
            self.rail_order.retain(|idx| *idx != entry.thumb_idx);
        }
        self.undo_stack.push(UndoAction::Restore {
            order: before,
            selected_keys: keys.to_vec(),
        });
        self.status = self.provider.translate(
            "slides-outline-bulk-deleted",
            "Slides removed locally",
            &[],
        );
        self.render_rows();
    }

    fn apply_hide(&mut self, entries: &[Entry]) {
        let before = self.rail_order.clone();
        let keys = entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect::<Vec<_>>();
        self.undo_stack.push(UndoAction::Restore {
            order: before,
            selected_keys: keys,
        });
        self.status = self.provider.translate(
            "slides-outline-bulk-hidden",
            "Slides hidden locally",
            &[],
        );
    }

    fn reordered(nodes: &[usize], moving: &[usize], direction: i64) -> Vec<usize> {
        let mut next = nodes.to_vec();
        if direction > 0 {
            if next.len() >= 2 {
                for index in (0..next.len() - 1).rev() {
                    if moving.contains(&next[index]) && !moving.contains(&next[index + 1]) {
                        next.swap(index, index + 1);
                    }
                }
            }
        } else {
            for index in 1..next.len() {
                if moving.contains(&next[index]) && !moving.contains(&next[index - 1]) {
                    next.swap(index - 1, index);
                }
            }
        }
        next
    }

    fn move_selection(&mut self, direction: i64) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-none",
                "Select at least one slide first",
                &[],
            );
            return;
        }
        let nodes = self.rail_order.clone();
        if nodes.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-empty",
                "No slides loaded",
                &[],
            );
            return;
        }
        let mut moving = Vec::new();
        for entry in &entries {
            if nodes.contains(&entry.thumb_idx) && !moving.contains(&entry.thumb_idx) {
                moving.push(entry.thumb_idx);
            }
        }
        if moving.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-empty",
                "No slides loaded",
                &[],
            );
            return;
        }
        let before = nodes.clone();
        let after = Self::reordered(&nodes, &moving, direction);
        if before == after {
            self.status = self.provider.translate(
                "slides-outline-fr-no-changes",
                "Nothing changed",
                &[],
            );
            return;
        }
        self.rail_order = after.clone();
        let keys = entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect::<Vec<_>>();
        self.render_rows();
        self.reselect_keys(&keys);
        self.undo_stack.push(UndoAction::Move {
            before,
            selected_keys: keys,
        });
        let positions = after
            .iter()
            .enumerate()
            .filter(|(_, node)| moving.contains(node))
            .map(|(index, _)| (index + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        self.status = self.provider.translate(
            "slides-outline-bulk-moved-positions",
            "Moved to positions {positions}",
            &[("positions", positions.as_str())],
        );
    }

    pub fn undo(&mut self) {
        let Some(action) = self.undo_stack.pop() else {
            return;
        };
        match action {
            UndoAction::Move {
                before,
                selected_keys,
            } => {
                self.rail_order = before;
                self.render_rows();
                self.reselect_keys(&selected_keys);
            }
            UndoAction::Restore {
                order,
                selected_keys,
            } => {
                self.rail_order = order;
                for (index, thumb) in self.thumbs.iter_mut().enumerate() {
                    thumb.attached = self.rail_order.contains(&index);
                }
                self.render_rows();
                self.reselect_keys(&selected_keys);
            }
        }
    }

    pub fn set_provider(&mut self, provider: Provider) {
        self.provider = provider;
    }

    pub fn emit_locale_changed(&mut self) {
        let keys = self.checked_keys();
        self.render_rows();
        self.reselect_keys(&keys);
    }

    pub fn a11y_open(&mut self) {
        let missing = self
            .rail_order
            .iter()
            .filter(|index| match self.thumbs.get(**index) {
                Some(thumb) => thumb.image,
                None => false,
            })
            .count();
        let count = missing.to_string();
        let summary = self.provider.translate(
            "slides-outline-a11y-summary",
            "{n} item(s) need a text alternative",
            &[("n", count.as_str())],
        );
        let review = self.provider.translate(
            "slides-outline-a11y-status",
            "{n} item(s) need review",
            &[("n", count.as_str())],
        );
        self.a11y_summary = Some(summary);
        self.status = review;
    }
}
