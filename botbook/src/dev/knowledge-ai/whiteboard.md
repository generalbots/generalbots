# Meeting Whiteboard User Guide 🟡 BETA

There is no standalone whiteboard application; the collaborative drawing surface is the Canvas app, used alongside Meet for meetings.

![Developer guide map](../../assets/guides/dev-map.svg)

## Overview

The app registry describes Meet as video meetings with screen sharing and collaborative whiteboards, and Canvas as the creative canvas for visuals and whiteboards. The implementation lives in `botui/ui/suite/canvas/` and the `botcanvas` crate.

## Accessing the Whiteboard

Open Canvas from the desktop launcher; in a meeting, open [Meet](../../desktop/interface/apps/meet.md) and use its screen-sharing surface. There is no separate `whiteboard` route to navigate to.

## Canvas Basics

| Capability | Source |
|---|---|
| Visual elements and layers | `botcanvas` and the Canvas app |
| Templates and export | Canvas handlers |
| Collaboration | Canvas state shared between participants |

## Working in a meeting

A meeting can share the Canvas screen. Notes or outcomes can be turned into work through the [Tasks app](../../desktop/interface/apps/tasks.md); no meeting-specific whiteboard recording store is documented.

## Limits

- No standalone whiteboard app is registered; do not document a `whiteboard` route.
- Pen, highlighter, laser pointer and sticky-note tools are not asserted here unless present in the Canvas UI.
- No version-history or undo retention period is claimed.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## Related Topics

- [Canvas app](../../desktop/interface/apps/canvas.md) - Drawing surface
- [Meet App](../../desktop/interface/apps/meet.md) - Video meetings
- [Tasks Integration](../../desktop/interface/apps/tasks.md) - Create tasks from a meeting
