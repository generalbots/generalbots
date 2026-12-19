use super::support::{
    locale_catalog, read, regex, require, require_no_match, require_text, suite, translate,
    LOCALES,
};
use std::collections::BTreeMap;

const FALLBACK_TIME: &str = "Mon 9:00";

#[derive(Clone, Debug)]
struct Note {
    id: String,
    ts: i64,
    text: String,
    color: String,
    role: String,
    mine: bool,
}

impl Note {
    fn key(&self) -> String {
        if self.id.is_empty() {
            self.ts.to_string()
        } else {
            self.id.clone()
        }
    }
}

#[derive(Clone, Debug)]
struct Button {
    aria_label: String,
    title: String,
}

#[derive(Clone, Debug)]
struct Card {
    instance: u64,
    key: String,
    editor_value: String,
    share: Option<Button>,
    delete: Option<Button>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenedShare {
    title: String,
    resource_id: String,
}

struct NotesView {
    catalog: BTreeMap<String, String>,
    server_mode: bool,
    server_notes: Vec<Note>,
    local_notes: Vec<Note>,
    cards: Vec<Card>,
    pending_patch: Option<(String, String)>,
    next_instance: u64,
    opened: Vec<OpenedShare>,
    next_ts: i64,
}

fn fixture_notes() -> Vec<Note> {
    vec![
        Note {
            id: "n1".to_string(),
            ts: 1_700_000_000_000,
            text: String::new(),
            color: "#fef3c7".to_string(),
            role: "owner".to_string(),
            mine: true,
        },
        Note {
            id: "n2".to_string(),
            ts: 1_700_000_001_000,
            text: "Segundo cartão".to_string(),
            color: "#bfdbfe".to_string(),
            role: "owner".to_string(),
            mine: true,
        },
    ]
}

fn label_for(
    catalog: &BTreeMap<String, String>,
    kind: &str,
    title: &str,
) -> Result<String, String> {
    if kind == "share" {
        translate(
            catalog,
            "notes-share-note",
            "Share note: {title}",
            &[("title", title)],
        )
    } else {
        translate(
            catalog,
            "notes-delete-note",
            "Delete note: {title}",
            &[("title", title)],
        )
    }
}

fn title_from_text(text: &str) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return FALLBACK_TIME.to_string();
    }
    if normalized.chars().count() <= 30 {
        return normalized;
    }
    let preview: String = normalized.chars().take(30).collect();
    format!("{}…", preview.trim())
}

fn button_for(
    catalog: &BTreeMap<String, String>,
    kind: &str,
    text: &str,
) -> Result<Button, String> {
    let label = label_for(catalog, kind, &title_from_text(text))?;
    Ok(Button {
        aria_label: label.clone(),
        title: label,
    })
}

impl NotesView {
    fn new() -> Result<Self, String> {
        let catalog = locale_catalog("pt-BR", "apps.ftl")?;
        Ok(Self {
            catalog,
            server_mode: false,
            server_notes: Vec::new(),
            local_notes: Vec::new(),
            cards: Vec::new(),
            pending_patch: None,
            next_instance: 0,
            opened: Vec::new(),
            next_ts: 1_700_000_000_500,
        })
    }

    fn render(&mut self) -> Result<(), String> {
        let notes: Vec<Note> = if self.server_mode {
            self.server_notes.clone()
        } else {
            self.local_notes.clone()
        };
        self.cards.clear();
        for note in notes {
            self.next_instance += 1;
            let editable = if self.server_mode {
                note.role == "owner" || note.role == "editor" || note.mine
            } else {
                true
            };
            let share = if self.server_mode && note.mine {
                Some(button_for(&self.catalog, "share", &note.text)?)
            } else {
                None
            };
            let delete = if editable {
                Some(button_for(&self.catalog, "delete", &note.text)?)
            } else {
                None
            };
            self.cards.push(Card {
                instance: self.next_instance,
                key: note.key(),
                editor_value: note.text.clone(),
                share,
                delete,
            });
        }
        Ok(())
    }

