"use strict";
/*
 * Offline regression for #4147 — "Remove hardcoded navy-blue dialog/frame
 * styling; theme all dialogs".
 *
 * Every dialog, modal, popover and frame surface must be painted with the
 * --id-* identity tokens so it adapts to the active light/dark theme. This
 * test is pure Node (no DOM, no browser, no network) and scans the source
 * files that build those surfaces.
 *
 * Run: node botui/ui/suite/tests/issue_4147_dialog_theme_offline.js
 */

const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "..");
const TOKENS_CSS = path.join(ROOT, "css/identity-tokens.css");

/* Files that render dialog/frame chrome (inline <style>, CSS files, or
 * style="" attributes). Slide/MASTERS presentation colors are included:
 * the presenter, preview card and slide frames must follow the theme too. */
const DIALOG_FILES = [
  "js/collab-share.js",
  "js/collab-versions.js",
  "js/collab-activity.js",
  "js/collab-follow.js",
  "js/collab-conflict.js",
  "js/collab-comments/01_helpers.js",
  "js/collab-comments/99_panel.js",
  "js/usage-stats.js",
  "js/privacy-controls.js",
  "js/data-export.js",
  "js/auto-update.js",
  "js/auto-update-settings.js",
  "js/lock-screen.js",
  "js/docs-advanced.js",
  "js/slides-advanced.js",
  "drive/modules/08_modals.js",
  "drive/modules/11_external.js",
  "drive/modules/12_offline_sync_folder.js",
  "drive/modules/05c_upload_queue.js",
  "drive/modules/05d_upload_files.js",
  "sheet/css/05_modal_find_replace.css",
  "sheet/js/modules-sheet-advanced/22_panels.js",
  "sheet/js/modules-sheet-advanced/90_validation_manager.js",
  "sheet/js/modules-sheet-advanced/18_charts.js",
  "sheet/js/modules-sheet-advanced/33_charting_svg.js",
  "chat/modules/60_computer_use.js",
  "chat/modules/61_terminal_use.js",
  "chat/modules/62_sandbox.js",
  "docs/modules/15_readonly.js",
  "biometry/biometry.html",
  "assistant/assistant-blocks.css",
];

/* Navy-blue/slate palette from the issue plus the legacy Slate text shades
 * that travelled with it. Colours are matched case-insensitively. */
