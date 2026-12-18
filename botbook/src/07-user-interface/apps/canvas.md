# Canvas 🟡 PREVIEW - Whiteboard

> **Collaborative visual workspace**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/canvas-screen.svg" alt="Canvas Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Canvas is the collaborative whiteboard in General Bots Suite. Draw diagrams, create flowcharts, sketch ideas, and collaborate in real time with your team. Use drawing tools, shapes, text, and layers to build visual representations of complex concepts and systems.

---

## Features

Each Canvas window keeps its own drawing, selection and undo history. Click the drawing before pressing Delete to remove selected, unlocked objects. When the title or a prompt has focus, editing shortcuts apply to its text. Use Undo in the drawing to restore a deleted object.

### Tools

Drag an arrow from its tail to its tip. The exported SVG keeps the arrowhead at the release point and preserves curved connectors.

| Tool | Description |
|------|-------------|
| Select | Move, resize, rotate elements |
| Pen | Freehand drawing |
| Rectangle | Draw rectangles and squares |
| Ellipse | Draw circles and ovals |
| Line | Draw straight lines |
| Arrow | Draw arrows for flowcharts |
| Text | Click the drawing, enter a label and press Enter. Escape dismisses the prompt without adding an object. Undo restores the previous drawing, even for the first label. |
| Eraser | Remove elements |

### Colors

| Option | Description |
|--------|-------------|
| Palette | Predefined color palette |
| Custom | Full RGB color picker |
| Opacity | Transparency control |
| Fill | Shape fill color |
| Stroke | Outline/border color |
| Width | Line thickness |

### Layers

| Action | Description |
|--------|-------------|
| Add Layer | Create new layer |
| Delete Layer | Remove layer |
| Reorder | Change layer stacking |
| Visibility | Toggle layer visibility |
| Lock | Prevent edits to layer |
| Rename | Label layers for clarity |

### Selection, snapping and grouping

Clicking a grouped element selects the whole group; Shift-click adds or removes
a group from the selection. A drag moves the whole selection, and the union box
of that selection is what snaps — to the visible viewport edges, to visible
elements, and to equal gaps. The tolerance is six screen pixels, converted to
world units with the current zoom, so the same gesture snaps the same way at
10% and at 500%, on a panned canvas as well as at the origin.

A drag previews the original boxes and a group outline. Escape cancels it and
restores the exact coordinates. One completed drag is one undo step; undo and
redo keep the selection, rotation, connectors and layer order.

Hidden layers are not drawn, hit-tested or used as snap targets. A locked layer
or element stays selectable but refuses moves, resizes and deletes; the inline
selection note explains why. The layer list selects the exact element by id,
independent of zoom and pan, and returns keyboard focus to the row that
replaced the re-rendered one. The numeric X and Y fields move the whole
selection, and the arrow keys nudge it by 1 px (Shift: 10 px).

### Export

| Format | Description |
|--------|-------------|
| PNG | Raster image export |
| SVG | Vector scalable export |
| PDF | High-quality document |
| JSON | Editable board data |

Tool-drawn lines and arrows export as `<line>` from their bounding box, so
SVG output never contains undefined coordinates.

### Round-trip and SVG import

Boards saved as `project.draw` keep, per element, the full geometry and
styling — `x1..y2`, `points`, `stroke`, `fill`, `strokeWidth`, `fontSize` and
the image source — so reopening a board reproduces ellipses, lines,
polylines, text and images instead of collapsing them to rectangles.

Importing an SVG converts supported shapes (`rect`, `circle`, `ellipse`,
`line`, `text`, `polyline`, `polygon`) into editable canvas elements; a line
keeps both its endpoints and its bounding box, and polylines/polygons are
imported as freehand strokes. SVGs that rely on gradients, filters or
patterns (referenced through `url(#…)`) cannot be represented by the canvas
fill/stroke model and are kept as the canvas background instead.

### Stored board format

Canvas saves text as UTF-8 so accented labels, emoji and non-Latin scripts survive reopening. If a new drawing downloads locally, keep the downloaded file until you have a confirmed Drive copy.

A saved board is the Drive `project.draw`/`.draw` document. Version 3 keeps
the same values as version 2 but stores them under the short keys documented
in `botui/ui/suite/canvas/modules/00_draw_codec.js`: `i` (id), `t` (numeric
type code), `x`/`y`, `w`/`h`, `a`/`b`/`c`/`d` (line endpoints), `s`/`f`
(stroke/fill), `k` (stroke width), `r` (rotation), `o` (opacity), `z` (font
size), `e` (text), `p` (flat path points), `m` (image source) and `l`
(layer). The document also carries `layers` (id, name, hidden, locked, in
stacking order) and `activeLayerId`, so reopening a board keeps the same layer
list. Per-element extras such as `group` and `locked` are kept under `"$x"`
because they are not one of the short keys. Unknown fields are kept under
`"$x"`, so loading and saving a document never drops a value the codec does not
recognise. Numbers are passed through unchanged; `NaN`, the infinities and
negative zero use the sentinels `"~nan"`, `"~inf"`, `"~-inf"` and `"~-0"`.

Loading accepts version 2 and version 3 and keeps the in-memory element shape
(`type` label, `width`, `height`, `strokeWidth`, `points` as `{x, y}` objects).
The next save writes version 3, so a board migrates in place without a
precision loss or a coordinate rewrite.

The server-side `canvas_elements` table applies the same idea to its typed
rows: the element type is the `smallint` code from
`ElementType::code()` (`botserver/crates/botcanvas/src/models.rs`) and the
JSONB property keys use the compact codes in
`botserver/crates/botcanvas/src/properties_codec.rs`. Geometry columns stay
`DOUBLE PRECISION`; migration
`botserver/migrations/6.9.46-canvas-element-storage` is reversible. The legacy
`whiteboard_elements` table stores its `ShapeType` label as the same kind of
small integer code, with the original label preserved for the down migration.

