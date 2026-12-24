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
  `gb_alloc`, `gb_free`, `gb_process`, `gb_display_list_digest`, `gb_reset`)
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
python3 botserver/crates/botooxml/scripts/check_wasm_readiness.py
```

It checks the workspace/crate manifest feature contract, the lock package
graph and forbidden native/bridge packages, target-independent root exports,
the wasm module gate, wasm ABI export presence, host-only API tokens, `unsafe`
isolation and the 450-line file cap.

## Node.js runtime smoke proof (runs in CI)

`botserver/crates/botooxml/scripts/wasm_runtime_smoke.mjs` loads the built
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

The script honors `CARGO_TARGET_DIR` when no explicit artifact path is passed;
CI passes the artifact path explicitly.

## Headless-browser Web Worker smoke proof (runs in CI)

`botserver/crates/botooxml/scripts/wasm_browser_smoke.mjs` serves only the
built `botooxml.wasm`, the existing `botui/ui/suite/js/office-botooxml-*.js`
host/worker modules and a smoke page on loopback, then drives an
already-started Chrome/Chromium over the CDP endpoint (the same
`google-chrome --headless=new --remote-debugging-port=...` pattern used by the
CI app-console smoke; no Playwright/Puppeteer/Selenium or npm dependency).
The browser page (`wasm_browser_smoke_page.js`) uses the real browser
`WebAssembly` and `Worker` implementations to check:

- the fetched artifact compiles and instantiates in the browser with no
  imports, the six bounded ABI exports and protocol version `1`;
- `gb_display_list_digest` yields the same pinned magic, FNV-1a64 digest,
  coordinates and byte-for-byte repeatability as the native/Node fixture;
- direct `gb_process` matches the pinned normalized native parity response
  and reports `save=not-saved`;
- a real classic Worker (`office-botooxml-worker.js`) fetches and initializes
  `botooxml.wasm`, and its response through `office-botooxml-worker-transport.js`
  matches the same parity fixture;
- the bridge host shell applies an edit through that real Worker, commits a
  composition id once, replays a duplicate envelope idempotently, preserves
  host focus/IME across edit/rerender/undo and keeps `save=not-saved`;
- forged `saved-verified`, stale/other opaque-id responses, a failed WASM fetch
  in a real Worker and an unsupported/missing Worker host all fail closed
  without mutating text/revision/focus or reporting save success.

`botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js`,
`issue_4711_botooxml_worker_offline.js` and
`issue_4711_botooxml_reset_offline.js` also run in the same CI job for codec,
cancellation/reset timeout and fake-Worker edge coverage. Their fake harnesses
are not real browser evidence; the headless-browser script is the browser
Worker/runtime evidence, and neither replaces integrated app-shell UAT, a
browser compatibility matrix or server-side revalidation of persisted saves.

## Exact CI commands for an authorized runner

Run from the repository root:

```bash
rustup target add wasm32-unknown-unknown
python3 botserver/crates/botooxml/scripts/check_wasm_readiness.py
node botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js
node botui/ui/suite/tests/issue_4711_botooxml_worker_offline.js
node botui/ui/suite/tests/issue_4711_botooxml_reset_offline.js
cargo check --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib
cargo build --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib --release
node botserver/crates/botooxml/scripts/wasm_runtime_smoke.mjs target/wasm32-unknown-unknown/release/botooxml.wasm
# With a local Chrome started on --remote-debugging-port=9223:
node botserver/crates/botooxml/scripts/wasm_browser_smoke.mjs \
  target/wasm32-unknown-unknown/release/botooxml.wasm http://127.0.0.1:9223
cargo check --locked -p botooxml --lib
cargo test --locked -p botooxml --lib
```

The wasm check proves lib-only compilation, the Node smoke proves the built
cdylib ABI executes in a real WebAssembly runtime, and the headless-browser
smoke proves the same artifact executes in a real browser Web Worker and host
bridge path. None is integrated app-shell UAT or server persistence
verification. Local `cargo`/`rustc` execution is unavailable in this lane; CI
remains the compile and runtime-test authority.
