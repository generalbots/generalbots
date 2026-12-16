#!/usr/bin/env node
"use strict";

/*
 * #3804 — Sheets conditional formatting "Between" asked for one value and
 * silently reused it for both limits (between:10:10).
 *
 * Runs the shipped sheet conditional producer in a tiny DOM/VM and proves:
 *   1. the server-rendered dialog is upgraded to two labelled inputs
 *      (Minimum / Maximum) shown only for the Between rule;
 *   2. distinct limits are sent as between:<min>:<max> and filter inclusively;
 *   3. a reversed range blocks submission with a visible error and no request;
 *   4. a blank side is an explicit error — the entered number is never copied
 *      into the missing bound;
 *   5. other comparison rules keep one explicit value and cannot leak hidden
 *      bounds into the request.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3804_sheet_between_offline.js
 */

var assert = require("assert");

var h = require("./shared_ui_harness");

var passed = 0;

function check(condition, label) {
    assert.ok(condition, label);
    passed += 1;
}

function settle(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 20); i += 1) promise = promise.then(function () {});
    return promise;
}

function walk(node, visit) {
    visit(node);
    (node.children || []).forEach(function (child) { walk(child, visit); });
}

function byName(root, name) {
    var found = null;
    walk(root, function (node) {
        if (!found && node.getAttribute && node.getAttribute("name") === name) found = node;
    });
    return found;
}

function labeledField(form, name) {
    var input = byName(form, name);
    if (!input) return null;
    var label = input.parentNode;
    return { input: input, label: label, text: label ? String(label.textContent) : "" };
}

function makeForm(doc) {
    var form = doc.createElement("form");
    form.id = "cf-form";
    form.className = "ss-form";

    var range = doc.createElement("label");
    range.textContent = "Range";
    var rangeInput = doc.createElement("input");
    rangeInput.setAttribute("name", "range");
    range.appendChild(rangeInput);
    form.appendChild(range);

    var rule = doc.createElement("label");
    rule.textContent = "Rule";
    var select = doc.createElement("select");
    select.setAttribute("name", "rule_type");
    ["greater_than", "less_than", "equal_to", "between", "text_contains", "duplicate"].forEach(function (type) {
        var option = doc.createElement("option");
        option.value = type;
        option.textContent = type;
        select.appendChild(option);
    });
    select.value = "between";
    rule.appendChild(select);
    form.appendChild(rule);

    var valueRow = doc.createElement("label");
    valueRow.id = "cf-value-row";
    valueRow.textContent = "Value";
    var valueInput = doc.createElement("input");
    valueInput.setAttribute("name", "value");
    valueRow.appendChild(valueInput);
    form.appendChild(valueRow);

    var colorRow = doc.createElement("label");
    colorRow.textContent = "Color";
    var color = doc.createElement("input");
    color.setAttribute("name", "bg_color");
    color.value = "#3b82f6";
    colorRow.appendChild(color);
    form.appendChild(colorRow);

    var submit = doc.createElement("button");
    submit.type = "submit";
    submit.textContent = "Create rule";
    form.appendChild(submit);

    var elements = {};
    walk(form, function (node) {
        var name = node.getAttribute && node.getAttribute("name");
        if (name) elements[name] = node;
    });
    Object.defineProperty(form, "elements", { configurable: true, get: function () { return elements; } });

    return { form: form, select: select, valueInput: valueInput, valueRow: valueRow };
}

function makeEnv() {
    var doc = h.makeDocument();
    var sandbox = h.makeSandbox(doc);
    var raw = sandbox.raw;
    var fetchCalls = [];

    raw.__SHEET_INITIAL_ID = "sheet-between-3804";
    raw.__SHEET_LOCALE__ = "en";
    raw.sessionStorage = { getItem: function () { return "0"; } };
    raw.SheetAdvanced = {
        getSelection: function () {
            return { startRow: 1, startCol: 0, endRow: 4, endCol: 3 };
        },
    };
    raw.fetch = function (url, init) {
        fetchCalls.push({ url: url, init: init, body: JSON.parse(init.body) });
        return Promise.resolve({ json: function () { return Promise.resolve({ success: true }); } });
    };

    h.load("sheet/js/modules-sheet-advanced/02_conditional.js", sandbox);

    return {
        doc: doc,
        sandbox: sandbox,
        ctx: sandbox.context,
        fetchCalls: fetchCalls,
        conditional: sandbox.context.SheetConditional,
    };
}

function eventStub() {
    var event = {
        prevented: false,
        stopped: false,
        preventDefault: function () { event.prevented = true; },
        stopImmediatePropagation: function () { event.stopped = true; },
    };
    return event;
}

var queue = Promise.resolve();

function serial(fn) {
    var run = queue.then(fn);
    queue = run.catch(function () {});
    return run;
}

var env = makeEnv();
var built = makeForm(env.doc);
var sc = env.conditional;
var handle = sc.enhanceBetweenForm(built.form);

h.test("[3804] Between renders two distinct labelled bound inputs", function () {
    check(!!handle, "form was enhanced");
    var lower = labeledField(built.form, "value_min");
    var upper = labeledField(built.form, "value_max");
    check(!!lower && !!upper, "minimum and maximum inputs exist");
    check(lower.input !== upper.input, "the two inputs are distinct elements");
    check(lower.text === "Minimum", "lower input has a Minimum label — got " + lower.text);
    check(upper.text === "Maximum", "upper input has a Maximum label — got " + upper.text);
    check(lower.input.disabled === false && upper.input.disabled === false,
        "both bounds are enabled for Between");
    check(built.valueRow.hidden === true, "the generic single Value row is hidden for Between");
    check(handle.error.hidden === true, "no error is shown before typing");
});

