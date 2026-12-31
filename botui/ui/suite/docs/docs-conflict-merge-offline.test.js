"use strict";
/* Offline checks for #3060/#3014: concurrent distinct-paragraph saves merge
 * cleanly even when the hidden page-setup marker is added on save or differs
 * between DOM serialization and saved markup. Same-paragraph edits still keep
 * an explicit data-gb-conflict="both" wrapper. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const DOCS = __dirname;
const ROOT = path.resolve(DOCS, "..", "..", "..", "..");

function marker(style) {
  return '<div class="docs-page-setup" contenteditable="false" aria-hidden="true"' +
    ' data-page-size="a4" data-page-orient="portrait" data-page-margin="96"' +
    ' style="' + style + '"></div>';
}

function loadMerge() {
  const context = { console };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(
    fs.readFileSync(path.join(DOCS, "docs-conflict-merge.js"), "utf8"),
    context,
    { filename: "docs-conflict-merge.js" }
  );
  return context.DocsConflictMerge;
}

function runMerge(engine, base, local, remote) {
  const conflicts = [];
  const result = engine.merge(base, local, remote, (kind, baseBlock, localBlock, remoteBlock) => {
    const conflict = {
      id: "cf-" + (conflicts.length + 1), kind: kind,
      base: baseBlock, local: localBlock, remote: remoteBlock
    };
    conflicts.push(conflict);
    return conflict;
  });
  return { result, conflicts };
}

function count(text, needle) {
  if (!needle) return 0;
  return text.split(needle).length - 1;
}

function testDistinctParagraphsIgnorePageSetupMarker() {
  const engine = loadMerge();
  const canonical = marker("display:none");
  const dom = marker("display: none;");
  const base = "<p>UAT3060 paragraph 1</p><p>ALPHA BETA GAMMA baseline</p><p>Tail</p>";
  const local = canonical +
    "<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline</p><p>Tail</p>";
  const remote = canonical +
    "<p>UAT3060 paragraph 1</p><p>ALPHA BETA GAMMA baseline XYZ</p><p>Tail</p>";
  const { result, conflicts } = runMerge(engine, base, local, remote);
  assert.equal(conflicts.length, 0, "different paragraphs must not create a conflict");
  assert.equal(result.html.includes("data-gb-conflict"), false);
  assert.equal(count(result.html, "docs-page-setup"), 1);
  assert.equal(count(result.html, "paragraph 1 OWNER1"), 1);
  assert.equal(count(result.html, "baseline XYZ"), 1);
  assert.ok(result.html.indexOf("paragraph 1 OWNER1") < result.html.indexOf("baseline XYZ"));
  assert.equal(
    result.html,
    canonical +
      "<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline XYZ</p><p>Tail</p>",
    "merged body is canonical and ordered"
  );

  // A client that already received the peer edit live carries both edits while
  // the server body only has the first; saving it must not duplicate anything.
  const { result: live, conflicts: liveConflicts } = runMerge(
    engine,
    dom + base,
    dom + "<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline XYZ</p><p>Tail</p>",
    canonical + "<p>UAT3060 paragraph 1 OWNER1</p><p>ALPHA BETA GAMMA baseline</p><p>Tail</p>"
  );
  assert.equal(liveConflicts.length, 0);
  assert.equal(count(live.html, "paragraph 1 OWNER1"), 1);
  assert.equal(count(live.html, "baseline XYZ"), 1);
  assert.equal(count(live.html, "data-gb-conflict"), 0);
  assert.equal(count(live.html, "docs-page-setup"), 1, "duplicate/styled markers heal to one");

  const { result: healed } = runMerge(
    engine,
    "<p>One</p><p>Two</p>",
    canonical + dom + "<p>One edited</p><p>Two</p>",
    canonical + "<p>One</p><p>Two edited</p>"
  );
  assert.equal(count(healed.html, "docs-page-setup"), 1);
  assert.equal(count(healed.html, "One edited"), 1);
  assert.equal(count(healed.html, "Two edited"), 1);
}

function testSameParagraphConflictRemainsExplicit() {
  const engine = loadMerge();
  const canonical = marker("display:none");
  const base = "<p>First</p><p>Second</p>";
  const local = canonical + "<p>First local</p><p>Second</p>";
  const remote = canonical + "<p>First remote</p><p>Second</p>";
  const { result, conflicts } = runMerge(engine, base, local, remote);
  assert.equal(conflicts.length, 1, "same paragraph stays an explicit conflict");
  assert.equal(conflicts[0].kind, "overlap");
  assert.equal(count(result.html, 'data-gb-conflict="both"'), 1);
  assert.equal(count(result.html, 'data-gb-conflict-side="local"'), 1);
  assert.equal(count(result.html, 'data-gb-conflict-side="remote"'), 1);
  assert.equal(count(result.html, "First local"), 1);
  assert.equal(count(result.html, "First remote"), 1);
  assert.equal(count(result.html, "Second"), 1);
  assert.equal(count(result.html, "docs-page-setup"), 1);
}

function testGuardRecoveryAndWiring() {
  const context = { console };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(
    fs.readFileSync(path.join(DOCS, "docs-conflict-merge.js"), "utf8"),
    context,
    { filename: "docs-conflict-merge.js" }
  );
  vm.runInContext(
    fs.readFileSync(path.join(DOCS, "docs-conflict-guard.js"), "utf8"),
    context,
    { filename: "docs-conflict-guard.js" }
  );
  const guard = context.DocsConflictGuard;
  const canonical = marker("display:none");
  const docId = "doc-3060";
  guard.adopt({ dataset: {}, innerHTML: "<p>First</p><p>Second</p>" }, { id: docId, version: 1 });
  return guard.recover(
    docId,
    { baseContent: "<p>First</p><p>Second</p>" },
    canonical + "<p>First local</p><p>Second</p>",
    {
      current_version: 2,
      current_content: canonical + "<p>First</p><p>Second remote</p>"
    }
  ).then((recovered) => {
    assert.equal(recovered.conflicts.length, 0);
    assert.equal(count(recovered.body, "First local"), 1);
    assert.equal(count(recovered.body, "Second remote"), 1);
    assert.equal(count(recovered.body, "data-gb-conflict"), 0);
    assert.equal(count(recovered.body, "docs-page-setup"), 1);

    const conflictId = "doc-3060-overlap";
    guard.adopt({ dataset: {}, innerHTML: "<p>First</p><p>Second</p>" }, { id: conflictId, version: 1 });
    return guard.recover(
      conflictId,
      { baseContent: "<p>First</p><p>Second</p>" },
      canonical + "<p>First local</p><p>Second</p>",
      {
        current_version: 2,
        current_content: canonical + "<p>First remote</p><p>Second</p>"
      }
    );
  }).then((conflict) => {
    assert.equal(conflict.conflicts.length, 1);
    assert.equal(count(conflict.body, 'data-gb-conflict="both"'), 1);
    assert.ok(guard.status(docId).length >= 0);

    const staticMerge = fs.readFileSync(path.join(DOCS, "docs-conflict-merge.js"), "utf8");
    assert.ok(staticMerge.includes("NS.takePageSetup = takePageSetup"));
    const sender = fs.readFileSync(path.join(DOCS, "modules", "02a_save_conflict.js"), "utf8");
    assert.ok(sender.includes("mergedRecovery = true"));
    const save = fs.readFileSync(path.join(DOCS, "modules", "02_save.js"), "utf8");
    assert.ok(save.includes("docsSyncEditorAfterMerge"));
    const html = fs.readFileSync(path.join(DOCS, "docs.html"), "utf8");
    assert.match(html, /docs-conflict-merge\.js/);
    assert.ok(fs.existsSync(path.join(ROOT, "botserver/crates/botdocs/src/storage_save_version.rs")));
  });
}

testDistinctParagraphsIgnorePageSetupMarker();
testSameParagraphConflictRemainsExplicit();
testGuardRecoveryAndWiring().then(() => {
  console.log("docs-conflict-merge-offline: OK");
}).catch((error) => {
  console.error(error);
  process.exit(1);
});
