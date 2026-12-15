"use strict";

/*
 * #3705 — deterministic five-editor harness, fixture + public surface.
 *
 * The server model lives in `issue_3705_five_editor_model.js`, the shipped
 * client VM driver in `issue_3705_five_editor_client.js`, and the in-process
 * WebSocket hub + HTTP routes in `issue_3705_five_editor_hub.js`.
 */

const crypto = require("crypto");
const { clone } = require("./issue_3705_five_editor_model.js");
const { createClient } = require("./issue_3705_five_editor_client.js");
const { createEnvironment } = require("./issue_3705_five_editor_hub.js");

function hash(value) {
  return crypto.createHash("sha256").update(JSON.stringify(value)).digest("hex");
}

function cell(value, extra) {
  return Object.assign({ value: value == null ? "" : String(value), formula: null }, extra || {});
}

function fixture() {
  return {
    id: "wb-3705-five-editors",
    name: "Five editors",
    owner_id: "owner-3705",
    acl: {
      "owner-3705": "owner",
      "alice-3705": "editor",
      "bob-3705": "editor",
      "carol-3705": "editor",
      "dave-3705": "editor",
      "erin-3705": "editor",
    },
    worksheets: [
      {
        name: "Inputs",
        data: {
          "0,0": cell("1", { style: { bold: true } }),
          "0,1": cell("2"),
          "1,0": cell("3"),
          "1,1": cell("4"),
          "2,0": cell("seed-a"),
        },
      },
      {
        name: "Summary",
        data: {
          "0,0": cell("10"),
          "0,1": cell("=A1*2"),
        },
      },
    ],
    comments: [{ id: "c1", worksheet: 0, row: 0, col: 0, text: "seed comment" }],
    import_identity: { bucket: "fixture", path: "five-editors.xlsx", bytes: 2048 },
  };
}

function normalizeWorkbook(workbook) {
  const worksheets = (workbook.worksheets || []).map((worksheet) => {
    const data = worksheet.data || {};
    const cells = Object.keys(data).sort((a, b) => {
      const pa = a.split(",").map(Number);
      const pb = b.split(",").map(Number);
      return pa[0] - pb[0] || pa[1] - pb[1];
    }).map((key) => {
      const item = data[key] || {};
      return [key, item.value == null ? "" : String(item.value), item.formula || "", item.style || null, item.format || null, item.note || null];
    });
    return { name: worksheet.name, cells };
  });
  return {
    id: workbook.id,
    name: workbook.name,
    worksheets,
    comments: (workbook.comments || []).slice().sort((a, b) => String(a.id).localeCompare(String(b.id))),
    import_identity: workbook.import_identity || null,
  };
}

function normalizedHash(workbook) {
  return hash(normalizeWorkbook(workbook));
}

module.exports = {
  fixture, createEnvironment, createClient, normalizeWorkbook, normalizedHash,
  hash, clone,
};
