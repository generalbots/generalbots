"use strict";
const assert = require("node:assert/strict");
const h = require("./shared_ui_harness");

h.test("quiz answers are required, preserved on error and submitted only once", async () => {
  const doc = h.makeDocument();
  const sandbox = h.makeSandbox(doc);
  h.load("learn/modules/02_quizForm.js", sandbox);
  const questions = [
    { id: "one", text: "<one>", question_type: "single_choice", options: [{ text: "<first>" }, { text: "second" }] },
    { id: "two", text: "two", question_type: "multiple_choice", options: [{ text: "a" }, { text: "b" }] }
  ];
  const calls = [];
  let resolve;
  const form = sandbox.raw.GBLearnQuizForm(questions, sandbox.raw.gbT, answers => {
    calls.push(JSON.parse(JSON.stringify(answers)));
    return new Promise(done => { resolve = done; });
  });
  const [first, second, button, status] = form.children;
  assert.equal(first.children[0].tagName, "LEGEND");
  assert.equal(first.children[1].children[1].textContent, "<first>");
  const one = first.children[1].children[0];
  const two = second.children[2].children[0];
  assert.notEqual(one.name, two.name);
  assert.ok(one.required);
  const submit = () => form._listeners.submit[0]({ preventDefault() {} });
  one.checked = true;
  await submit();
  assert.equal(calls.length, 0);
  assert.equal(doc.activeElement, second.children[1].children[0]);
  assert.equal(two.type, "checkbox");
  second.children[1].children[0].checked = true;
  two.checked = true;
  const pending = submit();
  await submit();
  assert.deepEqual(calls, [{ one: [0], two: [0, 1] }]);
  assert.ok(button.disabled && one.disabled);
  resolve({ ok: false, message: "Denied" });
  await pending;
  assert.equal(status.textContent, "Denied");
  assert.ok(!button.disabled && one.checked && two.checked);
  const retry = submit();
  resolve({ ok: true, message: "80%" });
  await retry;
  assert.equal(status.textContent, "80%");
  assert.ok(button.disabled);
  await submit();
  assert.equal(calls.length, 2);
});
h.finish();