    fn sync_online(&mut self) -> Result<(), String> {
        self.server_mode = true;
        self.server_notes = fixture_notes();
        self.pending_patch = None;
        self.render()
    }

    fn sync_offline(&mut self) -> Result<(), String> {
        self.server_mode = false;
        self.server_notes.clear();
        self.render()
    }

    fn add_local(&mut self, text: &str) -> Result<(), String> {
        let ts = self.next_ts;
        self.next_ts += 1;
        self.local_notes.insert(
            0,
            Note {
                id: String::new(),
                ts,
                text: text.to_string(),
                color: "#fef3c7".to_string(),
                role: "owner".to_string(),
                mine: true,
            },
        );
        self.render()
    }

    fn type_text(&mut self, card_index: usize, value: &str) -> Result<(), String> {
        let key = match self.cards.get(card_index) {
            Some(card) => card.key.clone(),
            None => return Err(format!("card {card_index} is missing")),
        };
        let share = button_for(&self.catalog, "share", value)?;
        let delete = button_for(&self.catalog, "delete", value)?;
        if let Some(card) = self.cards.get_mut(card_index) {
            card.editor_value = value.to_string();
            if card.share.is_some() {
                card.share = Some(share);
            }
            if card.delete.is_some() {
                card.delete = Some(delete);
            }
        }
        if self.server_mode {
            self.pending_patch = Some((key, value.to_string()));
        } else if let Some(note) = self
            .local_notes
            .iter_mut()
            .find(|note| note.key() == key)
        {
            note.text = value.to_string();
        }
        Ok(())
    }

    fn wait_700(&mut self) {
        if let Some((key, value)) = self.pending_patch.take() {
            if let Some(note) = self
                .server_notes
                .iter_mut()
                .find(|note| note.key() == key)
            {
                note.text = value;
            }
        }
    }

    fn click_share(&mut self, card_index: usize) -> Result<(), String> {
        let key = match self.cards.get(card_index) {
            Some(card) => card.key.clone(),
            None => return Err(format!("card {card_index} is missing")),
        };
        let note = match self.server_notes.iter().find(|note| note.key() == key) {
            Some(note) => note.clone(),
            None => return Err(format!("note {key} is missing")),
        };
        let title = label_for(&self.catalog, "share", &title_from_text(&note.text))?;
        self.opened.push(OpenedShare {
            title,
            resource_id: key,
        });
        Ok(())
    }
}

