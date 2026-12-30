# Paper

Paper is the workspace writing app. The sidebar lists, searches and opens the
signed-in user's Drive documents under `users/{owner}/papers/`; new notes and
templates start in the editor, autosave and explicit Save write the document
plus its metadata sidecar, and previous revisions stay in the version history.
The editor keeps a local draft when a write fails and marks the destination as
local until a retry succeeds.

## Version history

The toolbar **Version history** button opens a modal that lists saved revisions
for the open document. Selecting a revision previews it; **Restore this version**
writes it back through the normal save path and refreshes the editor and list.
Unsaved documents explain that they must be saved first, empty history says no
versions exist yet, and load or restore failures stay in the modal status
region with localized error text. Deleting a document removes its current copy,
metadata, named copies and history.

## Export and AI

Export supports PDF, Word (`.docx`), Markdown, HTML and plain text through the
owner-scoped export routes. Exporting without a saved open document keeps the
honest "save first" validation instead of producing an empty file. The AI panel
offers Summarize, Expand, Improve, Simplify, tone, translate and custom-prompt
actions over selected text; missing selection and missing custom-prompt validation
stay localized. Provider failures and HTTP 402/429 quota responses are shown as
localized quota or availability messages rather than raw API error codes.

## API routes

Paper routes live in `botpaper` under `/api/ui/paper/`. Dynamic routes use Axum
0.7 `:param` placeholders: `/api/ui/paper/:id` for document load,
`/api/ui/paper/history/:id`, `/api/ui/paper/version/:id/:version`,
`/api/ui/paper/restore/:id/:version` and `/api/ui/paper/delete/:id`. Static
routes such as list, search, save, autosave, new, templates, AI and export share
the same router. Unauthenticated API callers keep the honest `401` refusal.

## Sample data

When demo seeding is enabled (`GB_ALLOW_SAMPLEDATA=1`), the sample tenant boot
calls the deterministic Paper fixture for the sample user. It writes two current
documents, one named copy and their `metadata.json` sidecars plus two version
history snapshots under `users/{sample-user}/papers/`. Ids are derived from the
sample tenant, branch and key, reruns leave existing objects untouched, and the
fixture contains only localized demo text with no PII, secrets, outbound calls
or paid model calls.
