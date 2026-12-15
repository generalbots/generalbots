"use strict";

/*
 * #3700 — Office large-file quality gate.
 *
 * Replaces source-string ceilings ("this file mentions 50 MB") with executable
 * assertions over generated fixtures: 50 MB / 50 MiB XLSX, 400-page DOCX and a
 * 100-slide PPTX. Each case records real bytes, SHA-256, structural counts and
 * the shipped code path's measured limits. Any threshold breach is a failure;
 * a missing case or a skipped assertion also fails the run.
 *
 * Run from the repository root:
 *   node botui/ui/suite/tests/office_largefile_gate.js
 */

var gate = require("./office_largefile_gate/00_gate");

require("./office_largefile_gate/10_xlsx");
require("./office_largefile_gate/20_docx");
require("./office_largefile_gate/30_pptx");

gate.finish();
