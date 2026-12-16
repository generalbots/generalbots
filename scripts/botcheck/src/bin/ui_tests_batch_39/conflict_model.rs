use super::support::occurrences;
use serde_json::{json, Value};

pub fn paragraph(id: &str, text: &str) -> String {
    format!("<p data-block-id=\"{id}\">{text}</p>")
}

pub fn heading(id: &str, text: &str) -> String {
    format!("<h2 data-block-id=\"{id}\">{text}</h2>")
}

pub fn table(id: &str, cells: &[[&str; 2]]) -> String {
    let rows: String = cells
        .iter()
        .map(|row| format!("<tr><td>{}</td><td>{}</td></tr>", row[0], row[1]))
        .collect();
    format!("<table data-block-id=\"{id}\"><tbody>{rows}</tbody></table>")
}

pub fn comment(id: &str, text: &str) -> String {
    format!("<div data-comment-id=\"{id}\" data-block-id=\"{id}\">{text}</div>")
}

pub fn fixture() -> String {
    [
        heading("h1", "Five editors"),
        paragraph("b0", "beginning"),
        paragraph("b1", "one"),
        paragraph("b2", "two"),
        paragraph("b3", "three"),
        paragraph("b4", "middle"),
        paragraph("b5", "five"),
        paragraph("b6", "six"),
        paragraph("b7", "end"),
        table("t1", &[["A", "B"], ["C", "D"]]),
        comment("c1", "review: keep this comment"),
    ]
    .join("")
}

pub fn count_occurrences(text: &str, needle: &str) -> usize {
    occurrences(text, needle)
}

#[derive(Clone, Debug, Default)]
pub struct ServerMetrics {
    pub accepted: usize,
    pub refused: usize,
    pub overwrites: usize,
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub user: String,
    pub previous_version: i64,
    pub new_version: i64,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct ServerState {
    pub id: String,
    pub title: String,
    pub version: i64,
    pub content: String,
    pub history: Vec<HistoryEntry>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub version: i64,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct SaveReply {
    pub status: u16,
    pub ok: bool,
    pub body: Value,
}

pub struct ConflictServer {
    pub state: ServerState,
    pub metrics: ServerMetrics,
}

impl ConflictServer {
    pub fn new(html: &str) -> Self {
        Self::with_id(html, "doc-3710-five")
    }

    pub fn with_id(html: &str, id: &str) -> Self {
        Self {
            state: ServerState {
                id: id.to_string(),
                title: "Five editors".to_string(),
                version: 1,
                content: html.to_string(),
                history: Vec::new(),
            },
            metrics: ServerMetrics::default(),
        }
    }

    pub fn read(&self) -> Value {
        json!({
            "id": self.state.id,
            "title": self.state.title,
            "version": self.state.version,
            "content": self.state.content,
        })
    }

    pub fn save(&mut self, user: &str, body: &str, expected_version: Option<i64>) -> SaveReply {
        if let Some(expected) = expected_version {
            if expected != self.state.version {
                self.metrics.refused += 1;
                return SaveReply {
                    status: 409,
                    ok: false,
                    body: json!({
                        "code": "stale_version",
                        "error": "stale base_version",
                        "current_version": self.state.version,
                        "current_content": self.state.content,
                    }),
                };
            }
        }
        let previous = self.state.version;
        self.state.version += 1;
        self.state.content = body.to_string();
        self.metrics.accepted += 1;
        if expected_version.is_none() {
            self.metrics.overwrites += 1;
        }
        self.state.history.push(HistoryEntry {
            user: user.to_string(),
            previous_version: previous,
            new_version: self.state.version,
            content: self.state.content.clone(),
        });
        SaveReply {
            status: 200,
            ok: true,
            body: json!({
                "id": self.state.id,
                "success": true,
                "previous_version": previous.to_string(),
                "new_version": self.state.version.to_string(),
                "fidelity": "html",
                "content": self.state.content,
            }),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            id: self.state.id.clone(),
            version: self.state.version,
            content: self.state.content.clone(),
        }
    }

    pub fn restore(&mut self, snap: &Snapshot) -> Value {
        self.state.id = snap.id.clone();
        self.state.version = if snap.version != 0 { snap.version } else { 1 };
        self.state.content = snap.content.clone();
        self.state.history.clear();
        self.read()
    }
}