### Collaborate

| Feature | Description |
|---------|-------------|
| Real-time | Multiple users editing simultaneously |
| Cursor View | See other users' cursors |
| Presence | Active collaborator list |
| History | View edit history |
| Permissions | View/edit access control |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `V` | Select tool |
| `P` | Pen tool |
| `R` | Rectangle tool |
| `E` | Ellipse tool |
| `L` | Line tool |
| `A` | Arrow tool |
| `T` | Text tool |
| `X` | Eraser tool |
| `Ctrl+Z` | Undo |
| `Ctrl+Y` | Redo |
| `Ctrl+A` | Select all |
| `Ctrl+G` | Group selected elements |
| `Ctrl+Shift+G` | Ungroup elements |
| Arrow keys | Nudge the selection by 1 px |
| `Shift`+Arrow keys | Nudge the selection by 10 px |
| `Escape` | Cancel the current drag and restore its coordinates |
| `Delete` | Delete selected |
| `Ctrl+S` | Save board |

---

## Canvas via Chat

A drawing produced in chat is previewed element by element while the model is
still writing it, and **Open in Canvas** hands the current SVG to this app: the
drawing lands in the background layer, the canvas name becomes *Chat drawing*,
and the interactive layer on top stays editable. If the Canvas window is closed,
the action opens it first and then delivers the drawing, so a chart or scene
never has to be regenerated to be edited.

### Creating a Flowchart

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a flowchart for user registration</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📊 I've created a flowchart: <strong>User Registration Flow</strong></p>
      <p>Elements added:</p>
      <p>1. Start (oval)</p>
      <p>2. Enter Email (rectangle)</p>
      <p>3. Validate Email (diamond)</p>
      <p>4. Send Verification (rectangle)</p>
      <p>5. Verify Code (diamond)</p>
      <p>6. Complete Registration (rectangle)</p>
      <p>7. End (oval)</p>
      <p>[Open in Canvas] [Edit via Chat] [Export as PNG]</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Drawing a System Diagram

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Draw a system diagram showing BotServer connecting to PostgreSQL and Valkey</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📐 System diagram created:</p>
      <p>• BotServer (rectangle) — center</p>
      <p>• PostgreSQL (cylinder) — left, connected with arrow</p>
      <p>• Valkey (cylinder) — right, connected with arrow</p>
      <p>• Arrows labeled: "queries" and "cache"</p>
      <p>[Edit Elements] [Add More Components] [Export]</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### Adding Text Labels

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Add a title "System Architecture" to the diagram</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Added text label: <strong>"System Architecture"</strong></p>
      <p>Position: Top center of the canvas</p>
      <p>Font size: 24px, Bold</p>
      <p>[Edit Text] [Change Style] [Move]</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/canvas` | GET | List all boards |
| `/api/canvas` | POST | Create new board |
| `/api/canvas/:id` | GET | Get board data |
| `/api/canvas/:id` | PATCH | Update board |
| `/api/canvas/:id` | DELETE | Delete board |
| `/api/canvas/:id/elements` | POST | Add element |
| `/api/canvas/:id/elements/:el_id` | PATCH | Update element |
| `/api/canvas/:id/elements/:el_id` | DELETE | Delete element |
| `/api/canvas/:id/layers` | GET | Get layers |
| `/api/canvas/:id/layers` | POST | Create layer |
| `/api/canvas/:id/export` | GET | Export board |
| `/api/canvas/:id/collaborators` | GET | Get collaborators |
| `/api/canvas/search` | GET | Search boards |

### Create Board Request

```json
{
    "title": "User Registration Flow",
    "width": 1200,
    "height": 800,
    "elements": [
        {
            "type": "oval",
            "x": 500,
            "y": 50,
            "width": 200,
            "height": 60,
            "fill": "#4CAF50",
            "text": "Start"
        },
        {
            "type": "arrow",
            "x1": 600,
            "y1": 110,
            "x2": 600,
            "y2": 160,
            "stroke": "#333333"
        }
    ],
    "layers": [
        {
            "name": "Main",
            "visible": true,
            "locked": false
        }
    ]
}
```

### Board Response

```json
{
    "id": "board-abc123",
    "title": "User Registration Flow",
    "width": 1200,
    "height": 800,
    "elements": [
        {
            "id": "el-001",
            "type": "oval",
            "x": 500,
            "y": 50,
            "width": 200,
            "height": 60,
            "fill": "#4CAF50",
            "text": "Start",
            "layer": "Main"
        }
    ],
    "layers": [
        {
            "name": "Main",
            "visible": true,
            "locked": false
        }
    ],
    "collaborators": [],
    "created_at": "2025-05-15T09:00:00Z",
    "updated_at": "2025-05-15T11:00:00Z"
}
```

---

## Configuration

Canvas settings can be configured in `config.csv`:

```csv
key,value
max-elements,1000
auto-save-interval,30
default-canvas-width,1200
default-canvas-height,800
collaboration-enabled,true
```

---

## Troubleshooting

### Board Not Loading

1. Check internet connection
2. Verify board data isn't corrupted
3. Check browser WebGL support
4. Refresh the page

### Elements Not Syncing

1. Verify WebSocket connection is active
2. Check collaboration permissions
3. Ensure board isn't locked by another user
4. Refresh to re-sync

### Export Quality Issues

1. Check canvas dimensions
2. Verify all elements are visible
3. Ensure fonts are loaded
4. Try different export format

---

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Drive](./drive.md) - File storage for exports
- [Chat App](./chat.md) - Create boards via chat
