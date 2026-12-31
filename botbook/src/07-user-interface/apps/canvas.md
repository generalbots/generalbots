# Canvas

Start a drawing with the shape, text, arrow and connector tools. Give the board
a name and choose **Save Version**. The first version creates a server board.
**Save** for a Drive or project drawing uses its own file workflow.

## Open and edit a board

Choose **Open board** and select a name. Canvas opens the latest saved version,
including an intentionally empty version. Boards without versions open from
their stored elements. A link such as `app://canvas?canvas_id=<board UUID>`
opens the same board. Save your work before switching boards.

Select several objects and choose **Group**. Use the Layers panel to hide or
lock a layer, or bring a selection forward. **Save Version** records the
drawing order, groups, element locks and layer settings for layers in use.
Reopen the board to check the saved version.

## Collaboration and comments

Open the same server board in two signed-in sessions. Connected editors can
exchange drawing updates. Use **Save Version** for a durable snapshot.
Simultaneous edits replace the drawing as a whole. Use **Comments** to read,
add or resolve feedback. Owners and editors can save versions and change
comments. A denied save leaves the drawing available locally.

Board access uses the authenticated organization and workspace branch and
the active default bot for that branch. An organization-only session needs
one unambiguous active branch. A drawing can still be edited locally when
the server board list is unavailable.

## Sample board and SVG

When the Canvas sample fixture is installed, **Product Roadmap Board** includes
five elements, an initial version and a review comment. An editor grant is
included only when the sample editor is an active member during setup.
A single-user sample needs no extra account.

For an import example, download [the roadmap SVG](/suite/canvas/fixtures/product-roadmap.svg).
Choose **Import SVG** on a blank drawing. The two shapes, two quarter labels
and line are editable. Use **Export** and select SVG to download the drawing.
Unsupported SVG features can appear as a background image instead of editable
objects. Save a version before replacing a drawing with an import.

## Designer

Open **Designer** from the office app switcher to edit a BASIC dialog as a
node graph. Use **Open Dialog** to choose a built-in template, a saved dialog,
or a `.gbdialog` script in the active bot folder. **Save** stores the graph and
generated BASIC source. **Validate** reports source errors and warnings.
**Export** downloads a `.bas` file. **Deploy** validates and writes the dialog
under the active bot's `.gbdialog/` folder. **History** lists saved and deployed
versions and restores a selected snapshot.

The **Load sample data** action is available only in a sample workspace. It
seeds the Designer's deterministic dialog, templates and change snapshots for
the active sample branch. Repeating it does not duplicate the fixture. Saved
dialogs and history are scoped by the active bot and branch. Bot-folder scripts
use the authenticated Drive bucket and `.gbdialog/` path. Validation and
deployment failures are shown in the Designer status area, including denied
deployment and unavailable storage.

`DELETE /api/ui/designer/dialogs/:id` removes a saved dialog and its
branch-scoped history for the authenticated caller's verified workspace.
