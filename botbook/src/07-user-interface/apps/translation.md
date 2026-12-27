# Translation 🟢 GA

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/translation-screen.svg" alt="Translation Interface Screen" width="960" height="600"></div></figure>

Translation is the workspace for turning text into another product language:
create a draft, translate it segment by segment, review and correct the result,
then approve a version that can be exported or restored later.

## The two axes

A draft has a **review state** (draft, in review, approved) and a **run state**
(not started, running, done, failed, cancelled). They are independent: a draft
can be approved while a later run is still going, and a failed run leaves the
previous approved version untouched.

## What it does

| Capability | Detail |
|---|---|
| **New draft** | Title, source text, source and target language, strategy, mode and glossaries |
| **Detect language** | Calls the detection route and fills the source language with its confidence |
| **Fast / Faithful** | Fast translates in one pass; Faithful enforces the selected glossary on every segment |
| **Glossaries** | Create one from `source = target` lines and attach any number to a draft |
| **Translate** | Segments the draft and translates pending segments, charging the caller's budget |
| **Review** | Edit a target segment in place; source and target stay aligned side by side, and a glossary difference can be resolved from its own row; the glossary pass runs again on the edit |
| **Approve** | Freezes the current segments into a numbered, restorable version with an audit note |
| **Versions** | List approved versions and restore an earlier one as a new version |
| **Export** | Download the reviewed result as CSV or plain text |

The review header shows the draft's language direction and, while pending
segments remain, an estimate of the tokens the next paid run will spend. The
estimate updates as segments stream in.

## Budget and failure

`GET /api/translation/budget` reports the cap, today's spend and what is left;
a run that reaches the cap stops with `translation_budget_exceeded` rather than
charging past it. Streaming and non-streaming runs both charge the draft and
the caller's daily spend ledger, including a run that stops after persisting
some segments. Cancelling a stream stops it before the next segment is written
back and leaves the cancelled state intact. Approving or restoring a draft that
is not the caller's answers like a missing draft (`404
translation_not_found`) and never writes a version. Failures carry a
machine-readable code (`translation_glossary_required`, `translation_not_found`,
`translation_unauthenticated`, and the run refusal codes) so the panel can show
the reason rather than a generic error.

The full route list is in the generated
[API / translation](../../08-rest-api-tools/generated/api-translation.md) table;
the workspace UI lives in `botui/ui/suite/translation/`.

## Opening it

Translation is part of the default product profile. Open **Translation** from
the app menu or the Start menu.

## Limits

- The panel accepts text; it does not attach a document body.
- Faithful mode needs at least one glossary term.
- A run is scoped to the authenticated caller; another user's draft answers
  exactly like a missing one.

## See Also

- [i18n Client Runtime](../i18n/client.md) - `gbT` and the `data-i18n` attributes
- [Docs](./docs.md) - The documents being translated
- [Apps overview](./) - Stability classification for the whole suite
