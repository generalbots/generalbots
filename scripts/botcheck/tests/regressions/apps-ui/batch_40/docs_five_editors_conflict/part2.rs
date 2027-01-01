use super::*;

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
        let state_id = server.state.id.clone();
        let result = docs_send_save(
            &state_id,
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

fn page_setup_marker(style: &str) -> String {
    format!(
        "<div class=\"docs-page-setup\" contenteditable=\"false\" aria-hidden=\"true\" data-page-size=\"a4\" data-page-orient=\"portrait\" data-page-margin=\"96\" style=\"{}\"></div>",
        style
    )
}

#[test]
fn docs_different_paragraphs_merge_across_page_setup_marker_shapes() {
    let marker = page_setup_marker("display:none");
    let dom_marker = page_setup_marker("display: none;");
    let base = "<p>UAT3060 paragraph 1</p><p>ALPHA BETA GAMMA baseline</p><p>Tail</p>";
    let local = format!(
        "{marker}<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline</p><p>Tail</p>"
    );
    let remote = format!(
        "{marker}<p>UAT3060 paragraph 1</p><p>ALPHA BETA GAMMA baseline XYZ</p><p>Tail</p>"
    );
    let mut guard = Guard::new();
    let merged = guard.merge(DOC_ID, base, &local, &remote);
    assert!(merged.conflicts.is_empty(), "distinct paragraphs must not conflict");
    assert_eq!(occurrences(&merged.html, "data-gb-conflict=\"both\""), 0);
    assert_eq!(occurrences(&merged.html, "docs-page-setup"), 1, "one canonical marker");
    assert_eq!(occurrences(&merged.html, "paragraph 1 OWNER1"), 1);
    assert_eq!(occurrences(&merged.html, "baseline XYZ"), 1);
    let first = merged.html.find("paragraph 1 OWNER1").unwrap_or(usize::MAX);
    let second = merged.html.find("baseline XYZ").unwrap_or(usize::MAX);
    assert!(first < second, "document order is preserved");

    // Live sync can give one client both edits while the server body only has
    // the first; the second client's save must converge without duplication.
    let live_local = format!(
        "{dom_marker}<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline XYZ</p><p>Tail</p>"
    );
    let server_remote = format!(
        "{marker}<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline</p><p>Tail</p>"
    );
    let mut guard = Guard::new();
    let merged = guard.merge(
        &format!("{dom_marker}{base}"),
        &live_local,
        &server_remote,
    );
    assert!(merged.conflicts.is_empty(), "live-synced distinct edits stay clean");
    assert_eq!(occurrences(&merged.html, "paragraph 1 OWNER1"), 1);
    assert_eq!(occurrences(&merged.html, "baseline XYZ"), 1);
    assert_eq!(occurrences(&merged.html, "docs-page-setup"), 1);
    assert_eq!(occurrences(&merged.html, "data-gb-conflict=\"both\""), 0);
}

#[test]
fn docs_same_paragraph_conflict_stays_explicit_with_page_setup() {
    let marker = page_setup_marker("display:none");
    let base = "<p>First</p><p>Second</p>";
    let local = format!("{marker}<p>First local</p><p>Second</p>");
    let remote = format!("{marker}<p>First remote</p><p>Second</p>");
    let mut guard = Guard::new();
    let merged = guard.merge(DOC_ID, base, &local, &remote);
    assert_eq!(merged.conflicts.len(), 1, "same paragraph conflict remains explicit");
    assert_eq!(merged.conflicts[0].kind, "overlap");
    assert_eq!(occurrences(&merged.html, "data-gb-conflict=\"both\""), 1);
    assert_eq!(occurrences(&merged.html, "data-gb-conflict-side=\"local\""), 1);
    assert_eq!(occurrences(&merged.html, "data-gb-conflict-side=\"remote\""), 1);
    assert_eq!(occurrences(&merged.html, "First local"), 1);
    assert_eq!(occurrences(&merged.html, "First remote"), 1);
    assert_eq!(occurrences(&merged.html, "Second"), 1);
    assert_eq!(occurrences(&merged.html, "docs-page-setup"), 1);
}

#[test]
fn docs_merge_engine_and_recovery_wiring_normalize_page_setup() {
    let merge_js = read("botui/ui/suite/docs/docs-conflict-merge.js");
    require_text(&merge_js, "docs-page-setup", "merge engine strips the hidden page marker");
    require_text(&merge_js, "NS.takePageSetup = takePageSetup", "merge engine exposes marker normalization");
    require_text(&merge_js, "page-setup", "merge engine records a real setup conflict");
    let sender = read("botui/ui/suite/docs/modules/02a_save_conflict.js");
    require_text(&sender, "if (recovered && recovered.merged) mergedRecovery = true", "409 recovery reports merged body");
    let save = read("botui/ui/suite/docs/modules/02_save.js");
    require_text(&save, "docsSyncEditorAfterMerge", "merged recovery syncs the editor canvas");
    require_text(&save, "takePageSetup", "editor sync strips the hidden page marker");
    let guard = read("botui/ui/suite/docs/docs-conflict-guard.js");
    require_text(&guard, "DocsConflictMerge", "guard continues to use the merge engine");
}
