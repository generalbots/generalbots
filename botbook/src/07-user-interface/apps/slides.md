# Slides 🟢 GA

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/slides-screen.svg" alt="Slides editor screen" width="960" height="600"></div></figure>

> **Supported.** Slides is in the supported catalogue and covered by the product matrix. Native PPTX authoring round-trip and the local-only workspaces below are still explicitly labelled not implemented.

Slides is the suite's presentation editor: a canvas of slides with shape and media tools, a presenter mode with audience engagement, and version history.

## What the shipped editor exposes

Verified from the app's own toolbar and module layout (`botui/ui/suite/slides/`).

### Building slides

| Capability | Notes |
|---|---|
| New Slide | Add a slide to the deck |
| Charts (native authoring) | A local **Charts** workspace adds native chart authoring over a deck-scoped data model. Chart types cover clustered and stacked column/bar, line, area, pie, donut, scatter, bubble, combo with a secondary axis and waterfall, each drawn as SVG from the same model. Styling comes from theme tokens with per-series overrides, plus trendlines, error bars, data labels and gridlines as toggles. A chart can link to a named Sheet range (for example `Sheet1!A1:C12`) with refresh-on-open or explicit refresh, a refresh timestamp and a visible STALE indicator when the source changes; the range matrix maps to categories and series columns. Alt text is exposed as `aria-label`, an optional data-table view lists the underlying values, a colour-blind-safe pattern option is available and a contrast check warns on low-contrast series colours. A focus-trapped editor handles create, edit, duplicate and delete with a data grid, type picker, styling panel and live preview. All data is deck-scoped browser storage labelled local-only: native PPTX chart parts, embedded workbooks, vector PDF export, PowerPoint round-trip, real Sheet fetches and deck-JSON persistence are not implemented |
| Masters and brand kit | A local **masters** workspace adds a three-level cascade (master → layout → slide) with an effective-style inspector that shows which level each value inherits from or overrides. Theme tokens (dk1/lt1/dk2/lt2, accent1–6, major/minor fonts, effects) are referenced by default; a layout editor creates, renames and duplicates layouts with nine placeholder roles, per-layout geometry, background, footer and number. A theme or layout can be applied to a selection or all slides while preserving explicit overrides, with a before/after affected-slide preview — changing a master token updates only non-overriding slides. A brand kit holds approved fonts, palette and logo with a warn/block lock against off-brand content, plus a local versioned template library. A quality review scans the rendered deck's text and images against the master placeholders for overflow, collisions, low contrast, unapproved fonts, missing media and alignment drift, reports each finding with ignore and a reversible geometry suggestion, and reads deck content from the slide rail and live canvas instead of a separate model. All data is deck-scoped browser storage labelled "Local only — not saved to the server": real PPTX slideMaster/slideLayout/theme parts, PPTX import and server persistence are not implemented |
| Master Slide | Define the shared layout slides inherit from |
| Add Text / Image | Text boxes and pictures |
| Add Shape | Includes rectangle, circle and triangle insert tools |
| Add Table / Add Chart | Tabular and data visualisation content |
| Rotation | Rotate elements by degrees, with a reset |
| Format toolbar | Bold and Italic toggle the selected text element — or the element that owns a collapsed caret while its text is being edited. `aria-pressed` is read from the element on every selection change and after Undo/Redo, and one activation sends one `font_weight`/`font_style` update and records one undo entry, so a second click restores normal instead of leaving a conflicting write (`botui/ui/suite/slides/modules/08_toolbar.js`). The server merges the value into the element's style and renders it back into the slide markup (`botserver/crates/botslides/src/handlers/slides/element_ops.rs`, `botserver/crates/botslides/src/ui_fragments/sidebars.rs`) |
| Theme / Background / Transition / Animation | Presentation styling |
| Notes | Speaker notes per slide. An AI reply that proposes notes shows them for review with the current notes; nothing is written until **Apply**, and **Undo** restores the previous text. If the deck or slide changed after the proposal arrived, **Apply** is refused and asks for a fresh reply instead of writing to the moved slide |
| Duplicate / Delete | Buttons on each thumbnail in the slide rail |
| Reorder slides | Toolbar sorter: drag or use ↑/↓, then Save writes the deck order |
| Save / write-back | A deck opened from Drive is saved back to that object when its package can be patched, and a rebuilt deck goes to a `<name>.gbslides.pptx` sibling instead of replacing the source; a destination that cannot be re-authorized is refused with `source_not_writable` (`botserver/crates/botslides/src/handlers/presentations/save_target.rs`). The save response and the export headers report the patch counters and any refusal code |
| Patch fidelity | Text, speaker notes, table cells, shape geometry, run formatting (bold, italic, size, colour, font and paragraph alignment) and slide add/delete/reorder are patched into the opened package, and every part nobody edited keeps its bytes (`botserver/crates/botslides/src/pptx/preserve.rs`, `pptx/surgery.rs`, `ooxml/format_patch.rs`). Shape add/remove and table row/column add/remove are patched too, in the same single pass: the new shape clones an ungrouped shape's frame and takes a fresh `p:cNvPr/@id`, and the table grid is rebuilt from cloned rows and cells (`pptx/shape_plan.rs`, `pptx/table_plan.rs`, `ooxml/structure.rs`). A picture, chart, smart-art or table added to a slide, a moved group, a new slide that needs media, `shape_insert_unanchored` and `table_grid_merged` are refused with a typed warning, and the source is left untouched (`pptx/planning.rs`) |
| Insert hub | Searchable insert dialog with live preview and Drive media, opened from the Insert button. The server-rendered Insert button and its per-type forms submit through `/suite/slides/forms/insert-apply`, so an insert lands and repaints the slide even before the dialog module adopts the button; a dropped insert card, Drive file or plain text is placed at the pointer. On a phone-width sheet the text, table and media fields open in one scrolling pane above the item grid with 44px targets, the pane is scrolled into view when a card is chosen, and a cleared table dimension is refused with the expected range instead of silently inserting 3 × 3. A Reuse-from-deck load is bound to the tab that started it: a delayed failure stays there with a Retry, an empty deck reads differently from an unavailable one, and a reply for a closed or abandoned dialog is ignored |
| Animation timeline | Per-slide effect list with entrance, emphasis and exit effects, motion paths, paragraph builds, start triggers and a build scrubber. Reduced motion — from the OS setting or the deck flag — shows final states immediately, and a failed effect never blocks advancing |
| Transitions gallery | Duration, direction, easing and advance settings, with apply-to-all and per-slide overrides. Effects, their playback order and the slide transition are saved into the deck (`SlideElement.animations`, `Slide.transition_config`) and restored when the deck is opened in another browser; an unsaved draft stays in browser storage. PDF and PPTX export do not include animation timing, and the export menu says so before download |
| Review menu | Outline view (editable title/bullet hierarchy with promote/demote, drag and keyboard reorder, paste-bullets from Word), deck-wide find/replace across text, tables, charts and notes with per-match review and undoable replace-all, sections, bulk slide actions, a notes workspace, an accessibility panel for missing alt text and a deck-properties dialog. All review metadata is labelled local-only and stored in the browser; no server persistence exists yet |
| Diagram editor | The **Diagrams** toolbar button opens a local-only editor with six auto-layout presets (process, cycle, hierarchy, org chart, matrix, pyramid, list) whose nodes reflow on add, remove, promote and demote; a flowchart mode with shape ports and orthogonal connectors that follow node moves; a local CSV/paste org chart from name/title/reports-to rows with cycle-safe hierarchy; and 16 searchable vendored SVG icons. Diagrams live in a deck-scoped browser layer that never writes slide elements or the server. PPTX native shape/connector export and a guide/snap system are not implemented |
| Table and media editing | A toolbar button opens local authoring for tables and media. Tables can be edited on the canvas — cell text, row/column insert and delete, merge/split, a header row, banded rows, borders, padding, alignment and column widths — with each edit kept as one undoable step and the table markup left valid. A media browser inserts images, video and audio from Drive, upload or URL with a thumbnail and duration, and media controls cover trim start/end, poster frame, autoplay/loop/mute and volume with a present-mode preview. WebVTT captions, a transcript panel and caption styling are supported, and an accessible-export check flags media missing captions or alt text. Alt text is required for posters and autoplay-with-sound is off by default. Structured tables and caption/poster/alt metadata are labelled "Local only — not saved to the server" and kept in deck-scoped browser storage: the server cannot round-trip them, and native PPTX `a:tbl` and media-relationship export are not implemented |
| Object model | The **Objects** toolbar button opens a local canvas layer with shift-click and rubber-band multi-select, keyboard nudge, select-all and a selection-aware toolbar. Nested group/ungroup, z-order, lock and hide are each one undoable step; align/distribute/space-evenly works with smart guides, a grid, rulers and snapping toggles. Connectors stay attached when either endpoint moves, and a freeform pen, line/arrow styles, reversible non-destructive crop and mask-to-shape, replace image, hyperlink and alt-text/decorative marking are available. Undo/redo covers multi-object operations, and slide-size presets (16:9, 4:3, A4, custom) proportionally rescale positions with a warning before committing. Objects live in a deck-scoped browser layer labelled "Local only — not saved to the server": the server-persisting slide element flow is untouched, and PPTX round-trip is not implemented |
| Audience and analytics | A local **Audience and analytics** workspace adds share-link engagement and audience interaction. Analytics computed from a deterministic viewer-event fixture show views, unique viewers, first/last view, per-slide dwell and drop-off, completion rate and privacy-safe device/region buckets, with CSV export. Audience Q&A supports submit, upvote, an approve/reject moderation queue and an answered archive under an attributable-or-anonymous policy. Polls move through draft/live/closed with simulated live results and response export. Follow-along tracks the presenter's slide with a reconnect simulation, and a console panel shows elapsed time, question count, poll status and devices together. A retention/anonymisation option strips personal data from exports. All data is deck-scoped browser storage under `gb-slides-analytics:<deckId>` and labelled "Local only — not saved to the server": real telemetry, live transport, multi-device sync and server persistence are not implemented |
| Delivery tools | A local delivery workspace adds a presenter console (current/next slide previews, elapsed timer, speaker notes and a "no audience window connected" indicator), named custom shows with an explicit play order and return-to-deck, sections with jump navigation, a captions on/off toggle with a style preview, rehearsal mode with per-slide targets and an over/under summary, 1/2/4/6-per-page handout previews, and a local recording indicator with a live clock that resumes on reload. All data is deck-scoped browser storage and explicitly local-only: no real media capture, audience or second-display sync, speech recognition, PDF/PPTX export or server persistence is implemented |

