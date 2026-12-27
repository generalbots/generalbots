"use strict";

// A single local File stays in this short-lived worker. Drive never enters
// this path. The preview can only return numbered axis bands, never edits.
const ready = fetch("/suite/js/botooxml.wasm")
  .then(response => {
    if (!response.ok) throw new Error("WASM unavailable");
    return response.arrayBuffer();
  })
  .then(bytes => WebAssembly.instantiate(bytes, {}))
  .then(result => result.instance.exports);
let source;
const outputCap = 16384;
self.onmessage = async ({data}) => {
  const {request, sheet, file} = data;
  try {
    if (!Number.isInteger(sheet) || sheet < 0 || sheet >= 4096) throw new RangeError();
    if (file) {
      if (!(file instanceof Blob) || file.size > 1048576 || source) throw new RangeError();
      source = new Uint8Array(await file.arrayBuffer());
    }
    const wasm = await ready;
    const input = wasm.gb_alloc(source.length);
    if (!input) throw new RangeError();
    let output;
    try {
      output = wasm.gb_alloc(outputCap);
      if (!output) throw new RangeError();
      new Uint8Array(wasm.memory.buffer, input, source.length).set(source);
      const length = wasm.gb_xlsb_preview(input, source.length, sheet, output, outputCap);
      if (length < 1 || length > outputCap) {
        self.postMessage({request, error: length, preview: null, saved: false});
        return;
      }
      const json = new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, output, length));
      self.postMessage({request, preview: JSON.parse(json), saved: false});
    } finally {
      if (output) wasm.gb_free(output, outputCap);
      wasm.gb_free(input, source.length);
    }
  } catch {
    self.postMessage({request, preview: null, saved: false});
  }
};
