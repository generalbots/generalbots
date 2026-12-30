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
routes such as list, search, save, autosave, new, templates, AI, export and the
authenticated fixture seed share the same router. Unauthenticated API callers
keep the honest `401` refusal.

The editor treats saved content as HTML when any real tag is present, including
rich documents that begin with a bare text node followed by markup
(`Heading<div>...</div>`); loaded markup is sanitized with the shared sanitizer
and bare text is wrapped into paragraphs, while genuinely plain text stays
escaped.

## Sample data

`POST /api/ui/paper/fixture` is the release-safe authenticated fixture path. It
uses the verified caller owner, resolves the caller branch (or an optional
sanitized `branch_id` query), and localizes copy from `locale` or
`Accept-Language`. It writes two current documents, one named copy and their
`metadata.json` sidecars plus two version history snapshots under
`users/{owner}/papers/`; reruns leave existing objects untouched, do not
duplicate documents, and foreign owners remain isolated. The same fixture also
runs at boot for the sample tenant when demo seeding is enabled
(`GB_ALLOW_SAMPLEDATA=1`). The fixture contains only localized demo text with
no PII, secrets, outbound calls or paid model calls.