const NAVY_HEX = [
  "0f172a", "1e293b", "334155", "14142a", "16213e", "1a2f47",
  "475569", "64748b", "94a3b8", "f8fafc", "e2e8f0", "cbd5e1",
  "93c5fd", "60a5fa", "0b1220", "16202f", "1e3a8a",
];
const NAVY_RE = new RegExp("#(?:<HEX>)\\b".replace("<HEX>", NAVY_HEX.join("|")), "i");
const NAVY_RGBA_RE = /rgba\(\s*15\s*,\s*23\s*,\s*42/i;

/* Any literal colour in a dialog declaration is a design-system violation
 * (white stays allowed: it is the only on-danger/knob literal left). */
const LITERAL_DECL_RE =
  /(?:background|color|border(?:-[a-z]+)?|box-shadow|fill|stroke)\s*:\s*#(?!fff\b|ffffff\b)[0-9a-f]{3,8}/i;

/* Token layer must define these in both the light and dark blocks. */
const DUAL_TOKENS = [
  "--id-accent", "--id-ink", "--id-text", "--id-muted", "--id-paper",
  "--id-surface-solid", "--id-line", "--id-fill",
];
/* Tokens the rewritten dialog surfaces consume (at least one definition). */
const SINGLE_TOKENS = [
  "--id-surface", "--id-line-soft", "--id-accent-hover", "--id-accent-text",
  "--id-accent-soft", "--id-on-accent", "--id-overlay-heavy",
  "--id-danger-text", "--id-danger-line", "--id-success", "--id-success-soft",
  "--id-success-text", "--id-warn", "--id-warn-soft", "--id-warn-text",
  "--id-shadow-float", "--id-radius-control", "--id-radius-sm",
  "--id-radius-pill", "--id-font-sans", "--id-font-mono", "--id-focus",
];

/* Dialog roots that must be painted with a theme surface token. */
const SURFACE_ROOTS = [
  ["js/collab-share.js", "#gb-share-dialog{"],
  ["js/collab-versions.js", "#gb-versions-panel{"],
  ["js/collab-activity.js", "#gb-activity-panel{"],
  ["js/collab-comments/01_helpers.js", "#gb-comments-panel{"],
  ["drive/modules/08_modals.js", 'container.style.cssText = "background: var(--id-surface-solid)'],
  ["drive/modules/11_external.js", "background:var(--id-surface-solid);border:1px solid var(--id-line)"],
  ["drive/modules/12_offline_sync_folder.js", "background:var(--id-surface-solid);border:1px solid var(--id-line)"],
  ["chat/modules/62_sandbox.js", "background:var(--id-surface-solid);border-left:1px solid var(--id-line)"],
];

/* Slide presenter/preview frames follow the paper surface. */
const SLIDE_FRAME = "position:fixed;top:0;left:0;right:0;bottom:0;background:var(--id-paper)";

let failures = 0;
let passes = 0;

function check(name, fn) {
  try {
    const detail = fn();
    passes += 1;
    console.log("PASS " + name + (detail ? " — " + detail : ""));
  } catch (err) {
    failures += 1;
    console.error("FAIL " + name + ": " + err.message);
  }
}

function read(rel) {
  const abs = path.join(ROOT, rel);
  if (!fs.existsSync(abs)) throw new Error("missing file: " + rel);
  return fs.readFileSync(abs, "utf8");
}

function fail(msg) {
  throw new Error(msg);
}

/* 1. No navy/slate literal anywhere in a dialog/frame source file. */
check("no navy/slate literals in dialog sources", () => {
  const hits = [];
  for (const rel of DIALOG_FILES) {
    read(rel).split("\n").forEach((line, i) => {
      if (NAVY_RE.test(line) || NAVY_RGBA_RE.test(line)) {
        hits.push(rel + ":" + (i + 1) + " " + line.trim().slice(0, 110));
      }
    });
  }
  if (hits.length) fail(hits.length + " hardcoded navy/slate line(s):\n  " + hits.join("\n  "));
  return DIALOG_FILES.length + " files clean";
});

/* 2. No literal colour values in dialog declarations (white excepted). */
check("dialog declarations use tokens, not literal colours", () => {
  const hits = [];
  for (const rel of DIALOG_FILES) {
    read(rel).split("\n").forEach((line, i) => {
      if (LITERAL_DECL_RE.test(line)) {
        hits.push(rel + ":" + (i + 1) + " " + line.trim().slice(0, 110));
      }
    });
  }
  if (hits.length) fail(hits.length + " literal colour declaration(s):\n  " + hits.join("\n  "));
  return "0 literal declarations";
});

/* 3. Every dialog file consumes identity tokens. */
check("token coverage per dialog file", () => {
  const missing = [];
  for (const rel of DIALOG_FILES) {
    const src = read(rel);
    const used = new Set();
    const re = /var\((--id-[a-z0-9-]+)/g;
    let m;
    while ((m = re.exec(src))) used.add(m[1]);
    if (used.size < 2) missing.push(rel + " (" + used.size + " token(s))");
  }
  if (missing.length) fail("insufficient --id-* usage: " + missing.join(", "));
  return DIALOG_FILES.length + " files reference --id-* tokens";
});

/* 4. Dialog roots are painted with surfaces, not a fixed colour. */
check("dialog roots use surface tokens", () => {
  const bad = [];
  for (const [rel, marker] of SURFACE_ROOTS) {
    const src = read(rel);
    const at = src.indexOf(marker);
    if (at === -1) { bad.push(rel + " missing marker " + marker); continue; }
    if (src.slice(at, at + 220).indexOf("var(--id-surface-solid)") === -1) {
      bad.push(rel + " root has no --id-surface-solid");
    }
  }
  if (bad.length) fail(bad.join("; "));
  return SURFACE_ROOTS.length + " roots themed";
});

/* 5. Slide presenter/preview frame follows the theme's paper surface. */
check("slide frames use --id-paper", () => {
  const src = read("js/slides-advanced.js");
  if (src.indexOf(SLIDE_FRAME) === -1) fail("presenter frame did not use --id-paper");
  if (!/var\(--id-surface-solid\)/.test(src)) fail("slide masters did not use surface tokens");
  return "presenter + masters themed";
});

/* 6. Sheet panel fallbacks land on tokens, not navy values. */
check("sheet panel fallbacks resolve to identity tokens", () => {
  const rels = [
    "sheet/js/modules-sheet-advanced/22_panels.js",
    "sheet/js/modules-sheet-advanced/90_validation_manager.js",
    "sheet/js/modules-sheet-advanced/18_charts.js",
    "sheet/js/modules-sheet-advanced/33_charting_svg.js",
  ];
  const bad = [];
  for (const rel of rels) {
    const src = read(rel);
    if (!/var\(--sheet-(?:bg|bg-elevated|border|fg|muted),\s*var\(--id-/.test(src)) {
      bad.push(rel + " fallback is not a token");
    }
  }
  if (bad.length) fail(bad.join("; "));
  return rels.length + " sheet modules tokenised";
});

/* 7. The token layer defines the contract in light and dark. */
check("token layer defines light and dark contracts", () => {
  const css = read("css/identity-tokens.css");
  const problems = [];
  for (const token of DUAL_TOKENS) {
    const re = new RegExp("--" + token.slice(2) + "\\s*:", "g");
    const count = (css.match(re) || []).length;
    if (count < 2) problems.push(token + " defined " + count + "× (need light+dark)");
  }
  for (const token of SINGLE_TOKENS) {
    if (css.indexOf(token + ":") === -1) problems.push(token + " not defined");
  }
  if (problems.length) fail(problems.join("; "));
  return DUAL_TOKENS.length + " dual + " + SINGLE_TOKENS.length + " single tokens present";
});

/* 8. No legacy colour fallback on a token survives in the dialog files. */
check("no colour fallbacks on --id-* tokens", () => {
  const re = /var\(--id-[a-z0-9-]+,\s*#[0-9a-f]{3,8}\)/i;
  const hits = [];
  for (const rel of DIALOG_FILES) {
    read(rel).split("\n").forEach((line, i) => {
      if (re.test(line)) hits.push(rel + ":" + (i + 1));
    });
  }
  if (hits.length) fail("legacy fallback(s): " + hits.join(", "));
  return "0 legacy colour fallbacks";
});

console.log("\n" + passes + " passed, " + failures + " failed");
if (failures) process.exitCode = 1;
