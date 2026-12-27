## Summary

<!-- What changed, which issue/slice it closes, and why. -->

- Issue: Refs # <!-- or Fixes # when the mentor confirms closure -->
- WoC 6.0 area (if applicable): <!-- Chat/Drive, Office Apps, Business Apps, Utility Apps, Vibe, Channels & Integrations, Architecture, Cloud/SaaS -->

## Slice / MVP

<!-- One issue = one slice. Describe the behavior before/after and the scope boundary. -->

## Verification

- [ ] Focused tests/checks run (list commands and results):
- [ ] `git diff --check` clean
- [ ] UI changes include screenshots (redacted, not committed)
- [ ] Browser/CDP UAT evidence recorded for web-facing changes (no Playwright/Puppeteer/Selenium)

Commands/output:

```text
...
```

## AGENTS.md checklist

- [ ] Read `AGENTS.md`; no production `unwrap()` / `expect()`, no `#[allow()]` suppressions, no CDN assets
- [ ] Source files kept under 450 lines
- [ ] New/changed user-facing strings localized in all 10 locale catalogs
- [ ] Tests and fixtures are deterministic, tenant/branch-scoped and offline-safe (no secrets/PII/paid calls)
- [ ] Documentation updated in the separate [BotBook](https://github.com/generalbots/botbook) repository where behavior changed
- [ ] Explicit paths only — no `git add -A`, no force-push, no direct push to `main`; PR opened from a topic branch in `generalbots/generalbots` (direct repo access)
