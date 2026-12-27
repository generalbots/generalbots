#!/usr/bin/env node
"use strict";
/*
 * #4849 — offline regression for native PPTX timing export disclosures.
 * Verifies the export toolbar keeps the omission warning for non-PPTX formats
 * and does not claim PPTX drops animation timing/transitions, and that every
 * locale catalog carries the updated key.
 * Run: node botui/ui/suite/tests/issue_4849_slides_pptx_timing_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const toolbar = read("botui/ui/suite/slides/modules/08_toolbar.js");

assert.ok(
  toolbar.includes("function discloseAnimationExport(exportFormat)") &&
    toolbar.includes('if (exportFormat === "pptx") return;'),
  "PPTX export skips the omitted-timing warning"
);
assert.ok(
  toolbar.includes("discloseAnimationExport(format);"),
  "the export flow passes the requested format to the disclosure"
);
assert.ok(
  toolbar.includes(
    "Animation timing and slide transitions are included in PPTX; this export format does not include them."
  ),
  "the non-PPTX warning explains that PPTX carries timing"
);
assert.ok(
  !toolbar.includes("Animation timing and slide transitions stay in the deck; this export does not include them."),
  "the stale all-formats omission claim is gone"
);

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const catalog = read("botlib/locales/" + locale + "/slides-animation.ftl");
  assert.ok(
    catalog.includes("slides-export-animations-omitted =") &&
      !catalog.includes("stay in the deck; this export does not include them."),
    locale + " catalog carries the updated PPTX disclosure"
  );
  const saveCatalog = read("botlib/locales/" + locale + "/office-save.ftl");
  assert.ok(
    saveCatalog.includes("office-save-reason-timing-change ="),
    locale + " catalog names the timing-change rebuild reason"
  );
}

const exportSource = read("botserver/crates/botslides/src/pptx/export.rs");
assert.ok(
  exportSource.includes("timing_export::transition_xml(slide)") &&
    exportSource.includes("timing_export::timing_xml(&timed)"),
  "rebuilt slide parts include native transition and timing XML"
);
const preserveExportSource = read("botserver/crates/botslides/src/pptx/preserve_export.rs");
assert.ok(
  preserveExportSource.includes("fn has_authored_timing(") &&
    preserveExportSource.includes('reason = Some("timing_change")'),
  "a preserved package with authored timing is rebuilt as timing_change"
);
assert.ok(
  toolbar.includes('timing_change: "animation and transition timing changed"'),
  "export degraded confirmation names timing changes"
);
const outcomeSource = read("botui/ui/suite/js/office-save-outcome.js");
assert.ok(
  outcomeSource.includes(
    'timing_change: ["office-save-reason-timing-change", "animation and transition timing changed"]'
  ),
  "shared save outcome maps timing_change to a localized reason"
);
const timingSource = read("botserver/crates/botslides/src/pptx/timing_export.rs");
assert.ok(
  timingSource.includes("<p:transition") &&
    timingSource.includes("<p:timing>") &&
    timingSource.includes("<p:animEffect") &&
    timingSource.includes("<p:spTgt") &&
    timingSource.includes("<p:bldP"),
  "timing export writes native transition and ordered effect nodes"
);
console.log("issue_4849_slides_pptx_timing_offline: ok");
