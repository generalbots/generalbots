"use strict";

const TESTS = [].concat(
  require("./webtest-video/10_cases_core"),
  require("./webtest-video/20_cases_ui"),
);
const main = require("./webtest-video/40_runner");

main(TESTS).catch(e => { console.error("Fatal:", e.message); process.exit(1); });
