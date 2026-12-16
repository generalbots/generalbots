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

#[test]
fn docs_five_editors_merge_and_recover() {
    let fixture = fixture();
    let mut guard = Guard::new();

    // 1. Merge primitives.
    {
        let local = fixture
            .replacen("beginning", "beginning-A", 1)
            .replacen("middle", "middle-D", 1);
        let remote = fixture
            .replacen("middle", "middle-B", 1)
            .replacen("<td>D</td>", "<td>D2</td>", 1);
        let merged = guard.merge(DOC_ID, &fixture, &local, &remote);
        assert!(
            merged.html.contains("beginning-A") && merged.html.contains("D2"),
            "independent beginning and table edits survive one merge"
        );
        assert!(
            merged.html.contains("middle-D") && merged.html.contains("middle-B"),
            "an overlapping paragraph keeps both revisions"
        );
        assert_eq!(merged.conflicts.len(), 1, "the overlap is one conflict");
        assert_eq!(merged.conflicts[0].kind, "overlap");
        assert!(merged.conflicts[0].base.contains("middle"));
        assert_eq!(occurrences(&merged.html, "middle-D"), 1);
        assert_eq!(occurrences(&merged.html, "middle-B"), 1);
        let conflict_id = merged.conflicts[0].id.clone();
        let resolved = guard
            .resolve(DOC_ID, &conflict_id, "remote")
            .unwrap_or_default();
        assert!(resolved.contains("middle-B") && !resolved.contains("middle-D"));
    }

    // 2. Negative control: unconditional autosave overwrites an editor.
    {
        let mut server = Server::create(&fixture, None);
        server.save(&fixture.replacen("beginning", "beginning-A", 1), None);
        server.save(&fixture.replacen("end", "end-B", 1), None);
        assert!(!server.state.content.contains("beginning-A"));
        assert!(server.state.content.contains("end-B"));
        assert_eq!(server.metrics.overwrites, 2);
    }

    // 2b. The shipped sender retries the 409 and merges the refused body.
    {
        let mut guard = Guard::new();
        let mut server = Server::create(&fixture, None);
        let mut alice = create_client(&server, "alice", &fixture);
        alice.edit("beginning", "beginning-A");
        assert!(alice.save(&mut guard, &mut server));
        let mut entry = Entry {
            base_version: Some(1),
            base_content: fixture.clone(),
        };
        let local = fixture.replacen("middle", "middle-sender", 1);
        let result = docs_send_save(
            &server.state.id,
            &mut entry,
            &local,
            &mut guard,
            &mut server,
        );
        assert!(result.saved_success, "the shipped sender accepts recovered save");
        assert!(result.body.contains("beginning-A"));
        assert!(result.body.contains("middle-sender"));
        assert_eq!(entry.base_version, Some(server.state.version - 1));
        assert!(entry.base_content.contains("beginning-A"));
    }

    // 3. Five editors against a conditional server.
    let mut guard = Guard::new();
    let mut server = Server::create(&fixture, None);
    let identities = [
        "alice-3710", "bob-3710", "carol-3710", "dave-3710", "erin-3710",
    ];
    let mut clients: Vec<Client> = identities
        .iter()
        .map(|id| create_client(&server, id, &fixture))
        .collect();

    clients[0].edit("beginning", "beginning-A");
    assert!(clients[0].save(&mut guard, &mut server));
    assert_eq!(server.state.version, 2);
    assert_eq!(occurrences(&server.state.content, "beginning-A"), 1);

    clients[1].edit("middle", "middle-B");
    guard.mark_remote(&server.state.id);
    assert!(clients[1].save(&mut guard, &mut server));
    assert_eq!(server.state.version, 3);
    assert!(
        clients[1].retries >= 1 || clients[1].merged >= 1,
        "Bob's stale base is reconciled onto Alice's revision"
    );
    assert_eq!(occurrences(&server.state.content, "beginning-A"), 1);

    clients[2].edit("end", "end-C");
    assert!(clients[2].save(&mut guard, &mut server));
    assert_eq!(server.state.version, 4);
    assert_eq!(occurrences(&server.state.content, "end-C"), 1);

    clients[3].edit("middle", "middle-D");
    clients[3].html = clients[3]
        .html
        .replacen("<td>D</td>", "<td>D2</td>", 1);
    assert!(clients[3].save(&mut guard, &mut server));
    assert_eq!(occurrences(&server.state.content, "middle-B"), 1);
    assert_eq!(occurrences(&server.state.content, "middle-D"), 1);
    assert_eq!(occurrences(&server.state.content, "<td>D2</td>"), 1);
    assert!(!guard.pending(&server.state.id).is_empty());

    // 4. Erin edits offline; reconnect rebases without dropping the others.
    clients[4].edit("five", "five-E");
    clients[4].html = clients[4]
        .html
        .replacen("<td>A</td>", "<td>A-E</td>", 1);
    assert_eq!(clients[4].saves, 0);
    assert!(clients[4].reconnect(&mut guard, &mut server));
    assert!(server.state.version >= 6);
    assert_eq!(occurrences(&server.state.content, "five-E"), 1);
    assert_eq!(occurrences(&server.state.content, "<td>A-E</td>"), 1);
    assert_eq!(
        occurrences(&server.state.content, "review: keep this comment"),
        1
    );

    // 5. One-character edit measured on the current wire shape.
    clients[0].edit("beginning-A", "beginning-AA");
    assert!(clients[0].save(&mut guard, &mut server));

    // 6. Recovery choices.
    {
        let pending = guard.pending(&server.state.id);
        assert!(!pending.is_empty(), "an unresolved overlap is available");
        let conflict = &pending[0];
        let both = guard
            .resolve(&server.state.id, &conflict.id, "both")
            .unwrap_or_default();
        let local = guard
            .resolve(&server.state.id, &conflict.id, "local")
            .unwrap_or_default();
        assert!(both.contains("middle-B") && both.contains("middle-D"));
        assert!(local.contains("middle-D") && !local.contains("middle-B"));
    }

    // 7. Every accepted edit appears once.
    {
        let final_content = &server.state.content;
        let expected = [
            "beginning-AA",
            "middle-B",
            "middle-D",
            "end-C",
            "five-E",
            "<td>A-E</td>",
            "<td>B</td>",
            "<td>C</td>",
            "<td>D2</td>",
            "one",
            "two",
            "three",
            "six",
            "review: keep this comment",
        ];
        for text in expected {
            assert_eq!(
                occurrences(final_content, text),
                1,
                "final document contains exactly one {text}"
            );
        }
        assert_eq!(occurrences(final_content, "data-gb-conflict=\"both\""), 1);
    }

    // 8. Restart from the confirmed checkpoint.
    {
        assert!(server.metrics.accepted >= 6 && server.metrics.refused >= 3);
        let checkpoint = server.snapshot();
        let mut restarted = Server::create("", Some(checkpoint.id.as_str()));
        restarted.restore(&checkpoint);
        for client in &mut clients {
            client.reload(&restarted);
        }
        assert_eq!(restarted.state.version, checkpoint.version);
        assert_eq!(restarted.state.content, checkpoint.content);
        for client in &clients {
            assert_eq!(client.html, checkpoint.content);
        }
        assert_eq!(restarted.read().version, server.read().version);
    }
}

