# Chapter Verification Checklist — September 2026 sweep

This page records how to verify a BotBook change with published links, generated tables and browser evidence before it is submitted.

![The four BotBook guides: verification applies to all of them.](./assets/guides/guide-map.svg)

1. Change only the pages you own.
2. Run the guards from the repository root.
3. Record browser evidence for a live claim; a source scan is not a pass.
4. Report the command output with the changed paths.

## Generated numbers — do not hand-edit

Counts and generated tables come from the repository. Regenerate them with the scripts named in [Help — Desktop guide](./desktop/08-help.md) and in the [Developer reference](./dev/08-reference.md); never copy a number from an older page. The authorities are `botbook/src/SUMMARY.md` for published pages, `botserver/src/apps/registry/` for apps and `botserver/3rdparty.toml` for component versions.

## Live acceptance gates (not claimable offline)

A live gate needs one browser tab per case, one message at a time, and a screenshot per case under `/tmp/`. A green offline scan, a source review or a chat transcript alone is not evidence. Current status and run tables belong in the tracking issue, not on this page.

### Per-capability-app case template

| Field | Value |
|---|---|
| App / scenario id | `<app-id>` or `<SCENARIO-ID>` |
| Phrase sent verbatim | … |
| Session / conversation id | … |
| Screenshot path | `/tmp/opencode/uat<issue>_case<k>.png` |
| Verdict | PASS / FAIL / BLOCKED, filled only with evidence |

### Per-criterion evidence table (required in the closing comment)

| Criterion | Observed evidence | Verdict |
|---|---|---|
| … | Screenshot path, console output, network capture or command output | PASS / FAIL |

"Looks correct" is not evidence. Name the artifact that proves each row.

### Gate #2178 criteria (all six per case)

1. Open the case in the live desktop app with its own tab.
2. Send the phrase verbatim, one message at a time.
3. Capture the window state, the chat reply and any console error.
4. Record the latency and the screenshot path.
5. Mark PASS only when every criterion in the tracking issue is met with evidence.

### Gate #2031 criteria

1. Send each phrase exactly as written.
2. Record PASS or FAIL for each step, with a screenshot for a failure.
3. Keep a vertical red while any of its scenarios is open or failed.
4. Record the build, browser and desktop or remote environment for the run.

### Screenshot and evidence conventions

- Screenshots go under `/tmp/`, never in the repository.
- One short CDP script performs one action, prints state and stops.
- Re-locate the tab at the start of each script; do not close a tab another active case owns.
- A retry after a slow response is a new observation, not a carry-over verdict.

### Evidence standard used to close issues (browser UAT loop)

- A per-criterion table with the observed artifact for every row.
- Verbatim API output from the running stack, quoted rather than paraphrased.
- Screenshot paths under `/tmp/opencode/` referenced from the matching row.
- A simulated response labelled as a simulation; it is not a live PASS.
- A missing or injected artifact is FAIL or BLOCKED, not an exemption.

## Guards (must pass before any botbook commit)

Run from the repository root:

```bash
python3 scripts/botbook_guards.py --check        # links, anchors, versions, ports
python3 scripts/botbook_guards.py --self-test    # guard catches injected defects
python3 scripts/gen_catalogs.py --check          # connectors and skills
python3 scripts/gen_api_reference.py --check     # REST and WebSocket routes
python3 scripts/gen_schema_reference.py --check  # schema and migrations
python3 scripts/gen_basic_reference.py --check   # BASIC keyword registrations
```

The guard allowlist may only shrink; do not add a row to silence a new violation. An empty summary page fails the chapter check. A relative link must resolve to a page in `SUMMARY.md` and to a real heading.

## Related

- [Help — Desktop guide](./desktop/08-help.md)
- [End-to-End Testing](./12-ecosystem-reference/e2e-testing.md)
- [Developer reference](./dev/08-reference.md)
