#!/usr/bin/env node
"use strict";

// #3467 — Canvas/whiteboard storage: the `.draw` codec must compact repeated
// field names and type labels without losing a single value.
//
// The test runs the shipped `00_draw_codec.js` in a Node vm (no browser), so it
// exercises exactly the code the Canvas app loads. It checks:
//   1. every element type maps to a stable numeric code and back,
//   2. v2 documents load unchanged and are written back as v3,
//   3. high-precision numbers, -0, NaN and the infinities survive,
//   4. unknown keys/elements survive (reversible compaction),
//   5. the v3 document is smaller than the v2 document (measured, printed).
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(
  path.join(__dirname, "..", "canvas", "modules", "00_draw_codec.js"),
  "utf8"
);

const sandbox = {
  window: {},
  console,
  JSON,
  Object,
  Array,
  String,
  Number,
  Math,
  Date,
  Buffer,
  TextEncoder: typeof TextEncoder === "function" ? TextEncoder : undefined,
};
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: "00_draw_codec.js" });

const codec = sandbox.window.GBCanvasDrawCodec;
assert.ok(codec, "GBCanvasDrawCodec must be registered on window");
assert.strictEqual(codec.version, 3);

// Node's deepStrictEqual compares prototypes, and the codec runs in a vm
// realm, so compare values structurally instead. `Object.is` keeps -0 and NaN
// distinct from 0 and makes the precision assertions meaningful.
function sameValue(actual, expected) {
  if (typeof actual === "number" && typeof expected === "number") {
    return Object.is(actual, expected);
  }
  if (Array.isArray(actual) || Array.isArray(expected)) {
    if (!Array.isArray(actual) || !Array.isArray(expected)) return false;
    if (actual.length !== expected.length) return false;
    return actual.every((value, i) => sameValue(value, expected[i]));
  }
  if (actual && expected && typeof actual === "object" && typeof expected === "object") {
    const actualKeys = Object.keys(actual).sort();
    const expectedKeys = Object.keys(expected).sort();
    if (!sameValue(actualKeys, expectedKeys)) return false;
    return actualKeys.every((key) => sameValue(actual[key], expected[key]));
  }
  return actual === expected;
}

function assertSame(actual, expected, message) {
  assert.ok(sameValue(actual, expected), message || "values must be identical");
}

// 1. Stable type codes -------------------------------------------------------
const TYPES = [
  ["rectangle", 1],
  ["ellipse", 2],
  ["line", 3],
  ["arrow", 4],
  ["connector", 5],
  ["text", 6],
  ["image", 7],
  ["sticky", 8],
  ["frame", 9],
  ["pencil", 10],
  ["brush", 11],
  ["eraser", 12],
  ["freehand_path", 13],
];
TYPES.forEach(([label, code]) => {
  assert.strictEqual(codec.typeCodes[label], code, `${label} -> ${code}`);
  const stored = codec.encodeElement({ id: 1, type: label, x: 0, y: 0, width: 1, height: 1 });
  assert.strictEqual(stored.t, code, `${label} must store code ${code}`);
  assert.strictEqual(codec.decodeElement(stored).type, label, `code ${code} -> ${label}`);
});

// 2. A representative v2 document -------------------------------------------
const highPrecision = 0.1 + 0.2;
const legacy = {
  kind: "canvas-draw",
  version: 2,
  title: "Quarterly board",
  elements: [
    {
      id: "rect-1",
      type: "rectangle",
      x: highPrecision,
      y: 1 / 3,
      width: Math.PI,
      height: 1e-300,
      stroke: "#101828",
      fill: "#ffffff",
      strokeWidth: 0.5,
      rotation: 123.45678901234567,
      opacity: 0.30000000000000004,
      layer: "layer_1",
      custom: { keep: true, nested: [1, 2, 3] },
    },
    {
      id: "line-1",
      type: "line",
      x: 1,
      y: 2,
      width: 3,
      height: 4,
      x1: -0,
      y1: Infinity,
      x2: NaN,
      y2: -Infinity,
      stroke: "#000000",
      strokeWidth: 2,
    },
    {
      id: 1700000000000,
      type: "text",
      x: 5,
      y: 6,
      width: 300,
      height: 25.2,
      fontSize: 18.0,
      text: "Olá\nsecond line — 100%",
      stroke: "#111111",
      imgSrc: "data:image/png;base64,AAAA",
    },
    {
      id: "path-1",
      type: "pencil",
      x: 0,
      y: 0,
      width: 10,
      height: 10,
      stroke: "#222222",
      strokeWidth: 3,
      points: [
        { x: 0.1, y: 0.2 },
        { x: 0.30000000000000004, y: 4 / 7 },
        { x: -0, y: 1e-300 },
      ],
    },
    {
      id: "unknown-1",
      type: "callout",
      x: 1,
      y: 2,
      width: 3,
      height: 4,
      fill: "#fef3c7",
    },
  ],
  connectors: [{ from: "rect-1", to: "line-1" }],
  generated: { svg: "<svg><rect/></svg>" },
  createdBy: "tester",
};
const legacyText = JSON.stringify(legacy);

// 3. v2 loads unchanged ------------------------------------------------------
const fromLegacy = codec.decodeDocument(legacyText);
assert.strictEqual(fromLegacy.version, 3);
// JSON cannot carry -0/NaN/Infinity; the v2 loader must return exactly what
// the stored JSON contained, and the encode path below proves those values
// survive when they reach the codec as real numbers.
assert.strictEqual(
  JSON.stringify(fromLegacy.elements),
  JSON.stringify(JSON.parse(JSON.stringify(legacy.elements)))
);
assertSame(fromLegacy.connectors, legacy.connectors, "connectors must survive v2 load");
assertSame(fromLegacy.generated, legacy.generated, "generated background must survive v2 load");
assert.strictEqual(fromLegacy.createdBy, "tester");

