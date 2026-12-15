#!/usr/bin/env node
"use strict";

/*
 * #3847 — the Docs sidebar "custom" AI panel submitted the literal action
 * ("custom") baked into the fragment's hx-vals and sent the instruction the
 * user typed in the textarea as `selected_text`, so the model never received
 * the edit.
 *
 * This offline Node/VM regression proves:
 *   1. the fragment keeps only document identity/action in hx-vals and exposes
 *      exactly one editable `prompt` control;
 *   2. the shipped docs AI panel module reads that control at submit, trims it,
 *      sends the edited multiline/accented instruction whole (no truncation)
 *      and never the literal "custom";
 *   3. a whitespace-only instruction is refused before transport, with an
 *      explanation in the panel and the draft kept in the control.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3847_docs_ai_panel_prompt_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/docs/modules/04_ui_b_format.js";
const FRAGMENT = "botserver/crates/botdocs/src/ui_fragments/panels/ai.rs";
const SHELL = "botui/ui/suite/docs/docs.html";
const REQUEST_PATH = "/api/docs/ai/custom";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function panelFragment() {
  const source = read(FRAGMENT);
  const start = source.indexOf("pub async fn handle_ai_panel");
  const end = source.indexOf("pub async fn", start + 1);
  return start === -1 ? "" : source.slice(start, end === -1 ? undefined : end);
}

function makeEnvironment() {
  const document = createDocument();

  const host = document.createElement("div");
  host.id = "docs-panel-body";
  document.body.appendChild(host);

  host.innerHTML =
    '<div class="dc-panel" id="ai-panel">' +
    '<h3>Assistente IA — Comando personalizado</h3>' +
    '<form hx-post="' + REQUEST_PATH + '" hx-target="#ai-result-panel" hx-swap="none" ' +
    'hx-vals=\'{"document_id":"d1","action":"custom"}\'>' +
    '<textarea name="prompt" rows="5">Seed instruction</textarea>' +
    '<button type="submit">Comando personalizado</button>' +
    "</form>" +
    '<div id="ai-result-panel"></div>' +
    "</div>";

  const sandbox = {
    console,
    JSON,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    document,
    gbT: (key, fallback) => fallback
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MODULE), sandbox, { filename: "04_ui_b_format.js" });

  return {
    document,
    host,
    form: host.querySelector("form"),
    textarea: host.querySelector('textarea[name="prompt"]'),
    button: host.querySelector('button[type="submit"]'),
    result: host.querySelector("#ai-result-panel")
  };
}

// Mirror what htmx builds: form values plus the fragment's hx-vals, with the
// literal action already merged over the prompt before our hook runs.
function submit(env, pathOverride) {
  const parameters = {
    document_id: "d1",
    action: "custom",
    prompt: "custom"
  };
  const event = {
    type: "htmx:configRequest",
    target: env.form,
    detail: {
      elt: env.form,
      path: pathOverride || REQUEST_PATH,
      pathInfo: { requestPath: pathOverride || REQUEST_PATH },
      parameters
    },
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; }
  };
  env.form.dispatchEvent(event);
  return { event, parameters };
}

function main() {
  /* 1. The fragment must not ship the action as the prompt, and the textarea
     must be the live instruction control htmx reads. */
  const formSource = panelFragment();
  const hxVals = /hx-vals='([^']*)'/.exec(formSource);
  const encoded = hxVals ? hxVals[1] : "";
  check(!!formSource, "the Docs AI panel fragment is present");
  check(
    encoded.indexOf('"document_id"') !== -1 && encoded.indexOf('"action"') !== -1,
    "hx-vals keeps the document identity and action",
    encoded
  );
  check(
    encoded.indexOf('"prompt"') === -1,
    "hx-vals no longer carries the action as the prompt",
    encoded
  );
  check(
    /<textarea\s+name="prompt"/.test(formSource),
    "the fragment exposes the edited instruction as the prompt control"
  );
  check(
    (formSource.match(/name="prompt"/g) || []).length === 1,
    "there is exactly one prompt control, so the instruction is not duplicated",
    String((formSource.match(/name="prompt"/g) || []).length)
  );
  check(
    read(SHELL).indexOf("/suite/docs/modules/04_ui_b_format.js") !== -1,
    "the Docs shell loads the AI request module"
  );

  const env = makeEnvironment();
  const { form, textarea, button, result } = env;

  /* 2. An empty or whitespace-only instruction is refused before transport,
     with the draft still in the control. */
  textarea.value = "   \n\t ";
  const blank = submit(env);
  check(blank.event.defaultPrevented === true, "a blank instruction is refused before transport");
  check(blank.parameters.prompt === undefined, "no blank prompt is emitted", String(blank.parameters.prompt));
  check(/instruction/i.test(result.textContent), "the panel explains the empty instruction", result.textContent);

  result.textContent = "";
  textarea.value = "";
  button.click();
  check(/instruction/i.test(result.textContent), "clicking submit with an empty draft explains it", result.textContent);
  check(textarea.value === "", "the refused draft stays in the control", textarea.value);

  /* 3. The edited instruction wins over the literal action, preserves accents,
     quotes, newlines and the full length, and is sent exactly once. */
  const longTail = "Fim da instrução com acentuação e pontuação!".padEnd(600, ".");
  const edited = '  Reescreva este trecho no tom "formal".\n\n' + longTail + "  ";
  textarea.value = edited;
  const request = submit(env);
  const expected = edited.trim();
  check(request.event.defaultPrevented === false, "a filled instruction is allowed to submit");
  check(
    request.parameters.prompt === expected,
    "the edited instruction is submitted instead of the action literal",
    JSON.stringify(request.parameters.prompt && request.parameters.prompt.slice(0, 80))
  );
  check(request.parameters.prompt !== "custom", "the literal 'custom' is not submitted");
  check(request.parameters.prompt.length === expected.length,
    "the instruction is not truncated", String(request.parameters.prompt.length) + " vs " + String(expected.length));
  check(request.parameters.prompt.indexOf(longTail) !== -1,
    "the tail of a long instruction survives transport");
  check((request.parameters.prompt.match(/Reescreva este trecho/g) || []).length === 1,
    "the edited instruction appears exactly once");

  /* 4. An unrelated Docs request keeps htmx's parameters untouched. */
  textarea.value = "Improve";
  const other = submit(env, "/api/docs/ai/improve");
  check(other.event.defaultPrevented === false, "other Docs AI requests are not blocked");
  check(other.parameters.prompt === "custom", "other Docs AI requests are not rewritten", other.parameters.prompt);

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
