# UI Structure 🟡 BETA

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../assets/suite/suite-layout.svg" alt="Suite desktop layout" width="960" height="364"></div></figure>

The botserver UI system provides two interface implementations designed for different deployment scenarios. Choose the right interface based on your use case and performance requirements.

<img src="../assets/gb-decorative-header.svg" alt="General Bots" style="max-height: 100px; width: 100%; object-fit: contain;">

## Directory Layout

```
ui/
├── suite/       # Full-featured interface
│   ├── index.html
│   ├── base.html
│   ├── home.html
│   ├── default.gbui
│   ├── single.gbui
│   ├── designer.html
│   ├── editor.html
│   ├── settings.html
│   ├── js/
│   │   ├── htmx-app.js
│   │   ├── theme-manager.js
│   │   └── vendor/
│   ├── css/
│   │   ├── app.css
│   │   ├── apps-extended.css
│   │   ├── components.css
│   │   └── global.css
│   ├── public/
│   ├── partials/
│   ├── auth/
│   ├── attendant/
│   ├── chat/
│   │   ├── chat.html
│   │   ├── chat.css
│   │   └── projector.html
│   ├── drive/
│   ├── mail/
│   ├── tasks/
│   ├── calendar/
│   ├── meet/
│   ├── paper/
│   ├── research/
│   ├── analytics/
│   ├── sources/
│   ├── tools/
│   └── monitoring/
│
└── minimal/     # Lightweight interface
    ├── index.html
    └── js/
```

## Suite Interface

The Suite interface (`botui/ui/suite/`) delivers a comprehensive, desktop-class experience with multi-application integration. It includes Chat, Drive, Tasks, and Mail modules in a unified workspace.

The Suite interface provides multi-application integration with seamless navigation between modules, rich interactions for complex workflows, and responsive design that adapts across desktop, tablet, and mobile form factors. Customizable GBUI templates allow you to choose between `default.gbui` for the full layout or `single.gbui` for a chat-focused experience. Tauri integration enables native desktop packaging for distribution outside the browser.

The Suite interface is best suited for enterprise deployments requiring full functionality, power users working with multiple services simultaneously, desktop application distribution via Tauri builds, and multi-service integrations where context switching between modules matters.

You can access the Suite interface via web at `http://localhost:3000/suite` or as a native desktop application using the `botui` Tauri app (see BotUI Desktop).

### Stacking order

The Suite has one stacking scale, declared once in
`botui/ui/suite/css/base/01_root.css` and mirrored in `css/app/01_root.css`:

| Token | Value | Layer |
|-------|-------|-------|
| `--z-below` / `--z-base` | -1 / 0 | behind content, page background |
| `--z-raised` / `--z-content` | 10 / 20 | cards, in-flow decoration |
| `--z-sticky` / `--z-header` / `--z-fixed` | 100 / 200 / 300 | sticky bars, headers, fixed chrome |
| `--z-window` | 400 | floating window base (the window manager raises the focused window with an inline value above it) |
| `--z-dropdown` / `--z-popover` / `--z-context-menu` | 1000 / 1100 | menus, selects, popovers |
| `--z-modal-backdrop` / `--z-modal` | 1200 / 1300 | dialogs |
| `--z-toast` / `--z-tooltip` | 1400 / 1500 | notifications, tooltips |
| `--z-overlay` | 1600 | app-owned overlay panels (artifact viewer, sandbox panel, chart editor) |
| `--z-system` | 2000 | shell chrome: start menu, command palette, power menu |
| `--z-blocker` | 3000 | full-screen blockers: boot splash, screensaver, tour backdrop, fullscreen window |

### Shared dialogs and openers

Suite surfaces use two shared helpers instead of browser dialogs or raw
popups:

- `botui/ui/suite/js/gb-modal.js` — `GBModal.confirm`, `GBModal.prompt` and
  `GBModal.alert` render the themed, focus-trapped dialog in a portal. The
  suite shell loads it once; an app never falls back to
  `window.confirm`/`window.prompt`/`window.alert`.
- `botui/ui/suite/js/gb-open.js` — `GBOpen.app` opens an app inside the window
  manager, `GBOpen.external` opens one `noopener,noreferrer` tab (Tauri opener
  first) and `GBOpen.route` maps a desktop or settings URL to the app opener.

`cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-native-dialogs -- --check` fails when first-party code
calls one of the native APIs or `window.open` outside `gb-open.js`;
`scripts/botcheck/src/bin/ui_tests_batch_34/gbopen.rs` and
`scripts/botcheck/src/bin/ui_tests_batch_34/static_guards.rs` keep the
contract green offline.
| `--z-top` | 4000 | the rare surface that must beat a blocker (tour step) |

Rules for app authors:

- Name a token for every value at 100 or above. `z-index: 9999` to "win" is
gone — the scale already has a tier for it.
- Integers 1-99 stay legal; they order siblings inside one component's own
  stacking context (a card above its own shadow) and nothing else.
- `scripts/check_z_index_scale.py` fails CI on a literal value at 100 or above,
  or any negative value, anywhere under `botui/ui/suite`.

### Type scale

Suite text uses one rem-based scale, declared in
`botui/ui/suite/css/base/01_root.css` (mirrored in `css/app/01_root.css`), so
browser zoom and OS text scaling enlarge every surface together:

| Token | Reference size | Typical use |
|-------|----------------|-------------|
| `--text-2xs` | 12 px | readability floor — badges, chips, captions |
| `--text-xs` | 13 px | table headers, compact labels |
| `--text-sm` | 14 px | body and default UI text |
| `--text-md` | 16 px | emphasised body |
| `--text-lg` / `--text-xl` | 18 / 20 px | section and panel titles |
| `--text-2xl` / `--text-3xl` | 24 / 32 px | page titles, hero numbers |
| `--text-4xl` … `--text-6xl` | 40 / 48 / 72 px | empty-state art, clocks, weather |

App authors use `font-size: var(--text-sm)` and never a raw px size.
`scripts/check_type_scale.py` fails CI on raw px font sizes, on sizes below
the 12 px floor, and on `rem`/`em` fallbacks that resolve below it. A dense
grid may set `data-density="compact"` on its own root; only then do the two
smallest steps drop to 11/12 px, and only inside that subtree.

## Minimal Interface

The Minimal interface (`botui/ui/minimal/`) prioritizes speed and simplicity. It loads fast, uses minimal resources, and focuses on essential chat interactions.

This lightweight interface provides core chat and basic interactions only, fast loading with minimal dependencies, and low resource usage suitable for constrained environments. The design supports easy embedding into existing applications and takes a mobile-first approach to responsive layout.

The Minimal interface excels for mobile web access, embedded chatbots in external websites, low-bandwidth environments, quick access terminals and kiosks, and scenarios where simplicity matters more than features.

Access the Minimal interface at the root URL `http://localhost:3000` where it is served by default, explicitly at `http://localhost:3000/minimal`, or embedded via iframe or WebView in your own applications.

## Configuration

### Server Configuration

UI paths are configured in several locations throughout the codebase.

The main server configuration in `src/main.rs` sets the static path:

```rust
let static_path = std::path::Path::new("./ui/suite");
```

The UI server module at `src/core/ui_server/mod.rs` defines its own path:

```rust
let static_path = PathBuf::from("./ui/suite");
```

For Tauri desktop builds, `tauri.conf.json` specifies the frontend distribution:

```json
{
  "build": {
    "frontendDist": "./ui/suite"
  }
}
```

### Asset Serving Strategy

BotUI supports two methods for serving static assets:

1.  **FileSystem (Default)**: Reads files from `./ui/` directory at runtime. Best for development as changes are reflected immediately.
2.  **Embedded (`embed-ui`)**: Compiles all assets into the binary using `rust-embed`. Best for CI/CD and single-file distribution.

To enable embedded assets:

```bash
cargo build -p botui --features embed-ui
```

The CI pipeline automatically enables this feature, producing a standalone `botui` binary that requires no external `ui/` folder.

### Routing

Both interfaces can be served simultaneously with different routes:

```rust
Router::new()
    .route("/", get(serve_minimal))
    .route("/minimal", get(serve_minimal))
    .route("/suite", get(serve_suite))
```

The minimal interface serves at root by default, providing faster loading for most users who need quick chat interactions.

## API Compliance

Both interfaces talk to the same botserver, but only the suite implements the
surface that exists today. The conversation itself is always the WebSocket; the
REST family around it is `/api/chat/*`.

