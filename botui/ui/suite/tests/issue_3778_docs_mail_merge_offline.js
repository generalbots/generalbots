#!/usr/bin/env node
"use strict";

/*
 * #3778 — Docs mail merge could not load a pasted CSV or an uploaded file:
 * the Load data source element was bound to the hoisted loadSource() function,
 * so clicking it replaced that function with a DOM button. The dialog now
 * keeps separate bindings, calls the existing parser, validates the header row,
 * previews the first record and reports row counts/errors through the status.
 *
 * The regression exercises the actual button and file input in the Node vm DOM:
 * paste, upload, UTF-8 + quoted comma/newline + CRLF, a second load, invalid
 * headers, header-only data and a file-read failure.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3778_docs_mail_merge_offline.js
 */

var h = require("./webtest-docs-forms/00_harness");

require("./webtest-docs-forms/12_merge_dialog");

h.finish();
