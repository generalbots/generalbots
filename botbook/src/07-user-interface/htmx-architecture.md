# HTMX Architecture 🟡 BETA

**What it is.** The suite loads app content as HTML fragments from botserver rather than as full page navigations. HTMX performs the request and swaps the returned fragment into a target element.

**Open it.** Read a suite app's HTML under `botui/ui/suite/<app>/` and follow its `hx-get`, `hx-post`, `hx-target` and `hx-swap` attributes. The HTMX library is vendored locally; no CDN is used.

**Do this.** Identify the trigger, the request URL, the target and the swap before changing an app. Keep responses as fragments, not complete pages.

**Limits.** botserver serves fragments and API responses, never a complete HTMX page. Suite apps are injected into `desktop.html`, so resource references must be absolute paths under `/suite/`.

## Overview

The shell owns navigation and window state. Each app owns a fragment; the server returns the next fragment for an action. This keeps app state on the server and avoids a second client-side router.

## How HTMX Works

### Traditional Web vs HTMX

| Approach | Navigation | Response |
|---|---|---|
| Traditional page | Full document reload | Complete HTML page |
| HTMX | Element-targeted request | HTML fragment swapped into place |

### Core Concept

An attribute on an element declares the trigger, the request and the target. The browser sends the request; the server returns markup; HTMX replaces the target's content.

## HTMX Attributes Reference

### Request Attributes

`hx-get`, `hx-post`, `hx-put`, `hx-patch` and `hx-delete` declare the method and URL. State-changing methods must carry a CSRF token where the endpoint requires one.

### Trigger Attributes

`hx-trigger` chooses the event, with `click`, `change` and `load` as common cases. Debounce belongs on search fields, not on every input.

### Target & Swap Attributes

`hx-target` names the element to update; `hx-swap` chooses how the response is inserted. A fragment must match the swap the target expects.

## Suite Architecture

### File Structure

| Path | Role |
|---|---|
| `botui/ui/suite/desktop.html` | Shell that hosts app fragments |
| `botui/ui/suite/<app>/*.html` | App fragments |
| `botui/ui/suite/<app>/modules/*.js` | Numbered app scripts |
| `botserver` fragment routes | Return HTML, not full pages |

### Loading Pattern

The shell resolves the app route and loads the app's HTML into its content area. Scripts and styles in subdirectory apps use absolute `/suite/…` paths, because relative paths would resolve against the shell URL.

## Component Patterns

### 1. Load on Page View

Use `hx-get` with a `load` trigger to fill a region when the fragment is inserted.

### 2. Form Submission

Use `hx-post` on the form. Return either the next fragment or a fragment containing the validation errors.

### 3. Click Actions

Use `hx-get` for read-only navigation and `hx-post` for actions that change state.

### 4. Search with Debounce

Attach a debounce to the search input's trigger so each keystroke does not send a request.

### 5. Real-time Updates (WebSocket)

Chat is the exception: it uses the WebSocket transport described in [WebSocket Protocol](./ws-protocol.md), not HTMX polling.

### 6. Polling for Updates

Where polling is used, give it a deliberate interval and stop it when the window closes.

### 7. Infinite Scroll

Load the next page as a fragment appended to the list. Keep the request bound to the list's own state.

## API Response Patterns

### Server Returns HTML Fragments

A fragment carries only the region being replaced. A complete document in a fragment response is a bug.

### Swap Strategies

Choose the swap that preserves the surrounding shell: replace the list row, not the whole app window, when only the row changed.

## CSS Integration

### Loading Indicators

Show a request indicator on the element that triggered the request. Keep it inside the app's own stylesheet.

### Transition Effects

Use the design system's motion tokens. All animations need a reduced-motion path.

## JavaScript Integration

### HTMX Events

The i18n loaders re-translate on `htmx:afterSwap` and `htmx:afterSettle`. A module that rewrites markup wholesale must translate the new subtree itself.

### Triggering HTMX from JavaScript

Use HTMX's own event mechanism instead of manually rewriting a target when an app needs to refresh a region after a non-HTMX action.

## Designer Page Architecture

### Canvas Management (JavaScript)

Designer manages its canvas in JavaScript while file operations return fragments. Do not move canvas state into the fragment response.

### File Operations (HTMX)

File lists and open/save results arrive as fragments targeted at the designer's file region.

### Drag-and-Drop (JavaScript)

Drag-and-drop is handled in JavaScript; the resulting change is persisted through the app's normal request path.

## Performance Considerations

### 1. Minimize Request Size

Return only the region that changed.

### 2. Use Appropriate Triggers

Use `change` or a debounced `input` instead of an unfiltered keystroke request.

### 3. Lazy Load Heavy Content

Load heavy regions on first view rather than on shell startup.

### 4. Use `hx-boost` for Navigation

`hx-boost` can turn ordinary links into fragment requests where the server has matching fragments. Do not apply it to routes that only return full pages.

## Security

### CSRF Protection

State-changing endpoints require a CSRF token. APIs that use bearer-token authentication are exempt; browser fragment posts are not.

### Content Security

Treat returned HTML as trusted app output only. Never inject untrusted user text into a fragment without escaping it, and keep third-party libraries local.

## Comparison: HTMX vs React

HTMX keeps state on the server and returns markup; React keeps state in the browser and returns data. The suite chose the first model: a fragment is the unit of work, and the window manager owns navigation.

## Further Reading

- [Chapter overview](./README.md)
- [UI Structure](./ui-structure.md)
- [CSS Customization](./css.md)

## Related

- [Chapter overview](./README.md)
- [UI Structure](./ui-structure.md)
- [WebSocket Protocol](./ws-protocol.md)
