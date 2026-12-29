//! Offline Rust botcheck regression for #4514.
//!
//! Project Properties keeps a bounded run-history list, but Total tokens,
//! Input tokens, Output tokens and Run count must aggregate the full authorized
//! project. Zero-event runs stay counted, multiple telemetry rows per run are
//! summed once, other projects are isolated, and tied timestamps have a stable
//! order. Source-only checks plus a pure model: no server, browser, Node,
//! Python or database is started.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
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

fn missing(haystack: &str, needle: &str, label: &str) {
    assert!(
        !haystack.contains(needle),
        "unexpected {label}: must not contain {needle:?}"
    );
}

#[test]
fn history_totals_are_computed_for_the_full_project_outside_the_detail_limit() {
    let projects = read("botserver/crates/botvibe/src/projects_api/projects.rs");
    let api_mod = read("botserver/crates/botvibe/src/projects_api/mod.rs");
    let serve = read("botserver/crates/botvibe/src/projects_api/workspace_serve.rs");

    contains(&projects, "pub(crate) struct HistoryTotalsRow", "totals row type");
    for field in ["run_count: i64", "tokens_total: i64", "tokens_input: i64", "tokens_output: i64"] {
        contains(&projects, field, "totals row field");
    }
    contains(&api_mod, "HistoryTotalsRow", "totals row is exported to the handler");

    let detail = section(&serve, "const PROJECT_HISTORY_RUNS_SQL", ";");
    contains(&detail, "WHERE r.config->>'project_id' = $1", "detail query is project scoped");
    contains(&detail, "LEFT JOIN vibe_telemetry t ON t.run_id = r.run_id", "detail keeps zero-event runs");
    contains(&detail, "GROUP BY r.run_id", "detail aggregates each run once");
    contains(&detail, "ORDER BY r.created_at DESC, r.run_id DESC", "detail order is deterministic for tied timestamps");
    contains(&detail, "LIMIT 200", "detail list remains bounded");

    let totals = section(&serve, "const PROJECT_HISTORY_TOTALS_SQL", ";");
    contains(&totals, "COUNT(*)::bigint AS run_count", "run count comes from the full project aggregate");
    contains(&totals, "FROM (", "totals use a per-run aggregate subquery");
    contains(&totals, "GROUP BY r.run_id", "totals aggregate each run once");
    contains(&totals, "LEFT JOIN vibe_telemetry t ON t.run_id = r.run_id", "zero-event runs remain in totals");
    contains(&totals, "WHERE r.config->>'project_id' = $1", "totals stay isolated to the authorized project");
    for column in ["tokens_total", "tokens_input", "tokens_output"] {
        contains(
            &totals,
            &format!("COALESCE(SUM(per_run.{column}), 0)::bigint AS {column}"),
            "totals sum every per-run row",
        );
    }
    missing(&totals, "LIMIT", "totals must not be truncated by the detail limit");
    missing(&totals, "ORDER BY", "totals are a single project-wide aggregate");

    contains(
        &serve,
        ".get_result::<HistoryTotalsRow>(&mut conn)",
        "handler reads the separate totals aggregate",
    );
    contains(
        &serve,
        "let run_count = totals_row.run_count.max(0) as u64;",
        "handler returns the full-project run count",
    );
    missing(
        &serve,
        "let run_count = out.len() as u64;",
        "run count must not be derived from the bounded detail list",
    );
    missing(
        &serve,
        "totals.tokens = totals.tokens.saturating_add",
        "displayed totals must not be accumulated from the bounded detail list",
    );
}

#[test]
fn properties_shows_full_run_count_and_marks_the_bounded_list_in_all_locales() {
    let ui = read("botui/ui/suite/vibe/agents/03_project_info.js");
    contains(&ui, "window.gbT(key, fallback, params)", "projectInfoT delegates to the locale catalog");

    contains(&ui, "projectInfoT(\"vibe-project-run-count\", \"Run count\")", "localized run count label");
    contains(&ui, "id=\"vibe-pi-run-count\"", "run count value element");
    contains(
        &ui,
        "setText(\"vibe-pi-run-count\", fmtTokens(data && data.run_count));",
        "history endpoint run_count is rendered",
    );
    contains(&ui, "var totalRuns = Number((data && data.run_count) || 0);", "full run count is read from the response");
    contains(&ui, "if (totalRuns > runs.length) {", "bounded list notice appears only when rows were omitted");
    contains(
        &ui,
        "projectInfoT(\n                        \"vibe-project-history-limited\",",
        "bounded list notice is localized",
    );
    contains(
        &ui,
        "\"Showing the latest {shown} of {total} runs. Totals include all runs.\"",
        "bounded list notice explains totals cover all runs",
    );
    contains(
        &ui,
        "id=\"vibe-pi-limit\" class=\"vibe-empty\" style=\"padding:6px 0\" role=\"status\" aria-live=\"polite\"",
        "bounded list notice is announced as status",
    );

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in ["vibe-project-run-count", "vibe-project-history-limited"] {
            let marker = format!("\n{key} = ");
            let occurrences = catalog.matches(marker.as_str()).count();
            assert_eq!(occurrences, 1, "locale {locale} must define {key} exactly once");
        }
        let limited = section(&catalog, "vibe-project-history-limited = ", "\n");
        contains(limited, "{ $shown }", &format!("{locale} shown placeholder"));
        contains(limited, "{ $total }", &format!("{locale} total placeholder"));
    }
}

