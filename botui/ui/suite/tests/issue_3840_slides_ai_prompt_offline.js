#!/usr/bin/env node
"use strict";

/*
 * #3840 — "Criar com IA" submitted the seed prompt baked into the fragment's
 * hx-vals instead of the text the user edited in the textarea.
 *
 * This offline Node/VM regression proves:
 *   1. the server fragment keeps only presentation identity in hx-vals and
 *      exposes exactly one editable `prompt` control;
 *   2. the shipped Slides events module reads that control at submit time,
 *      trims it, sends the edited multiline/accented text exactly once and
 *      refuses an empty instruction before transport;
 *   3. a late reply from an earlier generation is discarded, and a failed
 *      generation can be retried with the changed text.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3840_slides_ai_prompt_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/slides/modules/04_events.js";
const TEMPLATE = "botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs";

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

function aiFormSource() {
  const source = read(TEMPLATE);
  const start = source.indexOf("pub async fn handle_ai_form");
  const end = source.indexOf("pub async fn", start + 1);
  return start === -1 ? "" : source.slice(start, end === -1 ? undefined : end);
}

function makeEnvironment() {
  const document = createDocument();

  const canvas = document.createElement("div");
  canvas.id = "slide-canvas";
  canvas.dataset.slideId = "2";
  document.body.appendChild(canvas);

  const host = document.createElement("div");
  host.id = "slides-modal-container";
  document.body.appendChild(host);
  host.innerHTML =
    '<div class="sl-modal">' +
    '<div id="ai-result" role="status" aria-live="polite"></div>' +
    '<form class="sl-form" hx-post="/api/slides/ai" hx-swap="none" ' +
    'hx-vals=\'{"presentation_id":"current"}\'>' +
    '<label>O que você quer que a IA crie?' +
    '<textarea name="prompt" required>Seed</textarea></label>' +
    '<button type="submit">✨ Gerar Slides</button>' +
    "</form></div>";

  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    parseInt,
    parseFloat,
    isFinite,
    setTimeout,
    clearTimeout,
    document,
    gbT: (key, fallback) => fallback,
    __SLIDES_PRESENTATION_ID: "deck1",
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MODULE), sandbox, { filename: "04_events.js" });

  return {
    document,
    host,
    form: host.querySelector("form"),
    textarea: host.querySelector('textarea[name="prompt"]'),
    result: host.querySelector("#ai-result"),
  };
}

function submit(form, seedPrompt) {
  const parameters = { presentation_id: "current" };
  if (seedPrompt !== undefined) parameters.prompt = seedPrompt;
  const requestConfig = {
    elt: form,
    path: "/api/slides/ai",
    pathInfo: { requestPath: "/api/slides/ai" },
    parameters,
  };
  const event = {
    type: "htmx:configRequest",
    target: form,
    detail: requestConfig,
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
  };
  form.dispatchEvent(event);
  return { event, requestConfig, parameters };
}

function respond(form, requestConfig, successful, body) {
  form.dispatchEvent({
    type: "htmx:afterRequest",
    target: form,
    detail: {
      elt: form,
      requestConfig,
      successful,
      failed: !successful,
      pathInfo: { requestPath: "/api/slides/ai" },
      xhr: { responseText: body },
    },
  });
}

function main() {
  /* 1. The fragment must not ship a prompt copy that htmx merges over the
     textarea. It may ship identity only, and must expose one live control. */
  const formSource = aiFormSource();
  const hxVals = /hx-vals='([^']*)'/.exec(formSource);
  const encoded = hxVals ? hxVals[1] : "";
  check(!!formSource, "the AI form fragment is present");
  check(
    encoded.indexOf("presentation_id") !== -1 || /\{values\}/.test(encoded),
    "hx-vals keeps the presentation identity",
    encoded
  );
  check(
    formSource.indexOf('"presentation_id": id') !== -1,
    "the fragment builds its hx-vals from the deck identity"
  );
  check(encoded.indexOf("prompt") === -1, "hx-vals no longer carries a prompt", encoded);
  check(/<textarea\s+name="prompt"/.test(formSource), "the fragment exposes an editable prompt textarea");
  check(
    (formSource.match(/name="prompt"/g) || []).length === 1,
    "there is exactly one prompt control, so the edited text is not duplicated",
    String((formSource.match(/name="prompt"/g) || []).length)
  );

  const env = makeEnvironment();
  const { form, textarea, result, host } = env;

  /* 2. An empty instruction is refused before transport and the draft stays
     in the control. */
  textarea.value = "   \n  ";
  const blank = submit(form, "");
  check(blank.event.defaultPrevented === true, "an empty prompt is refused before transport");
  check(blank.parameters.prompt === undefined, "no blank prompt is emitted", String(blank.parameters.prompt));
  check(/Descreva a apresentação/.test(result.textContent), "the panel explains the empty prompt", result.textContent);

  result.textContent = "";
  form.querySelector('button[type="submit"]').click();
  check(
    /Descreva a apresentação/.test(result.textContent),
    "clicking submit with a whitespace-only draft explains the empty prompt",
    result.textContent
  );

  /* 3. The live textarea wins over a seeded hx-vals value, accents and quotes
     included, and is sent exactly once. */
  const edited = '  O que você quer criar?\n"Gerar proposta" para a diretoria.  ';
  textarea.value = edited;
  const request = submit(form, "Seed");
  check(request.event.defaultPrevented === false, "a filled prompt is allowed to submit");
  check(
    request.parameters.prompt === 'O que você quer criar?\n"Gerar proposta" para a diretoria.',
    "the trimmed textarea value is submitted instead of the seed",
    JSON.stringify(request.parameters.prompt)
  );
  check(request.parameters.prompt !== "Seed", "the original seed is not submitted");
  check(
    (request.parameters.prompt.match(/Gerar proposta/g) || []).length === 1,
    "the edited instruction appears exactly once"
  );
  check(request.parameters.presentation_id === "deck1", "the deck identity is still resolved", request.parameters.presentation_id);
  check(/Gerando slides/.test(result.textContent), "progress is announced while the request is pending", result.textContent);

  /* 3b. Type over the seeded prefill — the exact reported reproduction — and
     inspect the body htmx would post: one prompt field, no seed, no command
     alias, and the edited text encoded verbatim. */
  textarea.value = "  Explain Alpha  ";
  textarea.dispatchEvent({ type: "input", target: textarea, preventDefault() {}, stopPropagation() {} });
  const typedRequest = submit(form, "Seed");
  const typedBody = new URLSearchParams(typedRequest.parameters).toString();
  check(
    typedRequest.parameters.prompt === "Explain Alpha",
    "typing replaces the prefilled seed",
    JSON.stringify(typedRequest.parameters.prompt)
  );
  check(
    (typedBody.match(/prompt=/g) || []).length === 1,
    "the request body carries exactly one prompt field",
    typedBody
  );
  check(typedBody.indexOf("Seed") === -1, "the request body does not contain the seed", typedBody);
  check(typedBody.indexOf("command=") === -1, "the request body does not use the prompt command alias", typedBody);
  const typedParams = new URLSearchParams(typedBody);
  check(
    typedParams.get("prompt") === "Explain Alpha" &&
      typedParams.get("presentation_id") === "deck1" &&
      typedParams.get("current_slide") === "2",
    "the encoded body is the deck identity, current slide and the typed prompt",
    typedBody
  );

  /* 3c. Internal whitespace and accents survive the single trim. */
  const multiline = "Primeira linha\n\nSegunda linha — ação";
  textarea.value = "  " + multiline + "  ";
  const multilineRequest = submit(form, "Seed");
  check(
    multilineRequest.parameters.prompt === multiline,
    "internal blank lines and accents are preserved",
    JSON.stringify(multilineRequest.parameters.prompt)
  );

  /* 3d. Clearing a prefilled control must not issue a request, and the draft
     area explains why nothing was sent. */
  textarea.value = "   ";
  result.textContent = "";
  const cleared = submit(form, "Seed");
  check(cleared.event.defaultPrevented === true, "clearing the prefill blocks the request");
  check(
    Object.prototype.hasOwnProperty.call(cleared.parameters, "prompt") === false,
    "a cleared prefill emits no prompt",
    JSON.stringify(cleared.parameters)
  );
  check(cleared.parameters.presentation_id === "deck1", "identity survives a refused clear");
  check(
    /Descreva a apresentação/.test(result.textContent),
    "clearing a prefill explains the empty prompt",
    result.textContent
  );

  /* 4. Changing the prompt and submitting again invalidates the first
     generation; its late reply must not overwrite the panel. */
  textarea.value = "First draft";
  const first = submit(form, "Seed");
  textarea.value = "Second draft";
  const second = submit(form, "Seed");
  check(
    second.requestConfig.__gbSlidesAiToken > first.requestConfig.__gbSlidesAiToken,
    "a newer submit gets a newer generation token"
  );
  respond(form, first.requestConfig, true, JSON.stringify({ response: "stale answer" }));
  check(result.textContent !== "stale answer", "the stale reply is discarded", result.textContent);
  respond(form, second.requestConfig, true, JSON.stringify({ response: "fresh answer" }));
  check(result.textContent === "fresh answer", "the current reply populates the panel", result.textContent);

  /* 5. Closing and reopening the dialog replaces the result surface; a reply
     bound to the old panel is stale even if it arrives afterwards. */
  const old = submit(form, "Seed");
  const oldConfig = old.requestConfig;
  host.innerHTML =
    '<div class="sl-modal"><div id="ai-result" role="status"></div>' +
    '<form hx-post="/api/slides/ai"><textarea name="prompt">Reopened</textarea></form></div>';
  const reopenedResult = host.querySelector("#ai-result");
  respond(form, oldConfig, true, JSON.stringify({ response: "old panel answer" }));
  check(reopenedResult.textContent !== "old panel answer", "a reply for the closed dialog is discarded");

  /* 6. A failed generation says so, keeps the draft, and a retry with changed
     text sends the new text. */
  const currentForm = host.querySelector("form");
  const currentTextarea = host.querySelector('textarea[name="prompt"]');
  currentTextarea.value = "Try this";
  const failing = submit(currentForm, "Seed");
  respond(currentForm, failing.requestConfig, false, '{"error":"ai_unavailable"}');
  check(/Tente novamente/.test(reopenedResult.textContent), "a failed generation offers a retry", reopenedResult.textContent);
  check(currentTextarea.value === "Try this", "the failed draft stays in the control", currentTextarea.value);

  currentTextarea.value = "Try this, revised";
  const retry = submit(currentForm, "Seed");
  check(retry.parameters.prompt === "Try this, revised", "the retry sends the changed text", JSON.stringify(retry.parameters.prompt));
  respond(currentForm, retry.requestConfig, true, JSON.stringify({ response: "retry worked" }));
  check(reopenedResult.textContent === "retry worked", "the retry reply populates the panel", reopenedResult.textContent);

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
