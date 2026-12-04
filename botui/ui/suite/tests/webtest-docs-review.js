"use strict";

var harness = require("./webtest-docs-review/00_harness");

require("./webtest-docs-review/10_review");
require("./webtest-docs-review/11_review_deferred");

harness.report();