#[test]
fn docs_five_editors_shipped_wiring_and_server_gap() {
    let save = read("botui/ui/suite/docs/modules/02_save.js");
    let sender = read("botui/ui/suite/docs/modules/02a_save_conflict.js");
    let boot = read("botui/ui/suite/docs/modules/00_boot.js");
    let html = read("botui/ui/suite/docs/docs.html");
    let guard = read("botui/ui/suite/docs/docs-conflict-guard.js");
    require_text(&sender, "docsSendSave", "save sender");
    require_text(&sender, "expected_version", "save sender version");
    require_text(&sender, "DocsConflictGuard", "save sender guard");
    require_text(&save, "docs-save-version-warning", "save version warning");
    require_text(&boot, "DocsConflictGuard", "boot establishes base");
    let merge_at = html.find("docs-conflict-merge.js").unwrap_or(usize::MAX);
    let guard_at = html.find("docs-conflict-guard.js").unwrap_or(usize::MAX);
    let sender_at = html.find("02a_save_conflict.js").unwrap_or(usize::MAX);
    let save_at = html.find("modules/02_save.js").unwrap_or(usize::MAX);
    assert!(
        merge_at != usize::MAX
            && guard_at != usize::MAX
            && sender_at != usize::MAX
            && save_at != usize::MAX,
        "docs script order missing"
    );
    assert!(
        merge_at < guard_at && guard_at < sender_at && sender_at < save_at,
        "merge engine, guard and conflict sender load before save module"
    );
    require_text(&guard, "DocsConflictMerge", "guard uses merge engine");

    let rust = read("botserver/crates/botdocs/src/types_core.rs");
    let start = rust.find("pub struct DocsSaveRequest").unwrap_or(0);
    let end = rust[start..].find("\n}").map(|at| start + at).unwrap_or(start);
    let request = &rust[start..end];
    let conditional = request.contains("base_version")
        || request.contains("expected_version")
        || request.contains("If-Match");
    assert!(conditional, "DocsSaveRequest carries a version precondition");
    require_match(request, r"expected_version", "conditional save request");
}
