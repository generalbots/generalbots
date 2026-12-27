"use strict";

// Keep the isolated Rust module warm across commands. No write API here.
const ready = fetch("/suite/sheet/js/sheet-input.wasm")
  .then(response => {
    if (!response.ok) throw new Error("sheet-input.wasm unavailable");
    return response.arrayBuffer();
  })
  .then(bytes => WebAssembly.instantiate(bytes))
  .then(module => module.instance.exports)
  .catch(() => null);

self.onmessage = async ({ data: { id, text, start, end, command } }) => {
  try {
    const wasm = await ready;
    const ptr = wasm.prepare(text.length);
    if (!ptr) throw new RangeError();
    const input = new Uint16Array(wasm.memory.buffer, ptr, text.length);
    for (let i = 0; i < text.length; i++) input[i] = text.charCodeAt(i);
    const length = wasm.edit(start, end, command);
    if (!length) throw new RangeError();
    const result = new Uint16Array(wasm.memory.buffer, wasm.result_ptr(), length);
    self.postMessage({
      id, start: result[0], end: result[1], changed: Boolean(result[2]),
      text: String.fromCharCode(...result.subarray(3))
    });
  } catch {
    self.postMessage({ id, changed: false });
  }
};