// 4. Encode -> decode is exact, including extras and special numbers --------
const encoded = codec.encodeDocument(legacy);
assert.strictEqual(encoded.version, 3);
assert.strictEqual(encoded.elements[0].t, 1);
assert.strictEqual(encoded.elements[0].x, highPrecision);
assert.strictEqual(encoded.elements[0].w, Math.PI);
assert.ok(!Object.prototype.hasOwnProperty.call(encoded.elements[0], "width"));
assertSame(encoded.elements[0].$x, { custom: { keep: true, nested: [1, 2, 3] } });
assert.strictEqual(encoded.elements[1].p, undefined);
assertSame(encoded.elements[3].p, [0.1, 0.2, 0.30000000000000004, 4 / 7, "~-0", 1e-300]);
assert.strictEqual(encoded.elements[4].t, 0);
assert.strictEqual(encoded.elements[4].$t, "callout");
assert.strictEqual(encoded.createdBy, undefined);
assertSame(encoded.$x, { createdBy: "tester" });

const roundTrip = codec.decodeDocument(JSON.stringify(encoded));
assertSame(roundTrip.elements, legacy.elements, "encode/decode must keep every value");
assertSame(roundTrip.connectors, legacy.connectors);
assertSame(roundTrip.generated, legacy.generated);
assert.strictEqual(roundTrip.createdBy, "tester");

// 5. Compaction is idempotent and measurably smaller ------------------------
const encodedAgain = codec.encodeDocument(roundTrip);
assert.strictEqual(JSON.stringify(encodedAgain), JSON.stringify(encoded));

const measured = codec.measure(legacy);
assert.ok(measured.after < measured.before, "v3 must be smaller than v2");
// 64 elements is a realistic mid-size board; report the per-element saving.
const board = {
  kind: "canvas-draw",
  version: 2,
  title: "64-element board",
  elements: [],
};
for (let i = 0; i < 64; i += 1) {
  const base = legacy.elements[i % 4];
  board.elements.push(Object.assign({}, base, {
    id: `${base.type}-${i}`,
    x: base.x + i,
    y: base.y + i,
  }));
}
const boardMeasured = codec.measure(board);
const perElement = Math.round((boardMeasured.saved / board.elements.length) * 100) / 100;

// 6. The forward migration is reversible, including legacy spellings --------
const migrationDir = path.resolve(__dirname, "../../../..",
  "botserver/migrations/6.9.46-canvas-element-storage");
const up = fs.readFileSync(path.join(migrationDir, "up.sql"), "utf8");
const down = fs.readFileSync(path.join(migrationDir, "down.sql"), "utf8");
const propertyKeys = [
  ["fill_color", "$f"], ["stroke_color", "$s"], ["stroke_width", "$w"],
  ["opacity", "$o"], ["text", "$t"], ["font_size", "$z"],
  ["font_family", "$ff"], ["text_align", "$ta"], ["image_url", "$i"],
  ["path_data", "$p"], ["corner_radius", "$r"], ["start_arrow", "$sa"],
  ["end_arrow", "$ea"],
];
propertyKeys.forEach(([long, short]) => {
  assert.ok(up.indexOf("WHEN '" + long + "' THEN '" + short + "'") >= 0,
    `${long} compacted in the up migration`);
  assert.ok(down.indexOf("WHEN '" + short + "' THEN '" + long + "'") >= 0,
    `${short} restored in the down migration`);
});
assert.ok(up.indexOf("jsonb_set(properties, '{$type}', to_jsonb(element_type), true)") >= 0,
  "the up migration preserves an unknown/original element label");
assert.ok(up.indexOf("element_type NOT IN (") >= 0,
  "only values the enum knows are replaced without a preserved label");
["Rectangle", "Ellipse", "Line", "Arrow", "Freehand", "Text", "Image",
  "Sticky", "Polygon", "Triangle", "Diamond", "Star"].forEach((label) => {
  assert.ok(down.indexOf("COALESCE(properties->>'$type', '" + label + "')") >= 0,
    `${label} rollback prefers the original spelling`);
});
assert.ok(up.indexOf("ALTER TABLE canvas_elements") >= 0 &&
  up.indexOf("ALTER COLUMN element_type TYPE SMALLINT") >= 0,
  "the canvas element type is stored as a smallint");
assert.ok(down.indexOf("ALTER COLUMN element_type TYPE VARCHAR(255)") >= 0,
  "the down migration restores the documented varchar");
["x", "y", "width", "height", "rotation", "position_x", "position_y"].forEach((column) => {
  assert.strictEqual(up.indexOf("ALTER COLUMN " + column), -1,
    `${column} geometry keeps its type in the up migration`);
  assert.strictEqual(down.indexOf("ALTER COLUMN " + column), -1,
    `${column} geometry keeps its type in the down migration`);
});
assert.ok(up.indexOf("TYPE DOUBLE PRECISION") < 0 && down.indexOf("TYPE DOUBLE PRECISION") < 0,
  "no geometry is cast to or from DOUBLE PRECISION");
assert.ok(up.indexOf("TYPE NUMERIC") < 0 && down.indexOf("TYPE NUMERIC") < 0,
  "no NUMERIC scale is redefined");

console.log(
  "#3467 canvas storage: sample before=" + measured.before +
  "B after=" + measured.after +
  "B saved=" + measured.saved +
  "B (" + measured.percent + "%)"
);
console.log(
  "#3467 canvas storage: 64 elements before=" + boardMeasured.before +
  "B after=" + boardMeasured.after +
  "B saved=" + boardMeasured.saved +
  "B (" + boardMeasured.percent + "%, " + perElement + "B/element)"
);
