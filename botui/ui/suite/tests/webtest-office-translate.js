"use strict";

var harness = require("./webtest-office-translate/00_harness");

require("./webtest-office-translate/10_translate_runtime");
require("./webtest-office-translate/20_glossary_variant_runtime");
require("./webtest-office-translate/30_static_gaps");

harness.finish();
