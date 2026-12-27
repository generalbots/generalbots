# botooxml WASM readiness and runtime smoke (R07 #4711)

Scope: the shared pure-Rust OOXML/XML core, portable display-list/shaping
primitives and bounded bridge protocol must compile and execute for
`wasm32-unknown-unknown` without native codecs, JS bindings or host-only APIs.
DOM, IME, selection, keyboard, clipboard, accessibility, files and transport
stay in the host. This file records the compile-readiness, Node runtime smoke
and headless-browser Worker runtime contracts; it does not claim integrated
app-shell UAT, a full browser compatibility matrix or server persistence
revalidation is complete.

## Manifest and dependency contract

- `flate2` is inherited from the workspace root with `default-features = false`
  and exactly the `miniz_oxide` feature. `miniz_oxide` is the explicit
  pure-Rust, safe-codec DEFLATE backend. Native backends (`zlib`, `zlib-ng`,
  `libz-sys`, `libz-ng-sys`) and the `rust_backend` alias (which flate2 may
  switch to another backend later) are not selected.
- `botooxml` production dependencies are exactly `flate2`. The default feature
  set is empty, so `--no-default-features --lib` is the same library surface
  as the normal build. No `wasm-bindgen` dependency or target-specific
  dependency table is used.
- `[lib] crate-type = ["rlib", "cdylib"]` keeps the normal Rust library API and
  exposes the target-gated WASM C-ABI exports from `src/wasm.rs` when building
  for wasm32. The `--lib` check compiles the library target; it does not claim
  a browser bundle or JS glue layer.
- `Cargo.lock` may list flate2's optional pure-Rust `zlib-rs` metadata entry
  because other workspace members or dependencies enable it; the manifest pin
  above keeps the `botooxml` build on `miniz_oxide`. No native zlib or
  `wasm-bindgen` package is required by `botooxml`.

## Target gating

- `src/wasm.rs` is compiled only through:
  ```rust
  #[cfg(target_arch = "wasm32")]
  pub mod wasm;
  ```
  It exports only bounded C-ABI symbols (`gb_bridge_protocol_version`,
  `gb_alloc`, `gb_free`, `gb_process`, `gb_display_list_digest`, `gb_reset`,
  `gb_plan_body_edit`, `gb_resolve_text_revision`, `gb_replace_formatted_range`)
  and keeps raw-memory `unsafe` confined to that file and target.
- `gb_display_list_digest` writes the bounded display-list parity payload for
  the hand-authored R01 fixture (magic, FNV-1a digest and normalized fixed-point
  coordinates/rects) to a caller buffer capped by
  `MAX_DISPLAY_LIST_MESSAGE_BYTES`. Native tests consume the same shared
  serializer; this proves parity of the pure function, not a browser runtime.
- Every other crate-root module and `pub use` is target-independent so
  non-wasm builds keep the normal library API. Any future wasm-only wrapper or
  export must stay attached to a `cfg(target_arch = "wasm32")` item and must
  not gate the normal root exports.
- Production code outside `src/wasm.rs` has no `unsafe` block, native linkage,
  native/bridge crate token or host-only `std::{fs,net,process,env,thread,os,
  time}` API.

## Static check (runs without cargo/rustc)

```bash
node botserver/crates/botooxml/scripts/check_wasm_readiness.js
```

It checks the workspace/crate manifest feature contract, the lock package
graph and forbidden native/bridge packages, target-independent root exports,
the wasm module gate, wasm ABI export presence, host-only API tokens, `unsafe`
isolation and the 450-line file cap.

## Node.js runtime smoke proof (runs in CI)

`botserver/crates/botooxml/scripts/wasm_runtime_smoke.js` loads the built
`target/wasm32-unknown-unknown/release/botooxml.wasm` using Node's standard
WebAssembly API (no npm packages), fails clearly if the module declares any
imports, and exercises the real exported ABI:

- `gb_bridge_protocol_version` returns `1`.
- `gb_alloc`/`gb_free` refuse zero and oversized requests, round-trip bounded
  linear memory, and tolerate null/invalid frees.
- `gb_display_list_digest` decodes the parity payload: magic `GBDLP001`,
  pinned FNV-1a64 digest `0xadae4e4e22979931`, count `57`, the exact normalized
  hand-authored fixture coordinates from `fixture.rs`, negative required
  capacity on short buffers, and byte-for-byte repeatability.
- `gb_reset` enforces bounds and UTF-8 validity, then a `gb_process` request
  encoded by `bridge_codec.rs` (`parity_fixture_request`) produces the exact
  normalized response
  `GBR1|id=07...07|seq=1|rev=1|outcome=applied:true|save=not-saved|focus=9:0-5:false|text=46696e616c`,
  including output-capacity refusal and deterministic repeat after reset.
- an out-of-bounds edit range is refused with `rejected:invalid-text-range`
  and leaves text, revision and `save=not-saved` unchanged.
- `gb_resolve_text_revision` resolves the #4830 tracked replacement fixture
  through the same line codec as the native rule: Original `Pay now`, Final
  `Pay later`, both pending IDs, all four accept/reject decisions with bold
  marks, and a typed refusal when a selection crosses a protected field.

The script honors `CARGO_TARGET_DIR` when no explicit artifact path is passed;
CI passes the artifact path explicitly.

## Headless-browser Web Worker smoke proof (runs in CI)

