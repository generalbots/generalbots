use super::conflict_guard::{Doc, Entry, Guard, Refusal, MAX_RETRIES};
use super::support::{occurrences, read, require_match, require_text};

const DOC_ID: &str = "doc-3710-five";

fn fixture() -> String {
    [
        r#"<h2 data-block-id="h1">Five editors</h2>"#,
        r#"<p data-block-id="b0">beginning</p>"#,
        r#"<p data-block-id="b1">one</p>"#,
        r#"<p data-block-id="b2">two</p>"#,
        r#"<p data-block-id="b3">three</p>"#,
        r#"<p data-block-id="b4">middle</p>"#,
        r#"<p data-block-id="b5">five</p>"#,
        r#"<p data-block-id="b6">six</p>"#,
        r#"<p data-block-id="b7">end</p>"#,
        r#"<table data-block-id="t1"><tbody><tr><td>A</td><td>B</td></tr><tr><td>C</td><td>D</td></tr></tbody></table>"#,
        r#"<div data-comment-id="c1" data-block-id="c1">review: keep this comment</div>"#,
    ]
    .concat()
}

#[derive(Clone, Debug, Default)]
struct ServerState {
    id: String,
    version: u64,
    content: String,
}

#[derive(Clone, Debug, Default)]
struct Metrics {
    accepted: usize,
    refused: usize,
    overwrites: usize,
}

#[derive(Clone, Debug, Default)]
struct SaveBody {
    success: bool,
    new_version: Option<String>,
    current_version: Option<u64>,
    current_content: Option<String>,
}

#[derive(Clone, Debug)]
struct Reply {
    status: u16,
    ok: bool,
    body: SaveBody,
}

struct Server {
    state: ServerState,
    metrics: Metrics,
}

impl Server {
    fn create(html: &str, id: Option<&str>) -> Self {
        Self {
            state: ServerState {
                id: id.unwrap_or(DOC_ID).to_string(),
                version: 1,
                content: html.to_string(),
            },
            metrics: Metrics::default(),
        }
    }

    fn read(&self) -> Doc {
        Doc {
            version: self.state.version,
            content: self.state.content.clone(),
        }
    }

    fn save(&mut self, body_html: &str, expected_version: Option<u64>) -> Reply {
        if let Some(expected) = expected_version {
            if expected != self.state.version {
                self.metrics.refused += 1;
                return Reply {
                    status: 409,
                    ok: false,
                    body: SaveBody {
                        success: false,
                        current_version: Some(self.state.version),
                        current_content: Some(self.state.content.clone()),
                        ..SaveBody::default()
                    },
                };
            }
        }
        self.state.version += 1;
        self.state.content = body_html.to_string();
        self.metrics.accepted += 1;
        if expected_version.is_none() {
            self.metrics.overwrites += 1;
        }
        Reply {
            status: 200,
            ok: true,
            body: SaveBody {
                success: true,
                new_version: Some(self.state.version.to_string()),
                ..SaveBody::default()
            },
        }
    }

    fn snapshot(&self) -> ServerState {
        self.state.clone()
    }

    fn restore(&mut self, snap: &ServerState) {
        self.state = snap.clone();
    }
}

fn refusal_from_reply(reply: &Reply) -> Refusal {
    Refusal {
        current_version: reply.body.current_version,
        current_content: reply.body.current_content.clone(),
    }
}

struct Client {
    id: String,
    html: String,
    entry: Entry,
    saves: usize,
    retries: usize,
    merged: usize,
}

fn create_client(server: &Server, id: &str, html: &str) -> Client {
    Client {
        id: id.to_string(),
        html: html.to_string(),
        entry: Entry {
            base_version: Some(server.state.version),
            base_content: html.to_string(),
        },
        saves: 0,
        retries: 0,
        merged: 0,
    }
}

impl Client {
    fn edit(&mut self, from: &str, to: &str) {
        assert!(
            self.html.contains(from),
            "{} cannot find {from}",
            self.id
        );
        self.html = self.html.replacen(from, to, 1);
    }

    fn save(&mut self, guard: &mut Guard, server: &mut Server) -> bool {
        let doc = server.read();
        let local = self.html.clone();
        let prepared = guard.reconcile(&server.state.id, &mut self.entry, &local, Some(doc));
        if prepared.merged {
            self.merged += 1;
        }
        send(self, guard, server, 0, prepared.body, prepared.expected_version)
    }

    fn reconnect(&mut self, guard: &mut Guard, server: &mut Server) -> bool {
        guard.mark_remote(&server.state.id);
        self.save(guard, server)
    }

    fn reload(&mut self, server: &Server) {
        let doc = server.read();
        self.html = doc.content.clone();
        self.entry = Entry {
            base_version: Some(doc.version),
            base_content: doc.content,
        };
    }
}

fn send(
    client: &mut Client,
    guard: &mut Guard,
    server: &mut Server,
    attempt: usize,
    body: String,
    expected_version: Option<u64>,
) -> bool {
    let reply = server.save(&body, expected_version);
    if reply.status == 409 && attempt < MAX_RETRIES {
        client.retries += 1;
        let refusal = refusal_from_reply(&reply);
        let loaded = Some(server.read());
        let recovered =
            guard.recover(&server.state.id, &mut client.entry, &body, &refusal, loaded);
        return send(
            client,
            guard,
            server,
            attempt + 1,
            recovered.body,
            recovered.expected_version,
        );
    }
    if reply.status != 200 {
        return false;
    }
    let new_version = reply
        .body
        .new_version
        .as_deref()
        .and_then(|text| text.parse::<u64>().ok());
    guard.accept(&server.state.id, &mut client.entry, new_version, &body);
    client.html = body;
    client.saves += 1;
    true
}

struct SenderResult {
    saved_success: bool,
    body: String,
}

fn docs_send_save(
    doc_id: &str,
    entry: &mut Entry,
    local_body: &str,
    guard: &mut Guard,
    server: &mut Server,
) -> SenderResult {
    let doc = server.read();
    let prepared = guard.reconcile(doc_id, entry, local_body, Some(doc));
    let mut body = prepared.body;
    let mut expected = prepared.expected_version;
    let mut attempt = 0usize;
    loop {
        let reply = server.save(&body, expected);
        if reply.status == 409 {
            if attempt >= MAX_RETRIES {
                return SenderResult {
                    saved_success: false,
                    body,
                };
            }
            let refusal = refusal_from_reply(&reply);
            let loaded = Some(server.read());
            let recovered = guard.recover(doc_id, entry, local_body, &refusal, loaded);
            body = recovered.body;
            expected = recovered.expected_version;
            attempt += 1;
            continue;
        }
        if !reply.ok {
            return SenderResult {
                saved_success: false,
                body,
            };
        }
        return SenderResult {
            saved_success: reply.body.success,
            body,
        };
    }
}

#[path = "docs_five_editors_conflict/part2.rs"]
mod part2;
