"use strict";

const fs = require("fs");
const vm = require("vm");

const source = fs.readFileSync(__dirname + "/../ui/suite/js/collab-undo.js", "utf8");
const sandbox = {
  window: {
    addEventListener: function () {},
  },
  Promise,
  Object,
  String,
  Number,
  Date,
  Array,
  isFinite,
  console,
};
sandbox.window.window = sandbox.window;
vm.runInNewContext(source, sandbox, { filename: "collab-undo.js" });

const engine = sandbox.window.GBUndoEngine;
let attempts = 0;
engine.configure({
  actor: "alice",
  autoFlush: false,
  apply: function () {},
  persist: function () {
    attempts += 1;
    return Promise.reject(new Error("offline"));
  },
});
engine.setOnline(false);
engine.noteLocal("0,0", "old", "new");
engine.setOnline(true);

engine.flush().then(function (result) {
  if (attempts !== 1) throw new Error("expected one replay attempt");
  if (result.failed !== 1 || result.synced !== 0) throw new Error("failed replay was reported incorrectly");
  if (engine.queueSize() !== 1 || engine.isOnline()) throw new Error("failed replay was not retained offline");
  console.log("collab_undo_replay: passed");
}).catch(function (error) {
  console.error(error.stack || error);
  process.exitCode = 1;
});
