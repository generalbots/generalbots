"use strict";

// #3235 — does the Integrations UI cover every credential field the catalog
// declares? One provider per family (messaging channel, productivity bot, SMS
// carrier, plain API key) is enough: they share the renderers, and the field
// list is data.

var harness = require("./00_harness");

var assert = harness.assert;
var assertEqual = harness.assertEqual;
var stripTags = harness.stripTags;
var inputTags = harness.inputTags;
var attribute = harness.attribute;
var hasAttribute = harness.hasAttribute;

var app = harness.load();
var providers = app.loadCatalog();
var helpers = app.NS.detailsHelpers;

function fieldBlocks(html) {
  return String(html).match(/<label class="integrations-field">[\s\S]*?<\/label>/g) || [];
}

function inputFor(html, fieldKey) {
  var tags = inputTags(html).filter(function (tag) {
    return attribute(tag, "name") === fieldKey;
  });
  return tags[0] || "";
}

harness.test("the capture covers one provider per credential family", function () {
  assertEqual(providers.length, 4, "captured providers");
  assertEqual(providers.map(function (provider) { return provider.id; }).join(","),
    "whatsapp,msteams,twilio,weather", "captured provider ids");
  var families = harness.catalog().providers.map(function (entry) {
    return entry.family;
  });
  families.forEach(function (family, index) {
    assert(family && family.trim().length > 3, "family " + index + " must be described");
  });
});

providers.forEach(function (provider) {
  var fields = provider.auth.fields;

  harness.test(provider.id + ": the credentials list renders every declared field", function () {
    var html = helpers.renderFields(provider);
    var blocks = fieldBlocks(html);
    assertEqual(blocks.length, fields.length, provider.id + ": one block per field");
    assertEqual(inputTags(html).length, fields.length, provider.id + ": one input per field");
    fields.forEach(function (field, index) {
      var block = blocks[index];
      var text = stripTags(block);
      var input = inputTags(block)[0];
      assertEqual(attribute(input, "type"), field.secret ? "password" : "text",
        provider.id + "." + field.key + ": input type");
      assert(text.indexOf(field.label) >= 0, provider.id + "." + field.key + ": label \"" + field.label + "\" must render");
      assert(text.indexOf(field.secret ? "Secret" : "Configuration") >= 0,
        provider.id + "." + field.key + ": secret/configuration marker");
      assert(text.indexOf(field.required ? "Required" : "Optional") >= 0,
        provider.id + "." + field.key + ": required/optional marker");
      assertEqual(attribute(input, "placeholder"),
        field.secret ? "Stored in the secrets vault" : "Value stored with the connection",
        provider.id + "." + field.key + ": placeholder");
    });
  });

  harness.test(provider.id + ": the connect form offers an input for every field", function () {
    var html = helpers.connectInputs(provider, "uid");
    var blocks = fieldBlocks(html);
    assertEqual(blocks.length, fields.length, provider.id + ": one connect input per field");
    fields.forEach(function (field) {
      var tag = inputFor(html, field.key);
      assert(tag, provider.id + "." + field.key + ": the connect form must post this field");
      assertEqual(attribute(tag, "type"), field.secret ? "password" : "text",
        provider.id + "." + field.key + ": connect input type");
      assertEqual(hasAttribute(tag, "required"), field.required,
        provider.id + "." + field.key + ": required attribute");
      assertEqual(attribute(tag, "autocomplete"), field.secret ? "new-password" : "off",
        provider.id + "." + field.key + ": secrets must not be autofilled");
      assertEqual(attribute(tag, "aria-label"), field.label + ", " + (field.secret ? "secret" : "configuration") + ", " + (field.required ? "Required" : "Optional"),
        provider.id + "." + field.key + ": accessible name");
    });
  });

  harness.test(provider.id + ": the form is reachable although the seed declares no LLM action", function () {
    // The seeds for the channel/carrier families declare no LLM action
    // (`llm_available: false`) yet own the credentials #3235 moved here. Being
    // usable by the assistant and being storable are different questions.
    assertEqual(provider.llm_available, false, provider.id + ": captured availability");
    assert(provider.module && provider.module !== "Core", provider.id + ": a module consumes the connection");
    assert(helpers.canStoreCredentials(provider), provider.id + ": credentials must be storable");
    var section = helpers.renderConnectSection(provider, "uid");
    assert(section && section.indexOf("data-connect-form") >= 0, provider.id + ": connect form must render");
    fields.forEach(function (field) {
      assert(section.indexOf('name="' + field.key + '"') >= 0, provider.id + ": form must include " + field.key);
    });
  });

  harness.test(provider.id + ": the detail panel shows the form instead of the adapter badge", function () {
    var root = harness.makeRoot();
    app.open(provider.id);
    app.NS.renderDetails(root);
    var body = root.body.innerHTML;
    assert(body.indexOf("data-connect-form") >= 0, provider.id + ": detail body must carry the connect form");
    assert(body.indexOf("Configuration requires adapter") < 0,
      provider.id + ": a wired provider must not be told its setup is unavailable");
  });
});

harness.test("an unwired provider stays read-only instead of collecting a secret nobody reads", function () {
  var unwired = app.NS.normalizeProvider({
    id: "unwired",
    name: "Unwired",
    module: null,
    llm_available: false,
    auth: { method: "api_key", fields: [] },
  });
  assertEqual(helpers.canStoreCredentials(unwired), false, "no adapter and no module");
  app.state.providers.push(unwired);
  app.state.providerMap.set(unwired.id, unwired);
  app.open(unwired.id);
  var root = harness.makeRoot();
  app.NS.renderDetails(root);
  assert(root.body.innerHTML.indexOf("Configuration requires adapter") >= 0,
    "an unwired provider keeps the adapter badge");
  assert(root.body.innerHTML.indexOf("data-connect-form") < 0,
    "an unwired provider must not render a credential form");
});

module.exports = { app: app, providers: providers };
