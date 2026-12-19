use super::collab_share_model::{Grant, ShareState};
use super::support::{suite, Checks};

const BETA: [&str; 1] = ["beta@example.com"];
const ALPHA: [&str; 1] = ["alpha@example.com"];

fn grants(ids: &[&str], role: &str) -> Vec<Grant> {
    ids.iter().map(|id| Grant::new(id, role)).collect()
}

#[test]
fn collab_stale_read_alpha_to_beta_keeps_beta_list() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("docs", "alpha", "Share Alpha");
    checks.same(app.list_text.as_str(), "", "new item clears previous rows synchronously");
    app.open("docs", "beta", "Share Beta");
    checks.ok(
        app.answer_permissions("resource_id=beta", &grants(&BETA, "viewer")).is_some(),
        "requested beta permissions",
    );
    checks.ok(
        app.answer_links(
            "/api/collab/links?resource_type=docs&resource_id=beta",
            &[],
        )
        .is_some(),
        "requested beta links",
    );
    checks.same(app.title.as_str(), "Share Beta", "open dialog belongs to Beta");
    checks.ok(
        app.list_text.contains("beta@example.com"),
        "Beta renders its own reviewer list",
    );
    checks.ok(
        app.answer_permissions("resource_id=alpha", &grants(&ALPHA, "editor")).is_some(),
        "requested alpha permissions",
    );
    checks.ok(
        !app.list_text.contains("alpha@example.com"),
        "Alpha late reviewers never replace Beta list",
    );
    checks.ok(
        app.list_text.contains("beta@example.com"),
        "Beta reviewers survive Alpha late response",
    );
    checks.same(
        app.pending_reads("/api/collab/links?resource_type=docs&resource_id=alpha")
            .len(),
        0,
        "stale list stops before requesting Alpha links",
    );
    checks.finish("4124_alpha_to_beta")
}

#[test]
fn collab_stale_read_alpha_beta_alpha_keeps_newest() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("docs", "alpha", "Share Alpha");
    app.open("docs", "beta", "Share Beta");
    app.open("docs", "alpha", "Share Alpha again");
    let alpha_reads: Vec<String> = app
        .pending_reads("resource_id=alpha")
        .iter()
        .map(|call| call.url.clone())
        .collect();
    checks.same(alpha_reads.len(), 2, "two reads were requested for Alpha");
    let first_alpha = app
        .reads
        .iter()
        .position(|call| !call.done && call.url.contains("resource_id=alpha"));
    if let Some(first) = first_alpha {
        let newest = app
            .reads
            .iter()
            .enumerate()
            .filter(|(_, call)| !call.done && call.url.contains("resource_id=alpha"))
            .map(|(index, _)| index)
            .last();
        if let Some(newest_index) = newest {
            // Resolve newest first by temporarily marking older calls handled.
            let older = if newest_index != first { Some(first) } else { None };
            if let Some(older_index) = older {
                app.reads[older_index].done = true;
            }
            let newest_needle = app.reads[newest_index].clone();
            let resolved = app.answer_permissions(
                &newest_needle.url,
                &grants(&["alpha-new@example.com"], "editor"),
            );
            checks.ok(resolved.is_some(), "newest Alpha read answered");
            if let Some(older_index) = older {
                app.reads[older_index].done = false;
                let older_needle = app.reads[older_index].url.clone();
                let stale = app.answer_permissions(
                    &older_needle,
                    &grants(&["alpha-old@example.com"], "viewer"),
                );
                checks.ok(stale.is_some(), "older Alpha read answered");
            }
        }
    }
    checks.ok(
        app.list_text.contains("alpha-new@example.com"),
        "newest Alpha read renders after a Beta stop",
    );
    checks.ok(
        !app.list_text.contains("alpha-old@example.com"),
        "first Alpha read cannot overwrite newer Alpha read",
    );
    checks.finish("4124_alpha_beta_alpha")
}

#[test]
fn collab_stale_read_after_close_and_late_rejection_are_discarded() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("slides", "deck-a", "Share Deck A");
    app.close();
    checks.ok(
        app.answer_permissions(
            "resource_id=deck-a",
            &grants(&["late@example.com"], "viewer"),
        )
        .is_some(),
        "requested deck-a read",
    );
    checks.ok(
        !app.list_text.contains("late@example.com"),
        "list delivered after close is discarded",
    );

    let mut late = ShareState::new();
    late.open("task", "task-a", "Share Task A");
    late.open("task", "task-b", "Share Task B");
    checks.ok(
        late.answer_permissions("resource_id=task-b", &grants(&BETA, "viewer"))
            .is_some(),
        "requested task-b permissions",
    );
    checks.ok(
        late.answer_links(
            "/api/collab/links?resource_type=task&resource_id=task-b",
            &[],
        )
        .is_some(),
        "requested task-b links",
    );
    checks.ok(
        late.reject_permissions("resource_id=task-a", "Alpha read failed")
            .is_some(),
        "rejected task-a read",
    );
    checks.same(late.error_text.as_str(), "", "Alpha late rejection never writes Beta status line");
    checks.same(late.error_display.as_str(), "none", "status line stays hidden for Beta");
    checks.ok(
        late.list_text.contains("beta@example.com"),
        "late rejection leaves Beta list intact",
    );
    checks.finish("4124_close_rejection")
}

#[test]
fn collab_stale_read_empty_result_renders_hint() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("note", "note-1", "Share Note");
    checks.ok(
        app.answer_permissions("resource_id=note-1", &[]).is_some(),
        "requested note permissions",
    );
    checks.ok(
        app.answer_links(
            "/api/collab/links?resource_type=note&resource_id=note-1",
            &[],
        )
        .is_some(),
        "requested note links",
    );
    checks.ok(
        app.list_text.contains("No people added yet."),
        "empty result renders empty hint for current item",
    );
    checks.finish("4124_empty_result")
}

#[test]
fn collab_stale_read_source_guards() -> Result<(), String> {
    let mut checks = Checks::new();
    let source = suite("js/collab-share.js")?;
    for needle in [
        "function current() { return seq === refreshSeq && instance === state.instance && resourceType === state.resourceType && resourceId === state.resourceId; }",
        "if (!current()) return;",
        "if (!links || !current()) return;",
        ".catch(function (e) { if (current()) err(e.message); });",
        "state.instance += 1; refreshSeq += 1;",
    ] {
        checks.contains(&source, needle, "collab-share stale read guard");
    }
    checks.finish("4124_source")
}