| Endpoint | Method | Purpose | Auth |
|---|---|---|---|
| `/ws` | WebSocket | Chat transport; the bot and session travel in the query | public at the transport; identity from `?token=` |
| `/api/auth` | GET | Resolve the current session | public |
| `/api/chat/message` | POST | HTMX turn → one bot bubble | session |
| `/api/chat/models` | GET | Model-picker tiers | session |
| `/api/chat/history/sessions` | GET | List the caller's conversations | session |
| `/api/chat/history/sessions/:session_id/messages` | GET, DELETE | Read or clear one conversation | session |
| `/api/chat/attachments/preview` | GET | Sanitized attachment preview | capability token |

The suite uses these routes. The `/minimal` page does not: its session and history
code still calls `GET /api/sessions`, `GET /api/sessions/:id` and
`/api/voice/start|stop` (`botui/ui/minimal/js/app/01_state_auth.js`,
`03_send_voice.js`), and none of those routes is registered — `POST /api/sessions`
mounts but is a stub (`botserver/src/core/session/mod.rs`). Its WebSocket does
work, because `/ws` is the real transport. The suite's full table is in
[Chat](apps/chat.md#api-endpoints).

Both interfaces use the same `message_type` enum
(`botlib/src/message_types.rs`): 1 is `USER`, 2 `BOT_RESPONSE`, 3 `CONTINUE`,
4 `SUGGESTION`, 5 `CONTEXT_CHANGE` and 6 `TOOL_EXEC`.

## Performance Characteristics

### Suite Interface

| Metric | Typical Value |
|--------|---------------|
| Initial load | ~500KB |
| Time to interactive | ~1.5s |
| Memory usage | ~80MB |
| Best for | Full productivity |

### Minimal Interface

| Metric | Typical Value |
|--------|---------------|
| Initial load | ~50KB |
| Time to interactive | ~200ms |
| Memory usage | ~20MB |
| Best for | Quick interactions |

## Browser Support

Both interfaces support modern browsers with full functionality:

| Browser | Minimum Version | WebSocket | Voice |
|---------|----------------|-----------|-------|
| Chrome | 90+ | ✅ | ✅ |
| Firefox | 88+ | ✅ | ✅ |
| Safari | 14+ | ✅ | ✅ |
| Edge | 90+ | ✅ | ✅ |
| Mobile Chrome | 90+ | ✅ | ✅ |
| Mobile Safari | 14+ | ✅ | ✅ |

## Switching Interfaces

Users can switch between interfaces by navigating to the appropriate URL. For programmatic switching, update the `ui_server/mod.rs` to change the default:

```rust
// Serve minimal at root (default)
match fs::read_to_string("botui/ui/minimal/index.html")

// Or serve suite at root
match fs::read_to_string("botui/ui/suite/index.html")
```

## Troubleshooting

If you encounter 404 errors, clear your browser cache, rebuild the project with `cargo clean && cargo build`, and verify the files exist in the `botui/ui/suite/` or `botui/ui/minimal/` directories.

For Tauri build failures, check that `tauri.conf.json` has the correct `frontendDist` path and ensure `botui/ui/suite/index.html` exists.

When static files aren't loading, verify the `ServeDir` configuration in the router and check that subdirectories (js, css, public) exist with their expected contents.

Debug commands can help diagnose issues:

```bash
# Verify UI structure
ls -la botui/ui/suite/
ls -la botui/ui/minimal/

# Test interfaces
curl http://localhost:3000/
curl http://localhost:3000/suite/

# Check static file serving
curl http://localhost:3000/js/htmx-app.js
```

## Customization

### GBUI Templates

The Suite interface uses GBUI templates for layout customization. The `default.gbui` template provides the full multi-app layout with sidebar navigation, while `single.gbui` offers a streamlined chat-focused view. Edit these files to customize the interface structure without modifying core code.

### CSS Theming

Both interfaces support CSS customization through their respective stylesheets. The Suite interface provides more extensive theming options through CSS custom properties, allowing you to adjust colors, spacing, and typography to match your brand.

## Future Enhancements

Planned improvements include dynamic UI selection based on device capabilities to automatically serve the most appropriate interface, progressive enhancement from minimal to suite as users need additional features, service worker implementation for offline support, and WebAssembly components for high-performance features that require client-side computation.

## See Also

- [single.gbui Reference](./single-gbui.md) - Simple chat template
- [Console Mode](./console-mode.md) - Terminal interface
- [Monitoring app](./apps/monitoring.md) - System observability
