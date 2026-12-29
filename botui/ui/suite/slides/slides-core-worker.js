"use strict";
// Serialized, bounded calls into the same Rust calculations used by the server.
let modulePromise;
const MAX = 1024 * 1024;
function run(exports, request) {
    const bytes = new TextEncoder().encode(JSON.stringify(request));
    if (bytes.length > MAX) throw new Error("message-too-large");
    const pointer = exports.slides_prepare(bytes.length);
    if (!pointer) throw new Error("message-too-large");
    new Uint8Array(exports.memory.buffer, pointer, bytes.length).set(bytes);
    const output = exports.slides_process();
    const length = exports.slides_output_length();
    if (!output || length > MAX) throw new Error("invalid-response");
    return JSON.parse(new TextDecoder("utf-8", {fatal:true}).decode(
        new Uint8Array(exports.memory.buffer, output, length)));
}
async function wasm() {
    if (!modulePromise) modulePromise = fetch("/suite/slides/slides-core.wasm")
        .then(response => {
            if (!response.ok) throw new Error("worker-unavailable");
            const length = Number(response.headers.get("Content-Length"));
            if (length > 8 * MAX) throw new Error("module-too-large");
            return response.arrayBuffer();
        }).then(bytes => {
            if (bytes.byteLength > 8 * MAX) throw new Error("module-too-large");
            return WebAssembly.instantiate(bytes, {});
        }).then(result => {
            const exports = result.instance.exports;
            const reply = run(exports, {protocol:1,request_id:"init",session_id:"init",
                revision:0,sequence:0,op:"capabilities",input:null});
            if (reply.protocol !== 1 || reply.save !== "not-saved" || !Array.isArray(reply.output) ||
                !["captions", "theme", "picture", "sections", "plan_section_membership"].every(op => reply.output.includes(op))) {
                throw new Error("unsupported-protocol");
            }
            return exports;
        });
    return modulePromise;
}
let queue = Promise.resolve();
self.onmessage = event => {
    queue = queue.then(async () => {
        const request = event.data;
        try {
            const bytes = new TextEncoder().encode(JSON.stringify(request));
            if (bytes.length > MAX) throw new Error("message-too-large");
            const exports = await wasm();
            self.postMessage(run(exports, request));
        } catch (error) {
            self.postMessage({request_id:request && request.request_id,
                error:"worker-unavailable", save:"not-saved"});
        }
    });
};
