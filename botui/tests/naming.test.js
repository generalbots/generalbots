"use strict";
const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else { failed++; console.error("FAIL " + label); }
}

function walk(dir, out) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "target" || entry.name === ".git" || entry.name === "node_modules") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else out.push(full);
  }
}

const files = [];
walk(ROOT, files);
const rsParts = files.filter((f) => /(^|\/)part\d+\.rs$/.test(f));
const jsParts = files.filter((f) => /\.p\d+\.js$/.test(f));

check(rsParts.length === 0, "no partN.rs slices remain" + (rsParts.length ? ": " + rsParts.slice(0, 5).join(", ") : ""));
check(jsParts.length === 0, "no *.pN.js slices remain" + (jsParts.length ? ": " + jsParts.slice(0, 5).join(", ") : ""));

const ui = path.join(ROOT, "botui", "ui");
const missing = [];
for (const file of files.filter((f) => f.startsWith(ui) && f.endsWith(".html"))) {
  const text = fs.readFileSync(file, "utf8");
  for (const m of text.matchAll(/(?:src|href)="(\/[^"]+\.(?:js|css))(?:\?[^"]*)?"/g)) {
    const rel = m[1].replace(/^\//, "");
    let target = path.join(ui, rel);
    // Port 5000 (the login app) serves /js and /css from the cloud bundle via
    // its proxy, so those absolute paths resolve outside ui/login on disk.
    if (!fs.existsSync(target) && file.includes(path.sep + "login" + path.sep) && /^(js|css)\//.test(rel)) {
      const local = path.join(ui, "login", rel);
      target = fs.existsSync(local) ? local : path.join(ui, "cloud", rel);
    }
    if (!fs.existsSync(target)) missing.push(file + " -> " + m[1]);
  }
}
const unexpected = missing.filter((m) => !/cloud-auth\.js$/.test(m));
check(unexpected.length === 0, "every local script/style reference resolves" + (unexpected.length ? ": " + unexpected.slice(0, 5).join("; ") : ""));

console.log(`naming: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
