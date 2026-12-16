#!/usr/bin/env python3
"""Browser-free source contracts for the vibe5 code-only issues.

Each check pins the specific regression described in the issue. The script
never starts a browser, server or cargo; it reads the shipped sources and, when
a file is intentionally absent from a dirty shared worktree, falls back to the
same path in git HEAD.
"""
from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def read(rel: str) -> str:
    path = ROOT / rel
    if path.exists():
        return path.read_text(encoding="utf-8", errors="ignore")
    result = subprocess.run(
        ["git", "show", "HEAD:" + rel], cwd=ROOT, capture_output=True, text=True
    )
    if result.returncode != 0:
        raise SystemExit("cannot read " + rel)
    return result.stdout


def all_of(rel: str, *needles: str) -> bool:
    text = read(rel)
    return all(needle in text for needle in needles)


def any_of(rel: str, *needles: str) -> bool:
    text = read(rel)
    return any(needle in text for needle in needles)


CHECKS = {
    3812: [
        ("PPTX import keeps the authored rotation", all_of("botserver/crates/botslides/src/pptx/import.rs", "rotation: frame.rotation")),
        ("PPTX import keeps the preset shape", all_of("botserver/crates/botslides/src/pptx/import.rs", "shape_type_from_preset")),
        ("PPTX import resolves the deck theme", all_of("botserver/crates/botslides/src/pptx/import.rs", "ThemeColors::load")),
        ("thin-divider regression covers extent, rotation, preset, theme and alpha",
         all_of("botserver/crates/botslides/src/pptx/issue_3812_tests.rs",
                "DIVIDER_CY_EMU", "rotation", "preset", "alpha", "accent1")),
    ],
    3899: [
        ("dependency lag submits the parsed number", all_of("botui/ui/suite/project/project-state_b.js", "lag_days: lagDays")),
        ("dependency lag uses valueAsNumber", all_of("botui/ui/suite/project/project-state_b.js", "valueAsNumber")),
        ("fractional lag is refused instead of rounded", all_of("botui/ui/suite/project/project-state_b.js", "Number.isSafeInteger(lagDays)", "Enter a whole number of days.")),
    ],
    3906: [
        ("save verifies the current revision before writing",
         all_of("botui/ui/suite/editor/modules/05_editor_save.js",
                "if (!check || !check.ok)", "Could not verify the latest file version. No changes were written.")),
        ("save keeps the submitted revision and draft",
         all_of("botui/ui/suite/editor/modules/05_editor_save.js", "submittedRevision", "persistDraft(buffer)")),
        ("a successful save uses the reviewed revision",
         all_of("botui/ui/suite/editor/modules/05_editor_save.js", "stillCurrent", "clearDraft(buffer)")),
    ],
    3909: [
        ("plain Commit sends no push intent", all_of("botui/ui/suite/vibe/dialog-git/03_commit.js", 'M.commit(false)')),
        ("Commit & Push is explicit", all_of("botui/ui/suite/vibe/dialog-git/03_commit.js", 'M.commit(true)')),
        ("commit normalizes intent to a boolean", all_of("botui/ui/suite/vibe/dialog-git/04_data.js", "andPush = andPush === true")),
        ("push runs only for explicit intent", all_of("botui/ui/suite/vibe/dialog-git/04_data.js", "if (andPush) M.pushBranch();")),
        ("competing commits are locked", all_of("botui/ui/suite/vibe/dialog-git/04_data.js", "commitInFlight")),
    ],
    3919: [
        ("new-project draft keeps kind, tier, source and brief", all_of("botui/ui/suite/vibe/vibe-new-project.js", "state.name", "state.desc", "state.cloneUrl")),
        ("failed create keeps the draft and focus", all_of("botui/ui/suite/vibe/vibe-new-project.js", "vibe-np-create-failed-kept", "err.focus()")),
        ("success clears the draft only after the project exists", all_of("botui/ui/suite/vibe/vibe-new-project.js", "state.name = \"\";", "state.desc = \"\";")),
    ],
    3921: [
        ("poll remembers its originating run", all_of("botui/ui/suite/vibe/run/03_polling.js", "requestedRunId", "requestedRevision")),
        ("late run response is archived, not painted", all_of("botui/ui/suite/vibe/run/03_polling.js", "state.runId !== requestedRunId", "VibeRunArchive")),
        ("late metrics/events are ignored", all_of("botui/ui/suite/vibe/run/03_polling.js", "metrics", "state.runId !== requestedRunId")),
    ],
    3926: [
        ("quick selector mirrors the confirmed main selection", all_of("botui/ui/suite/vibe/vibe-run-context.js", "quick.value = main.value", "syncQuickProjects()")),
        ("context text reads the confirmed project", all_of("botui/ui/suite/vibe/vibe-run-context.js", "projectName()", "projectId()")),
        ("changes resync both selectors", all_of("botui/ui/suite/vibe/vibe-run-context.js", "gb:vibe-project", "syncQuickProjects();")),
    ],
    3929: [
        ("pending opens are keyed by project and path", all_of("botui/ui/suite/editor/modules/04_editor_changes.js", "pendingOpens[key]", "projectId()) + \"\\u0000\"")),
        ("latest navigation owns pane creation", all_of("botui/ui/suite/editor/modules/04_editor_changes.js", "openNavigation", "navigation !== openNavigation")),
        ("a delayed duplicate cannot replace an edited buffer", all_of("botui/ui/suite/editor/modules/04_editor_changes.js", "if (buffers[path]) { activate(path, entry.line); return; }")),
    ],
    3930: [
        ("metrics close clears its interval", all_of("botui/ui/suite/vibe/vibe-metrics.js", "clearInterval(this.pollTimer)", "this.pollTimer = null")),
        ("window close reaches metrics cleanup", all_of("botui/ui/suite/vibe/vibe-windows.js", "VibeMetrics", "close()")),
        ("stale metric responses are discarded", all_of("botui/ui/suite/vibe/vibe-metrics.js", "instance !== this.instance")),
    ],
    3935: [
        ("status failure is not rendered as clean", all_of("botui/ui/suite/vibe/dialog-git/04_data.js", "Status error:", "D.esc(err)")),
        ("status request failure is handled centrally", all_of("botui/ui/suite/vibe/agents/01_api_helpers.js", "403/503", "retry")),
        ("commit controls are locked while a commit is pending", all_of("botui/ui/suite/vibe/dialog-git/04_data.js", "commitInFlight")),
    ],
    3937: [
        ("window chrome ships a loading block", all_of("botui/ui/suite/js/window-manager/03_window_chrome.js", "gb-window-loading", "gb-window-loading-spinner")),
        ("ready state replaces the loading block", all_of("botui/ui/suite/css/desktop/windows-partials/02_window-dot.css", "gb-window-ready", "gb-window-loading")),
        ("body is mounted before the settle pass", all_of("botui/ui/suite/js/window-manager/02_class_core.js", "_injectBodyContent", "_clampWindowIntoView")),
    ],
    3939: [
        ("glass header includes the Chat button", all_of("botui/ui/suite/js/window-manager/03_window_chrome.js", "_glassHeader", "this._chatButton(id)")),
        ("legacy header includes the Chat button", all_of("botui/ui/suite/js/window-manager/03_window_chrome.js", "_legacyHeader", "this._chatButton(id)")),
        ("chat is suppressed inside Chat itself", all_of("botui/ui/suite/js/window-manager/03_window_chrome.js", "=== \"chat\"", "_chatButton")),
    ],
    3945: [
        ("sheet context has formula and range suggestions", all_of("botui/ui/suite/js/entity-chat.js", "sheet: [", "Check the formula references", "Compare the selected columns")),
        ("analytics context separates facts from hypotheses", all_of("botui/ui/suite/js/entity-chat.js", "analytics: [", "Separate facts from hypotheses")),
    ],
    3947: [
        ("project context offers milestone next steps", all_of("botui/ui/suite/js/entity-chat.js", "project: [", "Summarize the selected milestone", "Explain the impact of this delay")),
        ("customer/work contexts are present", all_of("botui/ui/suite/js/entity-chat.js", "tasks: [", "project: [")),
    ],
    3949: [
        ("drive suggestions never move user files", all_of("botui/ui/suite/js/entity-chat.js", "drive: [", "Show a safe organization plan", "without changing files")),
    ],
    3951: [
        ("vibe suggestions explain reviewed changes", all_of("botui/ui/suite/js/entity-chat.js", "vibe: [", "Explain this reviewed change", "Suggest a test description")),
        ("inline suggestions remain explicit and reversible", all_of("botui/ui/suite/js/entity-chat.js", "inline-suggestions-turn-off", "recordUndo")),
    ],
    3969: [
        ("plugins can be filtered by name or capability", all_of("botui/ui/suite/plugins/plugins-workflow.js", "pluginQuery", "data-plugin-functions", "data-plugin-name")),
        ("empty search explains the result", all_of("botui/ui/suite/plugins/plugins-workflow.js", "plugins-find-empty", "No installed plugin or command matches this search.")),
        ("search returns focus to the same control", all_of("botui/ui/suite/plugins/plugins-workflow.js", "plugins-find", ".focus()")),
    ],
    3998: [
        ("table review keeps row selection and edits", all_of("botui/ui/suite/vision/modules/22_table_review_core.js", "selectedRows", "selectRow", "operate")),
        ("export writes only selected rows", all_of("botui/ui/suite/vision/modules/22_table_review_core.js", "selectedRows(table)", "download", "reviewed.csv")),
        ("table review UI mounts after the core", all_of("botui/ui/suite/vision/modules/22_table_review.js", "GBVisionTableReview", "mount")),
    ],
    4002: [
        ("stored OCR comparison keeps two independent results", all_of("botui/ui/suite/vision/modules/23_compare_scans.js", "baseline", "compare")),
        ("comparison module is loaded by Vision", all_of("botui/ui/suite/vision/vision.html", "23_compare_scans.js")),
    ],
    4005: [
        ("named routines persist locally", all_of("botui/ui/suite/timer/timer.js", "gb-timer-routines-v1", "loadRoutines", "saveRoutines")),
        ("a routine can be reused and deleted", all_of("botui/ui/suite/timer/timer.js", "useRoutine", "deleteRoutine")),
        ("timer remains usable without Chat", all_of("botui/ui/suite/timer/timer.js", "Open Chat from the desktop")),
    ],
    4029: [
        ("completed clips are listed after reopening", all_of("botui/ui/suite/video/modules/10_image_to_video.js", "loadHistory", "image-to-video-history-card")),
        ("history search filters by description or template", all_of("botui/ui/suite/video/modules/10_image_to_video.js", "historySearch", "template_id")),
        ("completed clips download without regenerating", all_of("botui/ui/suite/video/modules/10_image_to_video.js", "/download", "Download clip")),
    ],
    4106: [
        ("personal KPI definition carries numerator, denominator and filters", all_of("botui/ui/suite/analytics/analytics-kpis.js", "numerator", "denominator", "team_id", "days", "timezone")),
        ("KPI save posts the definition and target", all_of("botui/ui/suite/analytics/analytics-kpis.js", "endpoint", "saveEditor", "target")),
        ("saved KPIs distinguish pinned and unpinned cards", all_of("botui/ui/suite/analytics/analytics-kpis.js", "pinned", "unpinned")),
    ],
    4119: [
        ("in-page find never navigates", all_of("botui/ui/suite/browser/browser-inline.js", "findInPage", "contentWindow.find")),
        ("find count and empty result are shown", all_of("botui/ui/suite/browser/browser-inline.js", "browser-find-count", "No matches")),
        ("closing find clears the stale highlight", all_of("botui/ui/suite/browser/browser-inline.js", "clearFindForPage", "onPageCancelled")),
    ],
    4142: [
        ("readiness returns 503 with a bounded retry hint", all_of("botserver/src/main_module/readiness.rs", "SERVICE_UNAVAILABLE", "RETRY_AFTER", "no-store")),
        ("desktop boot failure opens a product recovery surface", all_of("botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js", "#4142", "GBDiagnostics.recovery", "Retry ")),
        ("recovery never invents a successful save", all_of("botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js", "partial fetch", "local drafts are unchanged")),
    ],
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--issue", type=int)
    args = parser.parse_args()
    issues = [args.issue] if args.issue else sorted(CHECKS)
    failed = 0
    for issue in issues:
        checks = CHECKS.get(issue)
        if not checks:
            print(f"FAIL #{issue}: no contract registered")
            failed += 1
            continue
        bad = []
        for label, ok in checks:
            if not ok:
                bad.append(label)
        if bad:
            failed += 1
            print(f"FAIL #{issue}: " + "; ".join(bad))
        else:
            print(f"PASS #{issue}: {len(checks)} source-contract checks")
    print(f"RESULT: {'PASS' if not failed else 'FAIL'} issues={len(issues)} failed={failed}")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
