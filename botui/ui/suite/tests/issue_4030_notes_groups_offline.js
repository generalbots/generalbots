#!/usr/bin/env node
"use strict";

/*
 * #4030 — Sticky Notes project groups.
 *
 * Offline only: the real notes store, group store, group editor, renderer,
 * placement and undo modules run in a VM over a stub DOM. The regression walks
 * the acceptance journey: six synthetic cards (two with identical text),
 * named projects, a filter that never relocates a card in board or list view,
 * a dissolve that only returns cards to Ungrouped, Undo of that dissolve, a
 * retry after a failed preference write, the per-card keyboard menu and the
 * create/rename/dissolve panel.
 *
 * Run: node botui/ui/suite/tests/issue_4030_notes_groups_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const stub = require("./issue_4030_notes_groups_stub_dom.js");

const A = "Project A";
const B = "Project B";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const SEED = [
  { ts: 1700000001000, text: "Shipping the release", color: "#fef3c7", x: 16, y: 16 },
  { ts: 1700000002000, text: "Shipping the release", color: "#bfdbfe", x: 256, y: 16 },
  { ts: 1700000003000, text: "Call the supplier", color: "#d9f99d", x: 16, y: 176 },
  { ts: 1700000004000, text: "Invoice the client", color: "#a7f3d0", x: 496, y: 16 },
  { ts: 1700000005000, text: "Book the venue", color: "#fbcfe8", x: 256, y: 176 },
  { ts: 1700000006000, text: "Weekly review", color: "#fde68a" },
];
const KEY = (n) => String(n.ts);
const { buildEnv, cardFor, coords, keys, plain, rowButton } = stub;

function rows(env) {
  return env.nodes.notesGroupsList.children.filter((row) => row.className === "notes-groups-item");
}

let checks = 0;
async function check(name, fn) {
  try {
    await fn();
    checks += 1;
    console.log("[PASS] " + name);
  } catch (err) {
    console.log("[FAIL] " + name + " :: " + err.message);
    process.exitCode = 1;
  }
}

(async () => {
  const store = { "gb-sticky-notes": JSON.stringify(SEED) };
  const env = buildEnv(store);

  await check("older notes start in Ungrouped and All is the filter", function () {
    assert.strictEqual(env.cards().length, 6, "all six synthetic cards render");
    assert.deepStrictEqual(plain(env.groups.list()), [], "no project exists yet");
    assert.strictEqual(env.groups.selected(), "all", "All is selected");
    const totals = env.groups.count(env.notes.list());
    assert.strictEqual(totals.all, 6);
    assert.strictEqual(totals.ungrouped, 6, "every older note migrated to Ungrouped");
    assert.strictEqual(env.groups.groupOf(KEY(SEED[0])), null);
  });

  await check("create, duplicate rejection and rename keep a clear count", function () {
    const a = env.groups.create(A);
    const b = env.groups.create(B);
    assert.ok(a && b, "two projects are created");
    assert.strictEqual(env.groups.create(A), null, "a duplicate name is refused");
    assert.strictEqual(env.groups.list().length, 2, "the duplicate was not stored");
    assert.strictEqual(env.groups.selected(), b.id, "a new project becomes the filter");
    assert.strictEqual(env.groups.rename(a.id, "Project Alpha"), true);
    assert.deepStrictEqual(plain(env.groups.list().map((g) => g.name)), ["Project Alpha", B]);
    assert.strictEqual(env.groups.rename(b.id, "project alpha"), false, "rename rejects a duplicate");
    assert.strictEqual(env.groups.rename(a.id, A), true, "the fixture name is restored");
  });

  await check("identical text and colour never merge two cards' memberships", function () {
    const groups = env.groups.list();
    const a = groups.filter((g) => g.name === A)[0];
    const b = groups.filter((g) => g.name === B)[0];
    [SEED[0], SEED[1], SEED[2]].forEach((note) => assert.strictEqual(env.groups.move(KEY(note), a.id), true));
    assert.strictEqual(env.groups.move(KEY(SEED[3]), b.id), true);
    assert.strictEqual(env.groups.groupOf(KEY(SEED[0])), a.id, "the first identical card is in A");
    assert.strictEqual(env.groups.groupOf(KEY(SEED[1])), a.id, "the second identical card is in A independently");
    assert.strictEqual(env.groups.groupOf(KEY(SEED[3])), b.id, "a different card is in B");
    env.groups.setSelected(a.id);
    assert.deepStrictEqual(keys(env), [KEY(SEED[0]), KEY(SEED[1]), KEY(SEED[2])], "A shows exactly three cards");
    assert.strictEqual(env.groups.count(env.notes.list()).groups[a.id], 3, "A counts three notes");
    assert.strictEqual(env.groups.count(env.notes.list()).ungrouped, 2, "the remaining notes stay Ungrouped");
  });

  await check("a note created inside a project joins that project", function () {
    const ownStore = { "gb-sticky-notes": JSON.stringify(SEED) };
    const own = buildEnv(ownStore);
    const group = own.groups.create("New work");
    own.groups.setSelected(group.id);
    const ts = own.notes.add("Fresh card");
    assert.ok(ts, "the local note is created");
    assert.strictEqual(own.groups.groupOf(ts), group.id, "the new card joins the selected project");
    assert.strictEqual(own.cards().length, 1, "the filtered board shows only the new card");
  });

  await check("switching groups never relocates a card on the board", function () {
    env.groups.setSelected("all");
    const before = coords(env);
    const groups = env.groups.list();
    const a = groups.filter((g) => g.name === A)[0];
    const b = groups.filter((g) => g.name === B)[0];
    [a.id, b.id, "ungrouped", a.id, "all"].forEach((selection) => {
      env.groups.setSelected(selection);
      const now = coords(env);
      Object.keys(now).forEach((key) => assert.strictEqual(now[key], before[key],
        "card " + key + " moved while filtering " + selection));
    });
    assert.strictEqual(Object.keys(coords(env)).length, 6, "All restores every card");
    const stored = JSON.parse(store["gb-sticky-notes"]);
    SEED.forEach((note) => {
      const saved = stored.filter((item) => item.ts === note.ts)[0];
      assert.strictEqual(saved.x, note.x, "filtering never rewrites x of " + note.ts);
      assert.strictEqual(saved.y, note.y, "filtering never rewrites y of " + note.ts);
    });
    env.groups.setSelected(a.id);
  });

  await check("the same three cards appear in board and list view after reopening", function () {
    const reopened = buildEnv(store);
    const groups = reopened.groups.list();
    const a = groups.filter((g) => g.name === A)[0];
    assert.strictEqual(reopened.groups.selected(), a.id, "the selected project is remembered");
    assert.deepStrictEqual(keys(reopened), [KEY(SEED[0]), KEY(SEED[1]), KEY(SEED[2])],
      "the group shows the same three cards on reopen");
    assert.strictEqual(reopened.cards().length, 3, "board view renders three cards");
    const boardCoords = coords(reopened);
    const list = buildEnv(store, { listView: true });
    assert.deepStrictEqual(keys(list), [KEY(SEED[0]), KEY(SEED[1]), KEY(SEED[2])],
      "list view shows the same three cards");
    list.groups.setSelected("all");
    assert.strictEqual(list.cards().length, 6, "list view still holds every note");
    list.groups.setSelected(a.id);
    assert.strictEqual(list.cards().length, 3);
    assert.deepStrictEqual(coords(reopened), boardCoords, "board coordinates are unchanged after reopening");
  });

  await check("dissolve only returns the cards to Ungrouped", function () {
    const groups = env.groups.list();
    const a = groups.filter((g) => g.name === A)[0];
    env.groups.setSelected("all");
    const before = coords(env);
    const beforeCount = env.notes.list().length;
    env.groups.setSelected(a.id);
    assert.strictEqual(env.groups.dissolve(a.id), true);
    assert.strictEqual(env.groups.list().some((g) => g.id === a.id), false, "the project is gone");
    assert.strictEqual(env.groups.selected(), "ungrouped", "the filter returns to Ungrouped");
    assert.strictEqual(env.notes.list().length, beforeCount, "dissolve never deletes a note");
    [SEED[0], SEED[1], SEED[2]].forEach((note) => {
      assert.ok(env.notes.list().filter((item) => String(item.ts) === KEY(note))[0], "the note survives");
      assert.strictEqual(env.groups.groupOf(KEY(note)), null, "the card is Ungrouped again");
    });
    env.groups.setSelected("all");
    const after = coords(env);
    Object.keys(after).forEach((key) => assert.strictEqual(after[key], before[key],
      "dissolve never moves card " + key));
    assert.deepStrictEqual(JSON.parse(store["gb-sticky-notes"]), SEED, "the notes are not rewritten");
  });

  await check("Undo restores the project, its membership and the coordinates", function () {
    assert.strictEqual(env.undo.undo(), true, "Undo applies");
    const restored = env.groups.list().filter((g) => g.name === A)[0];
    assert.ok(restored, "the project is back");
    assert.strictEqual(env.groups.selected(), restored.id, "its filter is restored");
    assert.deepStrictEqual(keys(env), [KEY(SEED[0]), KEY(SEED[1]), KEY(SEED[2])],
      "the three memberships are restored");
    const stored = JSON.parse(store["gb-sticky-notes"]);
    SEED.forEach((note) => {
      const saved = stored.filter((item) => item.ts === note.ts)[0];
      assert.strictEqual(saved.x, note.x, "Undo keeps x of " + note.ts);
      assert.strictEqual(saved.y, note.y, "Undo keeps y of " + note.ts);
    });
  });

  await check("a failed preference write is announced and can be retried", function () {
    const failedStore = { "gb-sticky-notes": JSON.stringify(SEED) };
    const failed = buildEnv(failedStore);
    failed.storage.fail(true);
    assert.strictEqual(failed.groups.create("Broken"), null, "the write reports failure");
    assert.strictEqual(failed.nodes.notesGroupsRetry.hidden, false, "a Retry action is offered");
    assert.ok(String(failed.nodes.notesGroupsStatus.textContent).indexOf("Could not save") === 0,
      "the failure is announced: " + failed.nodes.notesGroupsStatus.textContent);
    assert.strictEqual(JSON.parse(failedStore["gb-sticky-notes-groups"] || "{}").groups, undefined,
      "nothing phantom was stored");
    failed.storage.fail(false);
    assert.strictEqual(failed.groups.retry(), true, "Retry saves the pending preference");
    assert.deepStrictEqual(plain(failed.groups.list().map((g) => g.name)), ["Broken"]);
    assert.strictEqual(failed.nodes.notesGroupsRetry.hidden, true, "Retry hides after success");
  });

  await check("the card menu is a labelled select and moves keyboard-only", function () {
    const reopened = buildEnv(store);
    reopened.groups.setSelected("all");
    const groups = reopened.groups.list();
    const b = groups.filter((g) => g.name === B)[0];
    const a = groups.filter((g) => g.name === A)[0];
    const card = cardFor(reopened, KEY(SEED[4]));
    assert.ok(card.groupSelect, "the card renders a group menu");
    const options = card.groupSelect.options.map((option) => option.label);
    assert.ok(options.indexOf("Ungrouped") === 0, "Ungrouped is the first choice");
    assert.ok(options.indexOf(B) > -1 && options.indexOf(A) > -1, "every project is offered");
    card.groupSelect.value = a.id;
    card.groupSelect.fire("change");
    assert.strictEqual(reopened.groups.groupOf(KEY(SEED[4])), a.id, "the change moves the note");
    const again = cardFor(reopened, KEY(SEED[4]));
    const chosen = again.groupSelect.options.filter((option) => option.selected)[0];
    assert.strictEqual(chosen.value, a.id, "the menu reflects the new project");
  });

  await check("the panel creates, renames and dissolves with visible counts", function () {
    const panel = buildEnv(store);
    assert.strictEqual(panel.editor.toggle(), true, "Groups opens the panel");
    assert.strictEqual(panel.nodes.notesGroupsPanel.hidden, false, "the panel is visible");
    panel.nodes.notesGroupName.value = "Panel project";
    panel.nodes.notesGroupCreate.fire("click");
    const created = panel.groups.list().filter((g) => g.name === "Panel project")[0];
    assert.ok(created, "Create adds the group");
    assert.strictEqual(panel.nodes.notesGroupName.value, "", "the field resets");
    const row = rows(panel).filter((item) => item.getAttribute("data-group-id") === created.id)[0];
    assert.ok(row, "the panel lists the new group");
    assert.ok(/0 notes/.test(row.children[1].textContent), "it shows the note count: " + row.children[1].textContent);
    rowButton(row, "Rename").fire("click");
    assert.strictEqual(panel.editor.editing(), created.id, "Rename enters edit mode");
    assert.strictEqual(panel.nodes.notesGroupName.value, "Panel project", "the field is prefilled");
    panel.nodes.notesGroupName.value = "Renamed project";
    panel.nodes.notesGroupCreate.fire("click");
    assert.ok(panel.groups.list().some((g) => g.name === "Renamed project"), "the rename is saved");
    const renamed = rows(panel).filter((item) => item.getAttribute("data-group-id") === created.id)[0];
    rowButton(renamed, "Dissolve").fire("click");
    assert.ok(panel.confirmations.length === 1, "dissolve asks before removing");
    assert.strictEqual(panel.groups.list().some((g) => g.id === created.id), false, "the group is gone");
    assert.strictEqual(panel.notes.list().length, 6, "no note was deleted");
  });

  await check("an empty group explains itself and offers Show all notes", function () {
    const emptyStore = { "gb-sticky-notes": JSON.stringify(SEED) };
    const empty = buildEnv(emptyStore);
    const group = empty.groups.create("Nobody here");
    empty.groups.setSelected(group.id);
    assert.strictEqual(empty.cards().length, 0, "the board has no cards");
    assert.strictEqual(empty.nodes.notesCount.textContent, "0 of 6 notes", "the count explains the filter");
    assert.ok(empty.board.children.some((child) => child.textContent === "No notes in this group"),
      "the empty state is specific to the group");
    const action = empty.board.children.filter((child) => child.textContent === "Show all notes")[0];
    assert.ok(action, "there is a clear filter action");
    action.fire("click");
    assert.strictEqual(empty.groups.selected(), "all", "the action clears the filter");
    assert.strictEqual(empty.cards().length, 6, "every card is back");
  });

  await check("all new copy exists in all ten locale catalogs", function () {
    const keysNeeded = [
      "notes-count", "notes-count-one", "notes-count-filtered", "notes-groups-filter",
      "notes-groups-all", "notes-groups-ungrouped", "notes-groups-option", "notes-groups-count",
      "notes-groups-count-one", "notes-groups-manage", "notes-groups-panel", "notes-groups-new",
      "notes-groups-create", "notes-groups-rename", "notes-groups-rename-name", "notes-groups-save",
      "notes-groups-cancel", "notes-groups-dissolve", "notes-groups-dissolve-name",
      "notes-groups-dissolve-confirm", "notes-groups-empty-title", "notes-groups-empty-desc",
      "notes-groups-empty-action", "notes-groups-none-yet", "notes-groups-invalid",
      "notes-groups-duplicate", "notes-groups-created", "notes-groups-renamed",
      "notes-groups-dissolved", "notes-groups-moved", "notes-groups-failed", "notes-groups-retry",
      "notes-groups-move-note",
    ];
    const withCount = ["notes-count", "notes-groups-count", "notes-groups-option"];
    LOCALES.forEach((locale) => {
      const lines = fs.readFileSync(path.join(stub.ROOT, "botlib/locales", locale, "apps.ftl"), "utf8").split("\n");
      keysNeeded.forEach((key) => {
        const line = lines.filter((entry) => entry.indexOf(key + " = ") === 0)[0] || "";
        assert.ok(line, locale + " is missing " + key);
        if (withCount.indexOf(key) > -1) assert.ok(line.indexOf("{count}") > 0, locale + " " + key + " must count");
        if (key === "notes-groups-option") assert.ok(line.indexOf("{name}") > 0, locale + " option needs a name");
        if (key === "notes-groups-move-note") assert.ok(line.indexOf("{title}") > 0, locale + " move needs a title");
      });
    });
  });

  console.log((process.exitCode ? "FAILED " : "OK ") + checks + " checks");
  process.exit(process.exitCode || 0);
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
