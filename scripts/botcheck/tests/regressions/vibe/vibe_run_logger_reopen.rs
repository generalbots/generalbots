//! Offline Rust botcheck regression for issue #4346:
//! the Vibe Run Logger must rehydrate when its window is reopened, rebind the
//! replacement root exactly once, release timers/listeners, show honest
//! loading/error/empty history states and keep delayed responses project-scoped.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test vibe -- vibe_run_logger_reopen::`

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing section start: {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing section end: {end}"));
    &rest[..finish]
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

#[test]
fn run_dock_binds_replacement_root_once_and_releases_previous_lifecycle() {
    let wire = read_repo("botui/ui/suite/vibe/run/06_wire.js");

    contains(&wire, "function activeRunDockRoot()", "choose the active run dock root");
    contains(
        &wire,
        "runDockIsClosing(roots[i])",
        "ignore a closing window that still lingers after close",
    );
    contains(&wire, "var roots = Array.prototype.slice.call(document.querySelectorAll(\"#vibeRunDock\"));", "select newest run dock among duplicates");
    contains(&wire, "root.dataset.runDockMounted = \"1\";", "mark the replacement root as mounted once");
    contains(&wire, "window.VibeRunReview.mount(root);", "mount review against the replacement root");
    contains(&wire, "window.VibeRunReview.unmount", "unmount review when the dock closes");
    contains(&wire, "cancelRunHistoryLoad", "invalidate pending history requests on unmount");
    contains(&wire, "releaseRunDockListeners();", "release previous root listeners");
    contains(&wire, "entry.target.removeEventListener(entry.type, entry.handler);", "remove stored root listeners");
    contains(&wire, "delete runDockRoot.dataset.runDockMounted;", "clear the mounted marker on release");
    contains(&wire, "if (root && root !== runDockRoot) mountRunDock(root);", "observer only binds a replacement root");

    let mount = section(&wire, "function mountRunDock(root)", "function refreshRunDockView()");
    contains(&mount, "loadRuns();", "reopen reloads project history");
    contains(&mount, "loadSessions();", "reopen reloads sessions");
    contains(&mount, "loadTeams();", "reopen reloads teams");
    contains(&mount, "bindRunDock(root);", "reopen binds controls to the new root");
    assert!(
        !mount.contains("VibeTransport.play")
            && !mount.contains("VibeTransport.deploy")
            && !mount.contains("startDevVm")
            && !mount.contains("/run"),
        "reopening Run Logger must not automatically start a VM, retry an agent or deploy"
    );

    let refresh = section(&wire, "function refreshRunDockView()", "function releaseRunDock()");
    contains(&refresh, "startPolling();", "reopened active run resumes observation");
    contains(&refresh, "startTicker();", "reopened active run resumes elapsed time");
    assert!(
        !refresh.contains("runFocus("),
        "reopening a cached dock must not refocus or restart a run"
    );

    let release = section(&wire, "function releaseRunDock()", "function unmountRunDock()");
    contains(&release, "stopPolling();", "close releases polling timer");
    contains(&release, "stopTicker();", "close releases ticker timer");
    contains(&release, "clearInterval(state.teamTimer);", "close releases team timer");
    contains(&release, "releaseRunDockListeners();", "close releases root listeners");

    let observe = section(&wire, "function observeRunDock()", "function wire()");
    assert!(
        !observe.contains("document.getElementById(\"vibeRunDock\")"),
        "observer must not latch onto the first stale duplicate root"
    );
    let wire_init = section(&wire, "function wire()", "function init()");
    assert!(
        !wire_init.contains("loadRuns()") && !wire_init.contains("loadSessions()") && !wire_init.contains("loadTeams()"),
        "app initialization without an open dock must not fire requests or retry timers"
    );
}

#[test]
fn run_dom_lookups_are_scoped_to_the_active_dock_root() {
    let state = read_repo("botui/ui/suite/vibe/run/01_state.js");
    let lookup = section(&state, "function q(id)", "function vibeRunEsc(");
    contains(&lookup, "typeof runDockRoot !== \"undefined\"", "state lookups know the mounted root");
    contains(&lookup, "var scoped = runDockRoot.querySelector(\"#\" + id);", "state lookups prefer the active dock root");
    contains(&lookup, "return document.getElementById(id);", "lookups still reach chrome outside the dock");

    let review = read_repo("botui/ui/suite/vibe/vibe-run-review.js");
    contains(&review, "function newestRunDock()", "review selects the newest non-closing root");
    contains(&review, "function activeRoot()", "review tracks its active root");
    contains(&review, "function byId(id)", "review scopes element lookups");
    contains(&review, "if (root && typeof root.querySelector === \"function\") return root.querySelector(\"#\" + id);", "review scopes element lookups to the active root");
    contains(&review, "var scope = button.closest(\"#vibeRunDock\") || document;", "review collapse toggles its own section");
    contains(&review, "toggleCollapse(toggle, \"vibeReviewWrap\");", "review header toggles on click and keyboard");
    contains(&review, "listenReview(toggle, \"keydown\", act);", "review header supports keyboard activation");
    contains(&review, "listenReview(outputToggle, \"click\", actOutput);", "output header supports mouse collapse");
    contains(&review, "listenReview(outputToggle, \"keydown\", actOutput);", "output header supports keyboard collapse");
    contains(&review, "function unmount()", "review exposes explicit unmount");
    contains(&review, "clearInterval(reviewTimer);", "review releases its interval");
    contains(&review, "clearTimeout(reviewProjectTimer);", "review releases its project reload timeout");
    contains(&review, "releaseReviewListeners();", "review releases bound control listeners");
    contains(&review, "reviewRoot = root || newestRunDock();", "review mount accepts the replacement root");
    contains(&review, "mount: mount,", "review exposes mount");
    contains(&review, "unmount: unmount,", "review exposes unmount");
}

#[test]
fn history_states_are_honest_and_delayed_responses_stay_project_scoped() {
    let sessions = read_repo("botui/ui/suite/vibe/run/05_sessions.js");
    let panel = read_repo("botui/ui/suite/partials/vibe-run-panel.html");

    contains(&sessions, "function cancelRunHistoryLoad()", "history requests can be invalidated");
    contains(&sessions, "runsListSeq += 1;", "unmount invalidates in-flight history");
    contains(&sessions, "vibeT(\"vibe-run-history-select-project\"", "no selection has its own project-scoped message");
    contains(&sessions, "vibeT(\"vibe-run-history-loading\"", "history shows loading");
    contains(&sessions, "vibeT(\"vibe-run-history-unavailable\"", "history shows retryable failure");
    contains(&sessions, "vibeT(\"vibe-run-history-empty\"", "history shows explicit filtered empty state");
    contains(&sessions, "button.textContent = vibeT(\"action-retry\", \"Retry\");", "history failure offers Retry");
    contains(&sessions, "if (sequence !== runsListSeq || String(activeProjectId() || \"\") !== String(pid)) return;", "stale history cannot render into another project");
    contains(&sessions, "return r && (!r.project_id || String(r.project_id) === String(pid));", "history rows stay project-filtered");
    contains(&sessions, "\"/api/vibe/runs?limit=8&project_id=\" + encodeURIComponent(pid)", "history request carries the selected project");
    contains(&sessions, "return runState === \"running\" || runState === \"pending\" || runState === \"awaiting_approval\";", "reopening rehydrates an active run");
    contains(&sessions, "}) || runs[0];", "reopening can rehydrate the latest known run when no output is cached");

    assert!(
        !panel.contains("No runs yet."),
        "initial Run Dock markup must not claim a successfully empty history before loading"
    );
    assert!(
        !panel.contains("Select a project and press ▶ Play."),
        "initial todo board must not claim no project is selected before mounting"
    );
    contains(&panel, "data-i18n=\"vibe-run-history-loading\"", "initial history markup shows translated loading state");
    contains(&panel, "id=\"vibeRunsList\" role=\"status\" aria-live=\"polite\"", "initial history region announces status");

    let state = read_repo("botui/ui/suite/vibe/run/01_state.js");
    contains(&state, "snapshotOutput(previous);", "switching projects archives the old run under its project");
    contains(&state, "if (!restoreOutput(next)) resetView();", "switching projects restores only the selected project's output");
    let polling = read_repo("botui/ui/suite/vibe/run/03_polling.js");
    contains(&polling, "if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;", "late poll responses cannot overwrite a switched view");
    contains(&polling, "if (responseProject && activeProject && responseProject !== activeProject) return;", "late poll responses are project-scoped");
}

#[test]
fn review_states_and_locale_catalogs_cover_the_reopened_dock() {
    let review = read_repo("botui/ui/suite/vibe/vibe-run-review.js");
    let partial = read_repo("botui/ui/suite/partials/vibe-run-panel.html");

    contains(&review, "vibe-review-loading", "review shows loading");
    contains(&review, "vibe-review-unavailable", "review shows retryable failure");
    contains(&review, "retryButton(function () { loadReview(); });", "review error retries only when requested");
    contains(&review, "if (!activeRoot()) return;", "review does not fetch while the dock is closed");
    contains(&review, "String(current.projectName() || \"\") === reviewProjectName", "late review responses are project-scoped");
    contains(&review, "String(current.projectId() || \"\") === reviewProjectId", "review checks ID");
    contains(&review, "String(current.branchName() || \"\") === reviewBranch", "review checks branch");
    contains(&review, "generation !== reviewGeneration || !sameReviewContext(current)", "late responses are discarded");
    contains(&review, "clearReviewView();", "switching projects clears the old diff");
    contains(&partial, "id=\"vibeReviewStatus\" class=\"vibe-review-status\" role=\"status\" aria-live=\"polite\"", "review status region is announced");

    let catalogs = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let keys = [
        "vibe-run-history-select-project",
        "vibe-run-history-loading",
        "vibe-run-history-unavailable",
        "vibe-run-history-empty",
        "vibe-run-calls",
        "vibe-run-calls-unknown",
        "vibe-run-tool-calls",
        "vibe-run-tool-calls-unknown",
        "vibe-run-todo-empty",
        "vibe-run-queued",
        "vibe-run-waiting-approval",
    ];
    for locale in catalogs {
        let catalog = read_repo(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in keys {
            let marker = format!("\n{key} = ");
            let occurrences = catalog.matches(marker.as_str()).count();
            assert!(
                occurrences >= 1,
                "locale {locale} is missing Run Logger key {key}"
            );
            assert_eq!(
                occurrences, 1,
                "locale {locale} defines Run Logger key {key} more than once"
            );
        }
    }
}

#[test]
fn failed_polls_mark_stale_after_api_normalizes_errors() {
    let polling = read_repo("botui/ui/suite/vibe/run/03_polling.js");

    contains(&polling, "function pollResponseFailed(data)", "normalized failure detector");
    contains(&polling, "data.success === false", "HTTP failure bodies are treated as failures");
    contains(&polling, "data.network_error === true", "transport failures are treated as failures");
    contains(&polling, "markPollStale(requestedRunId, requestedRevision, requestedProject, sequence);", "stale marker guards stale views/projects");
    contains(&polling, "if (sequence !== pollRunSeq) return;", "discard out-of-order polls");
    contains(&polling, "state.pollStale = true;", "poll failure sets stale state");
    contains(&polling, "state.pollStaleFor = requestedRunId;", "stale state is scoped to the requested run");
}
