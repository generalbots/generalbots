"use strict";

// #3235 — Integrations app: the 29 provider keys `config.csv` used to hold are
// catalog fields now. This suite runs the shipped suite modules in a Node `vm`
// (no browser, no server, no cargo) and asserts, with one catalog provider per
// credential family:
//
//   * every declared field renders with its label, required/secret marker and
//     the right input type (a secret is always a password input);
//   * the connect form is offered for a provider wired to a channel/carrier
//     module even though its seed declares no LLM action;
//   * submitting builds the body `POST /api/bots/:id/integration-connections`
//     expects, with secrets only under `secrets` (Vault).
//
// The catalog payload is captured from the compile-time seed; the botserver
// test `integration_catalog::connect_form_fixture` re-checks it against
// `provider_by_id`, so a stale capture fails instead of passing quietly.

var harness = require("./webtest-integrations-connect/00_harness");
var fields = require("./webtest-integrations-connect/10_fields");
var submit = require("./webtest-integrations-connect/20_connect_submit");

submit(fields.app)
  .then(harness.report)
  .catch(function (error) {
    console.error("[FAIL] the harness stopped before reporting:", error && error.message);
    process.exitCode = 1;
  });