Generated slide inserts pause at the first failed save. Retrying resumes with
that slide and then submits the remaining slides in order. The progress bar
reports saved slides and lets the user stop the remaining inserts. A failure
notification offers Retry. The server uses the
stored predecessor to place each continuation, so another batch can write to
the same deck without splitting the generated sequence. Slides replicas
coordinate deck updates through their shared PostgreSQL database.

### Presenting

| Capability | Notes |
|---|---|
| Present / stop presenting | Enter and leave presentation mode |
| **Presenter View** | The presenter's own screen, showing what the audience does not see |
| **Laser pointer** | Point at content without changing it |
| Export | Toolbar Export menu: PPTX, ODP (complete ODF package), HTML, SVG (first slide), Markdown and JSON |

Slides downloads share a memory budget with Office imports and exports. When
Office is busy, the export API returns a retryable response. A deck that
exceeds the available budget needs a smaller export. For PNG, reduce the
requested image width.

### Audience engagement

| Capability | Notes |
|---|---|
| **Questions & answers** | Attendees ask questions; the presenter marks them answered or reopens them |
| Comments | Annotations attached to an element on a slide |
| Collaborators & follow | Who is in the deck, and following their position |
| Sharing | A deck shared through the collab dialog loads from the owner's namespace after an explicit grant; `editor` may write, while `viewer`/`commenter` are read-only |
| Activity log / Version history | What changed, and the ability to go back |

## What changed in this page

Earlier revisions listed a precise feature matrix — named themes such as *Professional*, *Creative*, *Academic*, a fixed transition list, and "upload your own template" — presented as finished behaviour. Those specifics could not be verified against the shipped editor, so they have been replaced with the capability list above, which is taken from the actual toolbar and module layout.

## Opening it

Slides is a **preview** application and is additionally gated behind Preview mode as an in-test app. Turn on the **Preview** switch in the left sidebar, then open **Slides** from the app menu.

## A caution for real use

Presenting from an in-test editor carries a specific kind of risk: the failure is public. If the deck matters, rehearse it in the room and have an export as a fallback. [Export](#presenting) exists for exactly this reason.

## See Also

- [Docs](./docs.md) - Documents (in test)
- [Sheets](./sheet.md) - Spreadsheets, the most advanced preview app
- [Office fidelity contract](./office-fidelity.md) - What a save preserves in DOCX/PPTX/XLSX
- [Meet](./meet.md) - Running the meeting around the presentation
- [Apps overview](./) - Stability classification for the whole suite
