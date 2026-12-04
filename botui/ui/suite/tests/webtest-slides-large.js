"use strict";

var harness = require("./webtest-slides-large/00_harness");

require("./webtest-slides-large/01_sources");
require("./webtest-slides-large/02_sandbox");
require("./webtest-slides-large/10_media");
require("./webtest-slides-large/11_writes");
require("./webtest-slides-large/12_render");
require("./webtest-slides-large/13_delta_vm");
require("./webtest-slides-large/14_static_deferred");

harness.finish();
