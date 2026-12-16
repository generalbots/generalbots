"use strict";

var harness = require("./webtest-docs-large/00_harness");

require("./webtest-docs-large/01_dom");
require("./webtest-docs-large/02_fixture");
require("./webtest-docs-large/10_fixture_window");
require("./webtest-docs-large/11_save");
require("./webtest-docs-large/12_degradation_baseline");
require("./webtest-docs-large/13_inspector");
require("./webtest-docs-large/14_deferred");
require("./webtest-docs-virtualize/10_model");

harness.finish();
