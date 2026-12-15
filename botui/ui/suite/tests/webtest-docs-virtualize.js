"use strict";

var harness = require("./webtest-docs-large/00_harness");

require("./webtest-docs-virtualize/10_model");
require("./webtest-docs-virtualize/20_projection");
require("./webtest-docs-virtualize/30_remount_selection");
require("./webtest-docs-virtualize/31_edge_typing");

harness.finish();
