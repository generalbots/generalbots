"use strict";
// Executes the shipped worker against the same envelopes as the native probe.
const fs = require("node:fs"), vm = require("node:vm"), cp = require("node:child_process");
const assert = require("node:assert/strict");
const [nativePath, wasmPath] = process.argv.slice(2);
const workerSource = fs.readFileSync("botui/ui/suite/slides/slides-core-worker.js", "utf8");
const bytes = fs.readFileSync(wasmPath);
const replies = [];
const self = {postMessage:message => replies.push(message)};
const runtime = vm.createContext({self, TextEncoder, TextDecoder, WebAssembly,
    fetch:async () => ({ok:true, headers:{get:() => String(bytes.length)},
        arrayBuffer:async () => bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)})});
vm.runInContext(workerSource, runtime);
const cues = "WEBVTT\n\n00:00.000 --> 00:01.500\nOne\n\n00:01.500 --> 00:03.000\nTwo";
const pngHeader = Array.from(Buffer.from("89504e470d0a1a0a0000000d494844520000000200000001080600000000000000", "hex"));
const theme = {revision:1,themes:{a:{accent1:"336699"},b:{accent1:"AA5500"}},
    masters:{m:{theme_id:"a"},n:{theme_id:"b"}},
    layouts:{l:{master_id:"m"},q:{master_id:"n"}},
    slides:{s1:{layout_id:"l"},s2:{layout_id:"l",overrides:{accent1:"CC0000"}},s3:{layout_id:"q"}}};
const cases = [
    ["capabilities", null],
    ["captions", {text:cues,language:"en",trim_start_ms:0,trim_end_ms:3000}],
    ["captions", {text:cues,language:"pt-BR",trim_start_ms:500,trim_end_ms:2500}],
    ["captions", {text:"WEBVTT\n\n00:03.000 --> 00:01.500\nInvalid",language:"en"}],
    ["captions", {text:"x".repeat(262145),language:"en"}],
    ["picture", {header:[],byte_len:0,slide_width:960,slide_height:540,bounds:{x:0,y:0,width:0,height:0}}],
    ["theme", {}],
    ["theme", {snapshot:theme,edit:{revision:1,theme_id:"a",token:"accent1",color:"228855"}}],
    ["theme", {snapshot:theme,edit:{revision:0,theme_id:"a",token:"accent1",color:"228855"}}],
    ["sections", {order:["Title","A","B","C","D"],sections:[
        {id:"opening",name:"Opening",slide_ids:["Title","A","B"]},
        {id:"results",name:"Results",slide_ids:["C","D"]}],edit:{op:"move_slide",slide_id:"B",section_id:"results",to_index:1}}],
    ["plan_section_membership", {sections:[
        {id:"opening",name:"Opening",slide_ids:["Title","A"]},
        {id:"results",name:"Results",slide_ids:["A","C"]}],edit:{op:"validate"}}],
    ["picture", {header:pngHeader,byte_len:70,slide_width:960,slide_height:540,
        bounds:{x:0,y:0,width:200,height:200}}],
    ["unsupported", {}]
];
for (const at of [1499,1500,3000,100]) {
    cases.push(["captions", {text:cues,language:"en",trim_start_ms:0,trim_end_ms:3000,at_ms:at}]);
    cases.push(["captions", {text:cues,language:"en",trim_start_ms:500,trim_end_ms:2500,at_ms:at}]);
}
async function main() {
    for (const [op,input] of cases) {
        const request = {protocol:1,request_id:"parity-"+replies.length,session_id:"synthetic",
            revision:1,sequence:replies.length,op,input};
        if (op === "sections") {
            const native = cp.spawnSync(nativePath, [], {input:JSON.stringify(request),encoding:"utf8"});
            assert.equal(native.status, 0, native.stderr);
            self.onmessage({data:request});
            await vm.runInContext("queue", runtime);
            const worker = replies.at(-1);
            assert.deepEqual(JSON.parse(JSON.stringify(worker)), JSON.parse(native.stdout));
            assert.equal(worker.output.sections[0].slide_ids.join("|"), "Title|A");
            assert.equal(worker.output.sections[1].slide_ids.join("|"), "C|B|D");
            assert.equal(worker.output.order.join("|"), "Title|A|C|B|D");
            assert.equal(worker.output.inverse.op, "move_slide");
            continue;
        }
        const native = cp.spawnSync(nativePath, [], {input:JSON.stringify(request),encoding:"utf8"});
        assert.equal(native.status, 0, native.stderr);
        self.onmessage({data:request});
        await vm.runInContext("queue", runtime);
        const worker = replies.at(-1);
        assert.deepEqual(JSON.parse(JSON.stringify(worker)), JSON.parse(native.stdout));
        assert.equal(worker.save, "not-saved");
    }
    console.log(`PASS: ${cases.length} native/shipped-worker parity cases`);
}
main().catch(error => {console.error(error);process.exitCode=1;});
