// Read-only preview. The save endpoint always plans again against the source.
"use strict";
const moduleReady = fetch("/suite/js/botooxml.wasm")
  .then(response => response.arrayBuffer())
  .then(bytes => WebAssembly.instantiate(bytes, {}))
  .then(result => result.instance.exports);

self.onmessage = async ({data}) => {
  const {request, revision, operation, rows} = data;
  try {
    const wasm = await moduleReady;
    const bytes = new TextEncoder().encode([revision, operation, ...rows].join("\n"));
    const ptr = wasm.gb_alloc(bytes.length);
    if (!ptr) throw new RangeError();
    try {
      new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
      self.postMessage({request, preview: wasm.gb_plan_body_edit(ptr, bytes.length)});
    } finally {
      wasm.gb_free(ptr, bytes.length);
    }
  } catch {
    self.postMessage({request, preview: null});
  }
};
