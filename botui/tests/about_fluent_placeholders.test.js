"use strict";
// About renders build date/commit through a local `t()` helper. The pt-BR
// catalogue stores Fluent placeholders ("Compilada em { $date }"), so the
// helper must either let gbT substitute them or substitute the Fluent token
// shape itself. Passing only two arguments to gbT (the 2026-12-14 regression)
// left the raw "{ $date } · { $hash }" text on screen.
// Run: node botui/tests/about_fluent_placeholders.test.js

const fs = require("fs");
const path = require("path");

const ABOUT = path.join(__dirname, "..", "ui", "suite", "about");
const FILES = ["about-inline.js", "about-update.js", "about-licenses-search.js"];

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed += 1;
    console.log("ok - " + label);
  } else {
    failed += 1;
    console.error("FAIL - " + label);
  }
}

function extractHelper(source) {
  const match = source.match(/function t\(key, fallback, params\) \{[\s\S]*?\n  \}/);
  if (!match) return null;
  // The helpers only need String.replace/RegExp/Object.keys, all native here.
  return new Function("window", `${match[0]}; return t;`);
}

for (const file of FILES) {
  const source = fs.readFileSync(path.join(ABOUT, file), "utf8");
  check(source.includes("gbT(key, fallback, params)"),
    `${file} forwards params to gbT`);
  check(source.includes("\\\\$?"),
    `${file} understands the Fluent "{ $name }" token shape`);

  const factory = extractHelper(source);
  check(typeof factory === "function", `${file} exposes the t() helper`);
  if (typeof factory !== "function") continue;

  // gbT returns the raw catalogue value (the localizer did not substitute),
  // which is what produced the user-visible "Compilada em { $date }" line.
  const window = {
    gbT: () => "Compilada em { $date } · commit { $hash }",
  };
  const t = factory(window);
  const rendered = t("about-built-date", "Built {date}", {
    date: "2026-12-14",
    hash: "077ee3ea",
  });
  check(rendered === "Compilada em 2026-12-14 · commit 077ee3ea",
    `${file} removes raw Fluent placeholders (${rendered})`);
  check(!rendered.includes("{"), `${file} leaves no brace token in the output`);
}

// The fallback path (no gbT at all) uses single-brace tokens.
{
  const source = fs.readFileSync(path.join(ABOUT, "about-inline.js"), "utf8");
  const factory = extractHelper(source);
  const t = factory({});
  const rendered = t("about-commit", "commit {hash}", { hash: "abc123" });
  check(rendered === "commit abc123", "fallback token is substituted without gbT");
}

console.log(`about_fluent_placeholders: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
