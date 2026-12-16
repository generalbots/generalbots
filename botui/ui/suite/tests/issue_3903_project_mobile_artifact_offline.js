#!/usr/bin/env node
"use strict";

/* #3903 — the Project mobile controller is a shipped artifact, not an
 * optional local file. This contract resolves the HTML reference against the
 * suite root and checks that the loaded source contains its controller hooks.
 * It intentionally performs no browser, network or build work. */

const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const suite = path.join(root, "botui", "ui", "suite");
const html = fs.readFileSync(path.join(suite, "project", "project.html"), "utf8");
const references = Array.from(html.matchAll(/<script[^>]+src=["']([^"']*project-mobile\.js(?:\?[^"']*)?)["']/gi));
if (references.length !== 1) throw new Error("Project HTML must reference exactly one project-mobile.js artifact");

const relative = references[0][1].split("?")[0].replace(/^\//, "");
const artifact = path.join(root, "botui", relative.replace(/^suite\//, "ui/suite/"));
if (!fs.existsSync(artifact)) throw new Error("Missing Project mobile artifact: " + artifact);
const source = fs.readFileSync(artifact, "utf8");
for (const hook of ["project-sidebar-toggle", "project-details-toggle", "project-more-toggle"]) {
    if (!source.includes(hook)) throw new Error("Project mobile artifact is missing controller hook: " + hook);
}
console.log("issue #3903 offline artifact contract: passed");
