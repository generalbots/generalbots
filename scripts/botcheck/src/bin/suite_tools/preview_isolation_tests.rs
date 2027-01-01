//! Offline regression contracts for #4433 (Migration execution preview
//! isolation). Runs through Rust `botcheck` without node, a browser, a server
//! or any live migration call.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn read_repo(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative)).unwrap_or_default()
}

fn suite(relative: &str) -> String {
    read_repo(&format!("botui/ui/suite/{relative}"))
}

fn appears_before(text: &str, first: &str, second: &str) -> bool {
    match (text.find(first), text.find(second)) {
        (Some(a), Some(b)) => a < b,
        _ => false,
    }
}

fn function_slice<'a>(source: &'a str, marker: &str, end_marker: &str) -> &'a str {
    let Some(start) = source.find(marker) else {
        return "";
    };
    let rest = &source[start..];
    match rest.find(end_marker) {
        Some(end) if end > 0 => &rest[..end],
        _ => rest,
    }
}

fn catalog(locale: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in read_repo(&format!("botlib/locales/{locale}/migration.ftl")).lines() {
        if let Some((key, value)) = line.split_once(" = ") {
            let key = key.trim();
            if !key.is_empty() && !key.starts_with('#') {
                map.insert(key.to_string(), value.trim().to_string());
            }
        }
    }
    map
}

#[test]
fn execution_dispatcher_branches_on_source_before_resolving_fixture() {
    let api = suite("migration/modules/07a_exec_api.js");
    assert!(!api.is_empty(), "execution dispatcher is readable");
    for needle in [
        "function codedError(code)",
        "error.code = code;",
        "function previewUnavailable()",
        "function staleScope()",
        "function localCall(name, args)",
        "var fixture = window.GBMigrationExecPreview;",
        "if (!fixture || typeof fixture[name] !== \"function\") throw previewUnavailable();",
        "function liveCall(work)",
        "function discardLate(token, promise)",
        "if (token !== scopeKey()) throw staleScope();",
        "function isStale(error)",
        "isPreviewUnavailable: isPreviewUnavailable",
        "scopeKey: scopeKey",
        "if (state.source === \"preview\") return localCall(name, [body || {}]);",
        "if (state.source === \"preview\") return localCall(\"snapshot\", []);",
        "if (state.source === \"preview\") return localCall(\"report\", [kind]);",
        "if (state.source === \"preview\") return localCall(\"resumePreview\", []);",
    ] {
        assert!(api.contains(needle), "execution dispatcher missing {needle:?}");
    }
    assert!(
        !api.contains("function preview()"),
        "source and fixture availability must not share one null-returning helper"
    );
    assert!(
        !api.contains("if (fixture)"),
        "preview dispatch must not guess from fixture truthiness and fall through"
    );
    assert_eq!(
        api.matches("if (state.source === \"preview\" || !state.jobId) return \"\";").count(),
        2,
        "report and event URLs retain the preview guard"
    );

    let send = function_slice(&api, "function send(", "function snapshot(");
    assert!(
        appears_before(send, "state.source === \"preview\"", "transport()"),
        "send branches on source before resolving live transport"
    );
    let snapshot = function_slice(&api, "function snapshot(", "function report(");
    assert!(
        appears_before(snapshot, "state.source === \"preview\"", "transport()"),
        "snapshot branches on source before resolving live transport"
    );
    let report = function_slice(&api, "function report(", "function reportUrl(");
    assert!(
        appears_before(report, "state.source === \"preview\"", "transport()"),
        "report branches on source before resolving live transport"
    );
    let resume_preview = function_slice(&api, "resumePreview: function", "cancel: function");
    assert!(
        appears_before(resume_preview, "state.source === \"preview\"", "transport()"),
        "resumePreview branches on source before resolving live transport"
    );
    assert!(
        !resume_preview.contains("transport()(jobPath"),
        "resumePreview never calls an unchecked live transport"
    );
}