h.test("[3804] distinct limits apply both bounds and filter inclusively", function () {
    var bounds = sc.readBetweenBounds("10", "20", "en");
    check(bounds.ok === true, "10..20 is accepted");
    check(bounds.value === "10:20", "both limits are transported — got " + bounds.value);
    check(bounds.condition === "between:10:20", "condition keeps both limits");
    check(sc.betweenMatches(10, bounds.lower, bounds.upper), "lower bound is included");
    check(sc.betweenMatches(15, bounds.lower, bounds.upper), "inner value matches");
    check(sc.betweenMatches(20, bounds.lower, bounds.upper), "upper bound is included");
    check(!sc.betweenMatches(9, bounds.lower, bounds.upper), "below the range is rejected");
    check(!sc.betweenMatches(25, bounds.lower, bounds.upper), "above the range is rejected");
    check(sc.readBetweenBounds("7", "7", "en").ok === true, "equal bounds are deliberate and allowed");
});

h.test("[3804] pt-BR decimal comma keeps both decimal bounds", function () {
    var bounds = sc.readBetweenBounds("10,50", "20,75", "pt-BR");
    check(bounds.ok === true, "10,50..20,75 is accepted");
    check(bounds.lower === 10.5 && bounds.upper === 20.75, "comma bounds parse as decimals");
    check(bounds.value === "10.5:20.75", "transport uses one decimal separator — got " + bounds.value);
    check(sc.betweenMatches(15, bounds.lower, bounds.upper), "inner value matches the parsed range");
});

h.test("[3804] reversing the limits blocks with a visible error and no request", function () {
    var bounds = sc.readBetweenBounds("20", "10", "en");
    check(bounds.ok === false, "20..10 is refused");
    check(bounds.code === "reversed", "reversal is identified — got " + bounds.code);
    check(/greater than or equal/i.test(bounds.message), "message explains the order rule");

    handle.lower.value = "20";
    handle.upper.value = "10";
    var event = eventStub();
    var result = handle.validate(event);
    check(result.ok === false && event.prevented === true, "submission is prevented");
    check(event.stopped === true, "the request pipeline is stopped");
    check(handle.error.hidden === false, "the error is visible");
    check(/greater than or equal/i.test(handle.error.textContent), "inline error text is user-facing");
    check(env.doc.activeElement === handle.upper, "focus moves to the upper bound");
    check(env.fetchCalls.length === 0, "no conditional-format request was issued");
});

h.test("[3804] applyBetween refuses a reversed range instead of posting it", function () {
    return serial(function () {
        var before = env.fetchCalls.length;
        return sc.applyBetween("20", "10", { locale: "en" }).then(function (result) {
            check(result && result.success === false, "applyBetween reports failure");
            check(env.fetchCalls.length === before, "no request is sent for an invalid range");
        });
    });
});

h.test("[3804] an empty bound is explicit and is never copied to the other side", function () {
    built.select.value = "between";
    handle.sync();
    handle.lower.value = "10";
    handle.upper.value = "";
    var event = eventStub();
    var result = handle.validate(event);
    check(result.ok === false, "one-sided Between is refused");
    check(result.code === "missing-limit", "missing side is identified — got " + result.code);
    check(event.prevented === true, "submission is blocked");
    check(handle.error.hidden === false, "missing bound shows a visible error");
    check(handle.valueInput.value !== "10:10", "the entered value is not silently reused");
    check(!/:/.test(handle.valueInput.value || ""), "no serialized range is written for a one-sided rule");
    check(env.fetchCalls.length === 0, "no request is issued with a blank bound");
});

h.test("[3804] comparison rules keep one explicit value and hidden bounds do not leak", function () {
    return serial(function () {
        built.select.value = "greater_than";
        handle.sync();
        check(handle.group.hidden === true, "bounds group is hidden");
        check(handle.lower.disabled === true && handle.upper.disabled === true,
            "hidden bounds are disabled so they are not submitted");
        check(built.valueRow.hidden === false, "the single Value row is visible");
        check(handle.error.hidden === true, "switching rule type clears the range error");

        built.valueInput.value = "10";
        var event = eventStub();
        var result = handle.validate(event);
        check(result.ok === true && event.prevented === false, "one-sided comparison is accepted");
        check(built.valueInput.value === "10", "the single value stays explicit — got " + built.valueInput.value);

        var before = env.fetchCalls.length;
        return sc.highlightGreaterThan(10).then(function () {
            var call = env.fetchCalls[env.fetchCalls.length - 1];
            check(env.fetchCalls.length === before + 1, "one comparison request is sent");
            check(call.body.condition === ">10", "comparison condition is one-sided — got " + call.body.condition);
        });
    });
});

h.test("[3804] highlightBetween sends both distinct limits", function () {
    return serial(function () {
        var before = env.fetchCalls.length;
        return sc.highlightBetween("10", "20").then(function () {
            var call = env.fetchCalls[env.fetchCalls.length - 1];
            check(env.fetchCalls.length === before + 1, "Between sends one request");
            check(call.body.condition === "between:10:20",
                "both limits reach the backend — got " + call.body.condition);
            check(call.body.rule_type === "between", "rule type is between");
        });
    });
});

h.finish();

process.on("exit", function () {
    if (passed < 20) process.exitCode = 1;
});
