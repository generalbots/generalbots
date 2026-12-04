"use strict";

var harness = require("./webtest-sheet-ingest/00_harness");

require("./webtest-sheet-ingest/10_sim_cells");
require("./webtest-sheet-ingest/11_preview_map");
require("./webtest-sheet-ingest/12_review_batch_policy");

harness.finish();
