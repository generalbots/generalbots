"use strict";

var harness = require("./webtest-route-contract/00_harness");

require("./webtest-route-contract/10_observe_surface");
require("./webtest-route-contract/11_observe_stubs");
require("./webtest-route-contract/12_observe_contract");
require("./webtest-route-contract/20_criteria");

harness.finish();
