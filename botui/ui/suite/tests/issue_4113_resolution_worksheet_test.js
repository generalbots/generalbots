"use strict";

const assert = require("node:assert/strict");
const { webcrypto } = require("node:crypto");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

const root = path.resolve(__dirname, "../../../..");
const suite = name => fs.readFileSync(path.join(__dirname, "../tickets", name), "utf8");
const window = { crypto: webcrypto };
vm.runInNewContext(suite("tickets-resolution-model.js"), { window });
const model = window.GBTicketResolutionModel;

const fixture = {
    id: "81350bad-a11b-4c16-bc2e-615e9aefa9ab",
    title: "Synthetic connectivity procedure",
    revision: "2026-01-02T10:11:12.123456Z",
    body: "# Instructions\n1. Check the test status\n   Use the sample monitor\n2. Confirm the sample is connected",
};

test("an updated article and another case cannot replace steps in a reviewed worksheet", () => {
    const worksheet = model.newWorksheet();
    worksheet.source = { ...fixture };
    worksheet.steps = model.articleSteps(fixture);
    worksheet.steps[0].outcome = "worked";
    worksheet.steps[1].outcome = "tried";
    worksheet.steps[1].reason = "Fixture sample was inconclusive";
    const reviewed = model.payload(worksheet, "resolve", "open");

    const otherCase = model.newWorksheet();
    otherCase.steps = model.articleSteps({ ...fixture, body: "1. New procedure" });
    assert.notEqual(otherCase.id, reviewed.id);
    assert.equal(reviewed.worksheet.source.revision, fixture.revision);
    assert.equal(reviewed.worksheet.steps[0].text, "Check the test status\nUse the sample monitor");
    assert.equal(model.unresolved(reviewed.worksheet.steps)[0].id, reviewed.worksheet.steps[1].id);
    assert.equal(JSON.stringify(model.payload(worksheet, "resolve", "open")), JSON.stringify(reviewed));
});

test("a manual worksheet works without a suggestion service and keeps private and public text separate", () => {
    const worksheet = model.newWorksheet();
    worksheet.publicDraft = "Safe excerpt. Other draft text.";
    worksheet.summary = "Internal synthetic diagnosis";
    worksheet.steps.push(model.newStep("Check synthetic case"));
    worksheet.steps[0].outcome = "skipped";
    assert.equal(model.payload(worksheet, "record", "open"), null);
    worksheet.steps[0].reason = "Not applicable to the fixture";
    const payload = model.payload(worksheet, "record", "open");
    assert.equal(payload.worksheet.source, null);
    assert.equal(payload.worksheet.action, "record");
    assert.equal(payload.worksheet.summary, worksheet.summary);
    assert.doesNotMatch(JSON.stringify(payload), /Safe excerpt/);
    assert.equal(model.selectedReply({ value: worksheet.publicDraft, selectionStart: 0, selectionEnd: 13 }), "Safe excerpt.");
});

test("the focused pane installs the reviewed path and localizes every worksheet label", () => {
    assert.match(suite("tickets.html"), /tickets-resolution-model\.js[\s\S]+tickets-resolution\.js/);
    assert.match(suite("tickets-pane.js"), /GBTicketResolution\.mount/);
    const controller = suite("tickets-resolution.js");
    const keys = new Set([...controller.split("const labels = {")[1].split("};")[0]
        .matchAll(/(?:^|,|\n)\s*"?([\w-]+)"?:\s*"/g)].map(match => match[1]));
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    for (const locale of locales) {
        const catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "suite-tickets.ftl"), "utf8");
        for (const key of keys) assert.match(catalog, new RegExp("^tickets-resolution-" + key + " = .+", "m"));
    }
});