#[test]
fn issue_4136_notes_action_labels_offline() -> Result<(), String> {
    let render = suite("notes/modules/11_render.js")?;
    for needle in [
        "note-card",
        "textarea data-key=",
        "data-share-key",
        "data-del-key",
        "if (window.GBNotesActions) window.GBNotesActions.bind(board);",
    ] {
        require_text(&render, needle, "notes render action markup contract")?;
    }
    let actions = suite("notes/modules/12_actions.js")?;
    for needle in [
        "var PREVIEW = 30;",
        "\"notes-share-note\"",
        "\"notes-delete-note\"",
        "button.setAttribute(\"aria-label\", text);",
        "editor.addEventListener(\"input\"",
        "title: label(\"share\", describe(key)),",
        "resourceType: \"note\",",
        "resourceId: key,",
    ] {
        require_text(&actions, needle, "notes action label source contract")?;
    }

    let mut env = NotesView::new()?;
    env.sync_online()?;
    env.sync_online()?;
    require(
        env.cards.len() == 2,
        "the two fixture notes rendered as cards",
    )?;
    let empty_card = env.cards[0].clone();
    let second_card = env.cards[1].clone();
    let empty_share = match &empty_card.share {
        Some(button) => button,
        None => return Err("the empty note owns a Share action".to_string()),
    };
    let empty_delete = match &empty_card.delete {
        Some(button) => button,
        None => return Err("the empty note owns a Delete action".to_string()),
    };
    let time_label = format!("Compartilhar nota: {FALLBACK_TIME}");
    require(
        empty_share.aria_label == time_label,
        "an empty note names Share with the localized time fallback",
    )?;
    require(
        empty_delete.aria_label == format!("Excluir nota: {FALLBACK_TIME}"),
        "an empty note names Delete with the localized time fallback",
    )?;
    let colon_end = regex(r":\s*$")?;
    require(
        !colon_end.is_match(&empty_share.aria_label),
        "Share never ends with an empty name suffix",
    )?;
    require(
        !colon_end.is_match(&empty_delete.aria_label),
        "Delete never ends with an empty name suffix",
    )?;
    require(
        second_card
            .share
            .as_ref()
            .map_or(false, |button| button.aria_label == "Compartilhar nota: Segundo cartão"),
        "each card names its own note",
    )?;

    env.cards[0].editor_value = "  Plan the launch  ".to_string();
    env.type_text(0, "  Plan the launch  ")?;
    require(
        env.cards[0]
            .share
            .as_ref()
            .map_or(false, |button| button.aria_label == "Compartilhar nota: Plan the launch"),
        "typing recomputes the Share accessible name",
    )?;
    require(
        env.cards[0]
            .delete
            .as_ref()
            .map_or(false, |button| button.aria_label == "Excluir nota: Plan the launch"),
        "typing recomputes the Delete accessible name",
    )?;
    require(
        env.cards[0].instance == empty_card.instance,
        "typing never replaces the card or its editor",
    )?;
    require(
        env.cards[1]
            .share
            .as_ref()
            .map_or(false, |button| button.aria_label == "Compartilhar nota: Segundo cartão"),
        "typing in one card leaves the other card's name alone",
    )?;

    let long = "1234567890123456789012345678901234567890";
    env.type_text(0, long)?;
    require(
        env.cards[0]
            .share
            .as_ref()
            .map_or(false, |button| button.aria_label
                == format!("Compartilhar nota: {}…", &long[..30])),
        "a long title is truncated to a readable preview",
    )?;

    env.type_text(0, "Plan the launch")?;
    env.wait_700();
    env.click_share(0)?;
    require(
        env.opened.len() == 1,
        "the Share action opened the collaboration dialog",
    )?;
    require(
        env.opened[0].title == "Compartilhar nota: Plan the launch",
        "the dialog title names the note as it reads now",
    )?;
    require(
        env.opened[0].resource_id == "n1",
        "the dialog still targets the open note",
    )?;

    let mut local = NotesView::new()?;
    local.sync_offline()?;
    local.add_local("rascunho")?;
    let local_card = match local.cards.first() {
        Some(card) => card.clone(),
        None => return Err("the local note rendered as a card".to_string()),
    };
    require(
        local_card.share.is_none(),
        "a local-only board has no Share action",
    )?;
    require(
        local_card
            .delete
            .as_ref()
            .map_or(false, |button| button.aria_label == "Excluir nota: rascunho"),
        "a local note names its Delete action",
    )?;
    local.type_text(0, "Rascunho novo")?;
    require(
        local.cards[0]
            .delete
            .as_ref()
            .map_or(false, |button| button.aria_label == "Excluir nota: Rascunho novo"),
        "typing updates Delete in local-storage mode too",
    )?;
    require(
        local.cards[0].instance == local_card.instance,
        "the local editor survives typing",
    )?;

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"))?;
        let lines: Vec<&str> = catalog.split('\n').collect();
        for key in ["notes-share-note", "notes-delete-note"] {
            let prefix = format!("{key} =");
            let line = lines
                .iter()
                .find(|entry| entry.starts_with(&prefix))
                .copied();
            let line = match line {
                Some(value) => value,
                None => return Err(format!("{locale} is missing {key}")),
            };
            let title_at = line.find("{title}");
            require(
                matches!(title_at, Some(index) if index > 0),
                &format!("{locale} {key} must accept the title preview"),
            )?;
            require(
                line.contains(": {title}") || line.contains("：{title}"),
                &format!("{locale} {key} must keep a separator before the title"),
            )?;
        }
    }
    require_no_match("Compartilhar nota: Plan the launch", r":\s*$", "label suffix")?;
    Ok(())
}
