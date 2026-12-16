"use strict";

/* #3709 — offline regression for the virtualized real Docs editor: revisioned
 * model feed, block-scoped comment anchors, outline from the model and measured
 * font/image heights. See the GAP note at the end for the live-browser pass. */

var harness = require("./issue_3709_docs_virtual/00_harness");

require("./issue_3709_docs_virtual/10_revision");
require("./issue_3709_docs_virtual/20_anchors");
require("./issue_3709_docs_virtual/30_outline");
require("./issue_3709_docs_virtual/40_heights");

harness.finish();
