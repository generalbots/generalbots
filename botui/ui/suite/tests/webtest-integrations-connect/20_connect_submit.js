"use strict";

// #3235 — does the rendered form submit the body the server expects?
// `POST /api/bots/:id/integration-connections` (botintegrations
// `handlers_connections.rs`) reads provider_slug, display_name, auth_kind,
// secrets, configuration, granted_scopes and visibility; secrets must travel in
// `secrets` (Vault) and never in `configuration`, which the connection row
// keeps in the clear.

var harness = require("./00_harness");

var assert = harness.assert;
var assertEqual = harness.assertEqual;

var BODY_KEYS = ["auth_kind", "configuration", "display_name", "granted_scopes", "provider_slug", "secrets", "visibility"];

function fill(form, provider) {
  var values = {};
  provider.auth.fields.forEach(function (field, index) {
    var value = field.secret ? "secret-value-" + index : "config-value-" + index;
    values[field.key] = value;
    form.elements[field.key].value = value;
  });
  return values;
}

function keys(value) {
  return Object.keys(value || {}).sort();
}

module.exports = async function submitTests(app) {
  var providers = app.providers.filter(function (provider) {
    return ["whatsapp", "msteams", "twilio", "weather"].indexOf(provider.id) !== -1;
  });

  for (var index = 0; index < providers.length; index++) {
    var provider = providers[index];
    await runProvider(app, provider);
  }

  await harness.testAsync("a provider without a consumer never posts credentials", async function () {
    var unwired = app.NS.normalizeProvider({
      id: "unwired",
      name: "Unwired",
      module: null,
      llm_available: false,
      auth: { method: "api_key", fields: [{ key: "api_key", label: "API Key", secret: true, required: true }] },
    });
    app.state.providers.push(unwired);
    app.state.providerMap.set(unwired.id, unwired);
    app.open(unwired.id);
    var before = app.requests.length;
    await app.NS.submitConnectForm(harness.makeRoot(), harness.buildForm(app.NS.detailsHelpers.credentialForm(unwired, "uid", "Connect", "note")));
    assertEqual(app.requests.length, before, "an unwired provider must not reach the control plane");
  });

  await harness.testAsync("cancelling setup clears fields without creating a connection", async function () {
    var provider = app.provider("twilio");
    var form = harness.buildForm(app.NS.detailsHelpers.credentialForm(provider, "uid", "Connect", "note"));
    fill(form, provider);
    form.elements.display_name.value = "Temporary connection";
    var before = app.requests.length;
    app.NS.cancelConnectForm(harness.makeRoot(), form);
    assertEqual(app.requests.length, before, "cancel must not call the control plane");
    provider.auth.fields.forEach(function (field) {
      assertEqual(form.elements[field.key].value, "", field.key + ": cancelled secret/config field is cleared");
    });
    assertEqual(form.elements.display_name.value, "Temporary connection", "display name remains for a later retry");
    assert(app.announcements.some(function (message) {
      return message.indexOf("Connection setup cancelled") === 0;
    }), "cancel is announced");
  });
};

async function runProvider(app, provider) {
  var helpers = app.NS.detailsHelpers;

  await harness.testAsync(provider.id + ": submit posts the secrets and settings the server expects", async function () {
    var section = helpers.renderConnectSection(provider, "uid");
    var form = harness.buildForm(section);
    var values = fill(form, provider);
    var displayName = "Workspace " + provider.name;
    form.elements.display_name.value = displayName;
    form.elements.visibility.value = "branch";
    app.open(provider.id);

    var before = app.requests.length;
    await app.NS.submitConnectForm(harness.makeRoot(), form);
    assertEqual(app.requests.length, before + 1, provider.id + ": exactly one request");

    var request = app.requests[app.requests.length - 1];
    assertEqual(request.url, "/api/bots/" + app.NS.context.botId + "/integration-connections",
      provider.id + ": endpoint");
    assertEqual(request.config.method, "POST", provider.id + ": verb");

    var body = request.config.body;
    assertEqual(keys(body).join(","), BODY_KEYS.join(","), provider.id + ": body keys");
    assertEqual(body.provider_slug, provider.id, provider.id + ": provider_slug");
    assertEqual(body.auth_kind, provider.auth.method, provider.id + ": auth_kind");
    assertEqual(body.display_name, displayName, provider.id + ": display_name");
    assertEqual(body.visibility, "branch", provider.id + ": visibility");
    assertEqual(body.granted_scopes.length, 0, provider.id + ": granted_scopes");

    var secretKeys = provider.auth.fields.filter(function (field) { return field.secret; }).map(function (field) { return field.key; });
    var configKeys = provider.auth.fields.filter(function (field) { return !field.secret; }).map(function (field) { return field.key; });
    assertEqual(keys(body.secrets).join(","), secretKeys.sort().join(","), provider.id + ": secrets keys");
    assertEqual(keys(body.configuration).join(","), configKeys.sort().join(","), provider.id + ": configuration keys");
    provider.auth.fields.forEach(function (field) {
      var target = field.secret ? body.secrets : body.configuration;
      assertEqual(target[field.key], values[field.key], provider.id + "." + field.key + ": submitted value");
    });

    assertEqual(form.errorLine.hidden, true, provider.id + ": no error line after a successful submit");
    assertEqual(form.progress.hidden, true, provider.id + ": progress line cleared");
    assert(form.successLine.hidden === false, provider.id + ": confirmation shown");
    provider.auth.fields.filter(function (field) { return field.secret; }).forEach(function (field) {
      assertEqual(form.elements[field.key].value, "", provider.id + "." + field.key + ": secrets wiped from the form");
    });
    assert(app.announcements.some(function (message) {
      return message.indexOf(provider.name + " connected") === 0;
    }), provider.id + ": the connection is announced");
  });

  await harness.testAsync(provider.id + ": a missing required field blocks the submit", async function () {
    var required = provider.auth.fields.filter(function (field) { return field.required; });
    assert(required.length > 0, provider.id + ": the seed must require at least one field");
    var form = harness.buildForm(helpers.renderConnectSection(provider, "uid"));
    fill(form, provider);
    form.elements[required[required.length - 1].key].value = "";
    app.open(provider.id);
    var before = app.requests.length;
    await app.NS.submitConnectForm(harness.makeRoot(), form);
    assertEqual(app.requests.length, before, provider.id + ": validation must run before the request");
    assertEqual(form.errorLine.hidden, false, provider.id + ": the reason must be shown");
    assert(form.errorLine.textContent.indexOf("Missing required fields") === 0,
      provider.id + ": error text, got " + JSON.stringify(form.errorLine.textContent));
    assert(form.errorLine.textContent.indexOf(required[required.length - 1].label) > 0,
      provider.id + ": the error names the empty field by its label");
  });
}