#[test]
fn preview_failures_localize_and_callers_discard_late_work() {
    let api = suite("migration/modules/02_api.js");
    for needle in [
        "function previewError()",
        "error.code = \"preview_unavailable\";",
        "if (error.code === \"preview_unavailable\")",
        "migration-preview-unavailable",
        "if (state.source === \"preview\") return \"\";",
    ] {
        assert!(api.contains(needle), "base API missing {needle:?}");
    }
    let events = suite("migration/modules/06_events.js");
    assert!(
        events.contains("if (!state.jobId && state.source !== \"preview\")"),
        "live mode still requires a selected job before reading it"
    );
    assert!(
        appears_before(
            &events,
            "M.api.getJob()",
            "state.jobId = M.pick(state.job, [\"id\"], null) || \"job-preview\""
        ),
        "preview job selection happens only after the local fixture answers"
    );
    assert!(
        !events.contains("        state.jobId = \"job-preview\";\n      }\n      return M.api.getJob()"),
        "the synthetic job id is not assigned before fixture validation"
    );

    let stream = suite("migration/modules/07c_exec_stream.js");
    for needle in [
        "if (!fixture || typeof fixture.snapshot !== \"function\")",
        "typeof fixture.tick !== \"function\"",
        "previewScopeKey !== previewScope()",
        "setPhase(\"idle\", \"\")",
        "if (source !== M.state.source || jobId !== M.state.jobId ||",
    ] {
        assert!(stream.contains(needle), "execution stream missing {needle:?}");
    }

    let controls = suite("migration/modules/07e_exec_controls.js");
    for needle in [
        "if (M.execApi && typeof M.execApi.isStale === \"function\" && M.execApi.isStale(error))",
        "M.execApi.scopeKey() !== scope",
        "if (M.state.source === \"preview\") return true;",
        "M.state.source === \"preview\" ? !paused : !M.state.jobId",
    ] {
        assert!(controls.contains(needle), "execution controls missing {needle:?}");
    }

    let review = suite("migration/modules/07e2_resume_review.js");
    assert_eq!(
        review.matches("requestedScope !== scope()").count(),
        2,
        "resume review blocks stale success and stale failure paths"
    );
    for needle in [
        "reviewed.scope !== scope()",
        "checkpoint_revision: projection.revision",
        "plan_revision: projection.plan_revision",
        "M.execControls.resume(versions)",
    ] {
        assert!(review.contains(needle), "resume review lost live confirmation check {needle:?}");
    }

    let fixture = suite("migration/modules/07_exec_preview.js");
    for needle in [
        "body.checkpoint_revision !== review.revision",
        "body.plan_revision !== review.plan_revision",
        "M.execPreview = window.GBMigrationExecPreview;",
    ] {
        assert!(fixture.contains(needle), "preview fixture missing {needle:?}");
    }

    let errors = suite("migration/modules/07f_exec_errors.js");
    assert!(
        errors.contains("M.execApi.isStale(error)"),
        "dead-letter skip ignores a stale response"
    );

    let report = suite("migration/modules/07g_exec_report.js");
    for needle in [
        "function visibleData()",
        "var generation = ++state.generation;",
        "state.scope = scopeKey();",
        "state.loading = false;",
        "state.data = null;",
        "if (generation !== state.generation || state.scope !== scopeKey()) return null;",
        "if ((M.execApi.isStale && M.execApi.isStale(error)) ||",
    ] {
        assert!(report.contains(needle), "execution report missing {needle:?}");
    }

    let dryrun = suite("migration/modules/05_dryrun.js");
    assert!(
        dryrun.contains("if (run.generation !== state.dryRun.runGeneration || run.plan !== planKey())"),
        "paused-plan dry run still reconciles its own counts"
    );
    assert!(
        dryrun.contains("state.dryRun.status = \"stale\";"),
        "a late dry run still marks stale instead of overwriting newer counts"
    );
    let labels = suite("migration/modules/07d_exec_render.js");
    assert!(labels.contains("migration-exec-mode-preview"));
    assert!(events.contains("migration-preview-panel"));
    assert!(events.contains("migration-preview-banner"));
}