`botserver/crates/botooxml/scripts/wasm_browser_smoke.js` serves the built
`botooxml.wasm`, the existing `botui/ui/suite/js/office-botooxml-*.js`
host/worker modules, a smoke page and the repository's real Docs shell assets
plus minimal mock `/api/docs/*` and fragment responses on loopback, then drives
an already-started Chrome/Chromium over the CDP endpoint (the same
`google-chrome --headless=new --remote-debugging-port=...` pattern used by the
CI app-console smoke; no Playwright/Puppeteer/Selenium or npm dependency).
The standalone browser page (`wasm_browser_smoke_page.js`) uses the real
browser `WebAssembly` and `Worker` implementations to check:

- the fetched artifact compiles and instantiates in the browser with no
  imports, the six bounded ABI exports and protocol version `1`;
- `gb_display_list_digest` yields the same pinned magic, FNV-1a64 digest,
  coordinates and byte-for-byte repeatability as the native/Node fixture;
- direct `gb_process` matches the pinned normalized native parity response
  and reports `save=not-saved`; the real Worker also refuses an out-of-bounds
  byte range without mutating state or reporting a save;
- a real classic Worker (`office-botooxml-worker.js`) fetches and initializes
  `botooxml.wasm`, and its response through `office-botooxml-worker-transport.js`
  matches the same parity fixture;
- the bridge host shell applies an edit through that real Worker, commits a
  composition id once, replays a duplicate envelope idempotently, preserves
  host focus/IME across edit/rerender/undo and keeps `save=not-saved`;
- forged `saved-verified`, stale/other opaque-id responses, a failed WASM fetch
  in a real Worker and an unsupported/missing Worker host all fail closed
  without mutating text/revision/focus or reporting save success.

The same harness then loads the actual `/suite/docs/docs.html` shell with its
real editor modules and the injected `wasm_app_shell_smoke_page.js`:
`docs.html` now loads the bridge/worker modules and a feature-detected
`office-botooxml-docs-host.js`. The host stays inert unless
`window.GB_BOTOOXML_WASM_URL` (or a `meta[name="gb-botooxml-wasm-url"]`) names
a WASM artifact; the smoke test supplies the built artifact, waits for the real
`#docs-content article[contenteditable]`, and verifies:

- the Docs host captures real DOM selection and keyboard focus, IME
  composition start/end, input/clipboard events and the article's
  contenteditable/`aria-label` accessibility contract without preventing those
  host events;
- an edit through the real Worker uses the captured DOM host focus/IME echo,
  returns `save=not-saved`, advances only the bridge shadow (not the editor DOM
  or save status), replays duplicate envelopes and rejects a stale sequence;
- a second Docs tab configured with a missing WASM URL fails closed with
  `worker-unavailable`, refuses the bridge edit without changing DOM text or
  save status, and keeps the real editor editable.

`botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js`,
`issue_4711_botooxml_worker_offline.js` and
`issue_4711_botooxml_reset_offline.js` also run in the same CI job for codec,
cancellation/reset timeout and fake-Worker edge coverage. Their fake harnesses
are not real browser evidence. The Docs harness uses controllable local mock
endpoints, not the Rust botdocs server; it does not prove a browser edit ->
real handler revalidation -> persisted save -> cold reopen loop. That native
server evidence comes from the named `botooxml` bridge tests in the
`botooxml-wasm` job and the named `botdocs` handler/story-patch/revalidation/
cold-reopen tests in `workspace-tests`. A live loopback browser-to-Rust proof
still needs a dedicated seeded fixture server and is a remaining caveat before
#4711 closure.

## Exact CI commands for an authorized runner

Run from the repository root:

```bash
rustup target add wasm32-unknown-unknown
node botserver/crates/botooxml/scripts/check_wasm_readiness.js
node botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js
node botui/ui/suite/tests/issue_4711_botooxml_worker_offline.js
node botui/ui/suite/tests/issue_4711_botooxml_reset_offline.js
cargo check --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib
cargo build --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib --release
node botserver/crates/botooxml/scripts/wasm_runtime_smoke.js target/wasm32-unknown-unknown/release/botooxml.wasm
# With a local Chrome started on --remote-debugging-port=9223:
node botserver/crates/botooxml/scripts/wasm_browser_smoke.js \
  target/wasm32-unknown-unknown/release/botooxml.wasm http://127.0.0.1:9223
cargo check --locked -p botooxml --lib
cargo test --locked -p botooxml --lib
cargo test --locked -p botdocs --lib office_bridge::tests
cargo test --locked -p botdocs --lib docx_patch::story_tests
cargo test --locked -p botdocs --lib handlers_api::docx_story::router_tests
cargo test --locked -p botdocs --lib handlers_api::docx_story::roundtrip_tests
cargo test --locked -p botdocs --lib handlers_api::docx_story_map::multi_story_router_tests
```

The wasm check proves lib-only compilation, the Node smoke proves the built
cdylib ABI executes in a real WebAssembly runtime, and the headless-browser
smoke proves the same artifact executes in a real browser Web Worker and in the
real Docs shell's feature-detected host/DOM path. The native botooxml/botdocs
tests prove server-side bridge revalidation, persisted story-patch saves and
cold reopen at the handler/storage layer. None of these alone is a full live
browser-to-server UAT or a browser compatibility matrix; local `cargo`/`rustc`
execution remains unavailable in this lane, so CI remains the compile and
runtime-test authority.