#[derive(Clone)]
struct Run {
    id: u64,
    created_at: u64,
    project: &'static str,
    events: Vec<(i64, i64, i64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Totals {
    run_count: u64,
    tokens: i64,
    input_tokens: i64,
    output_tokens: i64,
}

fn project_aggregate(runs: &[Run], project: &str) -> (Vec<Run>, Totals) {
    let mut per_run: Vec<Run> = runs
        .iter()
        .filter(|run| run.project == project)
        .map(|run| Run {
            id: run.id,
            created_at: run.created_at,
            project: run.project,
            events: run.events.clone(),
        })
        .collect();
    let totals = per_run.iter().fold(
        Totals {
            run_count: per_run.len() as u64,
            tokens: 0,
            input_tokens: 0,
            output_tokens: 0,
        },
        |mut acc, run| {
            let tokens: i64 = run.events.iter().map(|event| event.0).sum();
            let input: i64 = run.events.iter().map(|event| event.1).sum();
            let output: i64 = run.events.iter().map(|event| event.2).sum();
            acc.tokens += tokens.max(0);
            acc.input_tokens += input.max(0);
            acc.output_tokens += output.max(0);
            acc
        },
    );
    per_run.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    per_run.truncate(200);
    (per_run, totals)
}

fn run_fixture(index: u64) -> Run {
    let events = if index > 0 && index % 5 == 0 {
        Vec::new()
    } else if index % 3 == 0 {
        vec![(4, 3, 1), (6, 4, 2)]
    } else {
        vec![(10, 6, 4)]
    };
    let project = if index % 11 == 0 && index > 0 { "other" } else { "p1" };
    Run {
        id: index,
        created_at: index / 2,
        project,
        events,
    }
}

#[test]
fn offline_model_keeps_totals_monotonic_and_the_list_deterministic() {
    let mut runs: Vec<Run> = vec![
        Run {
            id: 9001,
            created_at: 999,
            project: "other",
            events: vec![(1_000_000, 600_000, 400_000)],
        },
    ];
    let mut next_project_run = 0u64;
    let mut previous = Totals {
        run_count: 0,
        tokens: 0,
        input_tokens: 0,
        output_tokens: 0,
    };

    for target in [0usize, 199, 200, 201, 401] {
        while runs
            .iter()
            .filter(|run| run.project == "p1")
            .count()
            < target
        {
            runs.push(run_fixture(next_project_run));
            next_project_run += 1;
        }
        let (detail, totals) = project_aggregate(&runs, "p1");
        let (detail_again, totals_again) = project_aggregate(&runs, "p1");
        assert_eq!(totals, totals_again, "totals are deterministic");
        assert_eq!(totals.run_count, target as u64, "zero-event runs stay counted");
        assert_eq!(detail.len(), target.min(200), "detail list is bounded to 200");
        assert_eq!(
            detail.iter().map(|run| run.id).collect::<Vec<_>>(),
            detail_again.iter().map(|run| run.id).collect::<Vec<_>>(),
            "tied timestamps keep a deterministic order"
        );
        assert!(
            detail.iter().all(|run| run.project == "p1"),
            "other projects are isolated from the detail list"
        );
        for pair in detail.windows(2) {
            assert!(
                pair[0].created_at > pair[1].created_at
                    || (pair[0].created_at == pair[1].created_at && pair[0].id > pair[1].id),
                "detail order is newest first with run_id tie-breaker"
            );
        }
        assert!(
            totals.run_count >= previous.run_count
                && totals.tokens >= previous.tokens
                && totals.input_tokens >= previous.input_tokens
                && totals.output_tokens >= previous.output_tokens,
            "totals never decrease as usage is appended"
        );
        if target > 200 {
            let expected: i64 = runs
                .iter()
                .filter(|run| run.project == "p1")
                .map(|run| run.events.iter().map(|event| event.0).sum::<i64>().max(0))
                .sum();
            assert_eq!(totals.tokens, expected, "older runs remain in the total");
            assert!(
                totals.tokens > detail.iter().map(|run| run.events.iter().map(|event| event.0).sum::<i64>()).sum::<i64>(),
                "bounded detail sum is smaller than the full project total"
            );
        }
        previous = totals;
    }
}
