#!/usr/bin/env node
"use strict";

// #3227 — offline regression for the Goals autopilot legend popover.
//
// The browser UAT could not find the legend by scanning buttons: the trigger
// used to be a <summary>, not a <button>, and had no aria-expanded. These tests
// pin the reachable contract (button + labelled dialog + toggle) and the five
// written state names.
module.exports = function runLegendTests(harness) {
    const { assert, scenario, fakeElement, GOALS_HTML } = harness;

    function testLegendTriggerIsReachableAndToggles() {
        const button = fakeElement("goals-autopilot-legend-btn");
        const panel = fakeElement("goals-autopilot-legend-body");
        panel.hidden = true;
        const { doc, window } = scenario({
            elements: {
                "goals-autopilot-legend-btn": button,
                "goals-autopilot-legend-body": panel,
            },
        });
        const app = window.__gbGoals;

        const label = button.getAttribute("aria-label");
        assert(label && label.trim().length > 0, "the legend trigger has an accessible name");
        assert(/autopilot/i.test(label), "the accessible name says autopilot");
        assert.strictEqual(button.getAttribute("aria-expanded"), "false", "collapsed on load");
        assert.strictEqual(panel.hidden, true, "the popover starts hidden");
        assert(panel.innerHTML.indexOf("goals-autopilot-legend-heading") !== -1,
            "the panel carries the labelled heading");
        app.AUTOPILOT_STATES.forEach((name) => {
            assert(panel.innerHTML.indexOf('data-autopilot-state="' + name + '"') !== -1,
                name + " is listed in the popover");
        });

        doc.emit("click", { target: button, preventDefault() {} });
        assert.strictEqual(button.getAttribute("aria-expanded"), "true", "a click expands it");
        assert.strictEqual(panel.hidden, false, "the popover becomes visible");

        doc.emit("click", { target: button, preventDefault() {} });
        assert.strictEqual(button.getAttribute("aria-expanded"), "false",
            "a second click collapses it");
        assert.strictEqual(panel.hidden, true, "the popover hides again");

        doc.emit("click", { target: button, preventDefault() {} });
        doc.emit("keydown", { key: "Escape" });
        assert.strictEqual(panel.hidden, true, "Escape closes the popover");
        assert.strictEqual(button.getAttribute("aria-expanded"), "false");
    }

    function testLegendMarkupIsAButtonDialog() {
        assert(/<button[\s\S]*?id="goals-autopilot-legend-btn"/.test(GOALS_HTML),
            "the legend trigger is a real <button>, not a <summary>");
        assert(GOALS_HTML.indexOf('aria-controls="goals-autopilot-legend-body"') !== -1,
            "the trigger names the popover it controls");
        assert(GOALS_HTML.indexOf('aria-expanded="false"') !== -1,
            "the trigger declares its collapsed state");
        assert(GOALS_HTML.indexOf('aria-haspopup="dialog"') !== -1,
            "the trigger announces that it opens a dialog");
        assert(GOALS_HTML.indexOf('data-i18n-aria-label="goals-autopilot-legend-title"') !== -1,
            "the trigger takes its name from the catalogue");
        assert(/id="goals-autopilot-legend-body"[\s\S]*?role="dialog"/.test(GOALS_HTML),
            "the popover is a dialog");
        assert(GOALS_HTML.indexOf('aria-labelledby="goals-autopilot-legend-heading"') !== -1,
            "the dialog is labelled by its heading");
    }

    function testLegendExplainsEveryState() {
        const { app, window } = scenario();
        const legend = app.renderAutopilotLegend();
        window.__gbGoals.AUTOPILOT_STATES.forEach((name) => {
            assert(legend.indexOf('data-autopilot-state="' + name + '"') !== -1,
                name + " appears in the legend");
        });
        ["Manual", "Running", "Paused", "Failed", "Done"].forEach((label) => {
            assert(legend.indexOf(">" + label + "<") !== -1, label + " is written out");
        });
        assert(legend.indexOf("A key result without a run stays manual.") !== -1,
            "the legend states the manual rule");
    }

    testLegendTriggerIsReachableAndToggles();
    testLegendMarkupIsAButtonDialog();
    testLegendExplainsEveryState();
};
