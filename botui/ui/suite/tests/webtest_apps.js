"use strict";

var harness = require("./webtest-apps/00_harness");

[
  "timer",
  "notes",
  "notepad",
  "recycle",
  "concierge",
  "snapshot",
  "calculator",
  "weather",
  "store",
  "timeclock",
  "lists",
  "photos",
  "translation",
].forEach(function (name) {
  require("./webtest-apps/" + name);
});

harness.finish();