#[test]
fn preview_unavailable_message_exists_in_all_ten_catalogs() {
    let key = "migration-preview-unavailable";
    let english = catalog("en");
    let fallback = english.get(key).map(String::as_str).unwrap_or("");
    assert!(!fallback.is_empty(), "en catalog carries {key}");
    for locale in LOCALES {
        let messages = catalog(locale);
        let value = messages.get(key).map(String::as_str).unwrap_or("");
        assert!(!value.is_empty(), "{locale} is missing {key}");
        let base = read_repo(&format!("botlib/locales/{locale}/migration.ftl"));
        assert_eq!(
            base.matches(&format!("{key} =")).count(),
            1,
            "{locale} repeats {key}"
        );
    }
    let api = suite("migration/modules/02_api.js");
    assert!(api.contains("Preview data is unavailable. No server request was sent."));
}

#[derive(Clone, Copy, PartialEq)]
enum FixtureMode {
    Absent,
    MissingMethod,
    Throws,
    Available,
}

#[derive(Default)]
struct Transport {
    live_requests: usize,
}

fn dispatch_model(
    source: &str,
    job_id: &str,
    fixture: FixtureMode,
    method: &str,
    transport: &mut Transport,
) -> Result<String, &'static str> {
    if source == "preview" {
        let has_method = matches!(fixture, FixtureMode::Throws | FixtureMode::Available)
            && method != "resumePreview";
        if !has_method {
            return Err("preview_unavailable");
        }
        return match fixture {
            FixtureMode::Throws => Err("preview_unavailable"),
            _ => Ok(format!("local:{method}:{job_id}")),
        };
    }
    if job_id.is_empty() {
        return Err("no_job");
    }
    transport.live_requests += 1;
    Ok(format!("live:{method}:{job_id}"))
}

fn discard_late(started_scope: &str, current_scope: &str, value: &str) -> Result<String, &'static str> {
    if started_scope != current_scope {
        return Err("stale_scope");
    }
    Ok(value.to_string())
}

#[test]
fn broken_preview_emits_zero_live_requests_and_switching_jobs_drops_late_work() {
    let methods = [
        "snapshot", "report", "resumePreview", "start", "pause", "resume", "cancel", "throttle",
        "priority", "retry", "skip",
    ];
    let modes = [
        FixtureMode::Absent,
        FixtureMode::MissingMethod,
        FixtureMode::Throws,
    ];
    for mode in modes {
        for method in methods {
            let mut transport = Transport::default();
            let outcome = dispatch_model("preview", "job-preview", mode, method, &mut transport);
            assert_eq!(
                outcome,
                Err("preview_unavailable"),
                "broken preview {method} must settle locally"
            );
            assert_eq!(transport.live_requests, 0, "broken preview {method} sent live traffic");
        }
    }

    let mut transport = Transport::default();
    let available = dispatch_model("preview", "job-preview", FixtureMode::Available, "snapshot", &mut transport);
    assert_eq!(available, Ok("local:snapshot:job-preview".to_string()));
    assert_eq!(transport.live_requests, 0, "available preview stays local");

    let mut live = Transport::default();
    let outcome = dispatch_model("live", "job-123", FixtureMode::Absent, "snapshot", &mut live);
    assert_eq!(outcome, Ok("live:snapshot:job-123".to_string()));
    assert_eq!(live.live_requests, 1, "live source still uses the transport");

    let started = "preview\u{0}job-a";
    assert_eq!(
        discard_late(started, "preview\u{0}job-b", "late-preview"),
        Err("stale_scope"),
        "switching jobs discards the previous preview"
    );
    assert_eq!(
        discard_late(started, "live\u{0}job-a", "late-preview"),
        Err("stale_scope"),
        "switching source discards the previous preview"
    );
    assert_eq!(
        discard_late(started, started, "kept-preview"),
        Ok("kept-preview".to_string())
    );
}
