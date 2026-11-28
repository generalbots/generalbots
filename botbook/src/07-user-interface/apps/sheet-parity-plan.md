# Sheet — Desktop Spreadsheet Parity Plan 🟡 PREVIEW

<img src="../../assets/guides/desktop-map.svg" alt="Where the Sheets app fits in the General Bots desktop">

> **Not a launcher app.** This is the build plan for the Sheet app, tracked in the issue tracker.

<!-- botbook:not-an-app reason="build plan for the Sheet app, tracked in the issue tracker" -->

## What it is

Sheet Parity Plan tracks what is missing from the desktop spreadsheet and the order in which the gaps are being fixed; it is not a launcher app.

## Open it

There is no tile for a plan page. Open the shipped app [Sheets](./sheet.md) from the launcher, and read the tracked gaps under the issues linked below.

## Do this

| What to check | Where |
|---|---|
| The shipped app | [Sheets](./sheet.md) |
| The tracking issue | [generalbots/generalbots#780](https://github.com/generalbots/generalbots/issues/780) |
| Follow-up issues | [#781](https://github.com/generalbots/generalbots/issues/781), [#782](https://github.com/generalbots/generalbots/issues/782), [#783](https://github.com/generalbots/generalbots/issues/783), [#784](https://github.com/generalbots/generalbots/issues/784), [#785](https://github.com/generalbots/generalbots/issues/785), [#786](https://github.com/generalbots/generalbots/issues/786), [#787](https://github.com/generalbots/generalbots/issues/787), [#788](https://github.com/generalbots/generalbots/issues/788), [#789](https://github.com/generalbots/generalbots/issues/789), [#790](https://github.com/generalbots/generalbots/issues/790), [#791](https://github.com/generalbots/generalbots/issues/791), [#792](https://github.com/generalbots/generalbots/issues/792) |
| The API surface | [Sheets API](../../08-rest-api-tools/sheets-api.md) |
| Cache behavior | [AI Sheet Cache](../../03-knowledge-ai/ai-sheet-cache.md) |
| Format preservation | [Office fidelity contract](./office-fidelity.md) |
| Suite overview | [Suite apps](./README.md) |

1. Open [Sheets](./sheet.md) and check the behavior you need against the app page.
2. Follow the tracking issue for the current state of a gap; plans live in issues, not in the book.
3. Use the [Sheets API](../../08-rest-api-tools/sheets-api.md) when working on the endpoints directly.

## Limits

- This is a plan, not a shipped surface: it has no catalogue entry, launcher tile or UI module.
- A spreadsheet that is almost right can show a wrong number as a right one; trust the shipped app page and the issue state rather than an older progress note.

## Related

- [Suite apps](./README.md)
- [Sheets](./sheet.md)
- [Sheets API](../../08-rest-api-tools/sheets-api.md)
- [AI Sheet Cache](../../03-knowledge-ai/ai-sheet-cache.md)
