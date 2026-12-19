use super::common::{between, check, contains, regex_match, suite_file};

#[test]
fn issue_3472_vibe_run_review_and_guarded_deploy() {
    let run_state = suite_file("vibe/run/01_state.js");
    let context_bar = suite_file("vibe/vibe-run-context.js");
    let review = suite_file("vibe/vibe-run-review.js");
    let html = suite_file("partials/vibe.html");

    check(
        regex_match(r"var projectOutputs = \{\}", &run_state),
        "each project owns an output slot",
    );
    check(
        regex_match(r"function snapshotOutput\(projectId\)", &run_state)
            && regex_match(r"run: state\.run,", &run_state)
            && regex_match(r"events: state\.events\.slice\(\)", &run_state),
        "snapshot captures the run, its events and its metrics",
    );
    check(
        regex_match(r"function restoreOutput\(projectId\)", &run_state)
            && regex_match(r"state\.events = saved\.events\.slice\(\)", &run_state),
        "restore brings back that project's output",
    );
    check(
        regex_match(r"gb:vibe-project", &run_state)
            && regex_match(r"snapshotOutput\(previous\)", &run_state)
            && regex_match(r"restoreOutput\(next\)", &run_state),
        "switching the navigator snapshots the old project and restores the new one",
    );
    check(
        regex_match(r#"\["running", "pending", "awaiting_approval"\]"#, &run_state)
            && regex_match(r"startPolling\(\)", &run_state),
        "a still-active archived run resumes polling when restored",
    );
    check(
        regex_match(r"window\.VibeRunArchive = \{\s*snapshot: snapshotOutput,", &run_state),
        "the archive API is exposed",
    );

    check(
        regex_match(r"vibeRunQuickProject", &context_bar)
            && regex_match(r"syncQuickProjects", &context_bar),
        "the quick switcher mirrors the project select",
    );
    check(
        regex_match(r"projectName\(\)", &context_bar)
            && regex_match(r"branchName\(\)", &context_bar)
            && regex_match(r"activeFile\(\)", &context_bar),
        "the context line shows project, branch and file",
    );
    check(
        regex_match(r"vibeRunContext", &context_bar)
            && regex_match(r"vibe-shell-tb-run-group", &context_bar),
        "the context bar is mounted beside the Run group",
    );
    check(
        regex_match(r"vibe-review-run-project", &context_bar)
            && regex_match(r"vibe-review-deploy-project", &context_bar),
        "Run and Deploy are labelled as separate actions",
    );

    check(
        regex_match(r"function deployConfirmation\(button\)", &context_bar)
            && regex_match(r#"button\.dataset\.vibeDeployConfirmed = "1""#, &context_bar),
        "the deploy button arms a second click",
    );
    check(
        regex_match(r"vibeDeployConfirm", &context_bar) && regex_match(r"row\.remove\(\)", &context_bar),
        "the confirmation is inline and removable",
    );
    check(
        regex_match(
            r#"cancel\.addEventListener\("click", function \(\) \{\s*row\.remove\(\);\s*button\.focus\("#,
            &context_bar,
        ),
        "cancelling returns focus to the Deploy button",
    );
    check(
        !regex_match(r"window\.alert|window\.confirm", &context_bar)
            && !regex_match(r"window\.alert|window\.confirm", &review),
        "no blocking browser dialogs in the review path",
    );

    check(
        regex_match(r"function pairDiff\(diff\)", &review)
            && review.contains("left")
            && review.contains("right"),
        "the diff is rendered in two aligned columns",
    );
    check(
        regex_match(r"vibeReviewNext", &review)
            && regex_match(r"vibeReviewPrev", &review)
            && regex_match(r"function navigate\(", &review),
        "next/previous change navigation is wired",
    );
    check(
        regex_match(r"function toggleCollapse\(", &review)
            && regex_match(r"hadFocus && current", &review)
            && regex_match(r"button\.focus\(\{ preventScroll: true \}\)", &review),
        "collapsing restores focus to the collapsed control",
    );
    check(
        regex_match(r"vibeOutputToggle", &review) && regex_match(r"vibeOutputWrap", &review),
        "the output pane collapses",
    );
    check(
        regex_match(r"vibe-review-recovery", &review) && review.contains("output is preserved"),
        "a failed run keeps its output and offers recovery",
    );
    check(
        regex_match(r"aria-expanded", &review),
        "the collapse state is exposed",
    );

    check(
        regex_match(r"vibeReviewSnippet", &review) && regex_match(r"includeSnippet", &review),
        "source snippets are opt-in",
    );
    check(
        regex_match(r"vibe-review-ask-context", &review)
            && (review.contains("slug")
                || review.contains(r#".replace(/[^a-z0-9_.:-]+/g, "-")"#)),
        "the reviewed context has a stable reference",
    );
    check(
        regex_match(r"recheck: stillThere", &review)
            && regex_match(r#"String\(window\.currentProjectId \|\| ""\) === askedProject"#, &review),
        "access to the project is rechecked when the reference is resolved",
    );
    let ask_body = between(&review, "function askAboutChange", "function bindReview");
    check(
        !regex_match(r"execution|execute", ask_body),
        "Chat only asks; it never runs or deploys",
    );

    check(
        regex_match(r"vibe-run-review\.js", &html) && regex_match(r"vibe-run-context\.js", &html),
        "the app loads the review and context modules",
    );
    check(
        regex_match(r"vibe/run/01_state\.js", &html) || regex_match(r"run/01_state\.js", &html),
        "the app loads the run state module",
    );
    contains(
        &run_state,
        "projectOutputs",
        "run state keeps per-project outputs",
    );
}
