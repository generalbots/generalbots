"use strict";

var harness = require("./webtest-ui-aria/00_harness");

require("./webtest-ui-aria/10_scan");
require("./webtest-ui-aria/20_assert");
require("./webtest-ui-aria/30_wcag");

harness.finish();
