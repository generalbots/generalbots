pub const METADATA_SCENARIO_JS: &str = r####"
(async function () {
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  try {
    window.sendMessage = sendMessage;
    __setProject("Alpha", "proj-A", "main");
    VibeRunReview.load();
    await __flush(12);
    document.getElementById("vibeReviewSnippet").checked = false;
    document.getElementById("vibeReviewAsk").click();
    await __flush(4);
    var askButtons = document.querySelectorAll(".gb-entity-ask");
    check(askButtons.length === 1, "Ask opens one Chat handoff panel");
    if (askButtons.length) askButtons[0].click();
    await __flush(8);
    var state = __getState();
    check(state.input.value.length > 0, "Chat composer receives the reviewed question");
    sendMessage();
    await __flush(8);
    state = __getState();
    check(state.sent.length === 1, "review ask sends one Chat request");
    var content = String((state.sent[0] || {}).content || "");
    globalThis.__FIRST_CONTENT__ = content;
    check(content.indexOf("proj-A") !== -1, "Chat request carries the selected project id");
    check(content.indexOf("Alpha") !== -1, "Chat request carries the selected project name");
    check(content.indexOf("main") !== -1, "Chat request carries the selected branch");
    check(content.indexOf("index.html") !== -1, "Chat request carries the selected file");
    check(content.indexOf("{") === -1, "Chat request contains no raw localization placeholder");
    check(content.indexOf("oldCode") === -1 && content.indexOf("newCode") === -1 && content.indexOf("<old>") === -1,
      "snippet-off request carries no source code");
  } catch (error) {
    failures.push("exception: " + (error && error.message ? error.message : error));
  }
  globalThis.__RESULT__ = JSON.stringify({
    failures: failures,
    firstContent: globalThis.__FIRST_CONTENT__ || ""
  });
})();
"####;

pub const STALE_SCENARIO_JS: &str = r####"
(async function () {
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  try {
    window.sendMessage = sendMessage;
    __setProject("Alpha", "proj-A", "main");
    VibeRunReview.load();
    await __flush(12);
    document.getElementById("vibeReviewSnippet").checked = false;
    document.getElementById("vibeReviewAsk").click();
    await __flush(4);
    var askButtons = document.querySelectorAll(".gb-entity-ask");
    check(askButtons.length === 1, "Ask opens one Chat handoff panel");
    if (askButtons.length) askButtons[0].click();
    await __flush(8);
    var state = __getState();
    var draftBefore = state.input.value;
    check(draftBefore.length > 0, "Chat composer receives the reviewed question");
    __setProject("Beta", "proj-B", "release");
    document.dispatchEvent({ type: "gb:vibe-project", detail: { id: "proj-B", project: "Beta", project_type: "website" } });
    await __flush(2);
    sendMessage();
    await __flush(4);
    state = __getState();
    check(state.sent.length === 0, "stale selection blocks Chat submission");
    check(state.input.value === draftBefore, "stale selection keeps the composer draft");
    check(state.bubbles.length === 0, "stale selection paints no user bubble");
    check(state.notices.length > 0 && state.notices[state.notices.length - 1].kind === "error",
      "stale selection surfaces a localized error");
  } catch (error) {
    failures.push("exception: " + (error && error.message ? error.message : error));
  }
  globalThis.__RESULT__ = JSON.stringify({ failures: failures });
})();
"####;

pub const SCENARIO_JS: &str = r####"
(async function () {
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  try {
    window.sendMessage = sendMessage;
    __setProject("Alpha", "proj-A", "main");

    VibeRunReview.load();
    await __flush(12);
    check(document.getElementById("vibeReviewFile").textContent.indexOf("index.html") !== -1,
      "review header names the reviewed file");
    document.getElementById("vibeReviewSnippet").checked = false;
    document.getElementById("vibeReviewAsk").click();
    await __flush(4);
    var askButtons = document.querySelectorAll(".gb-entity-ask");
    check(askButtons.length === 1, "Ask opens one Chat handoff panel");
    if (askButtons.length) askButtons[0].click();
    await __flush(8);
    var state = __getState();
    check(state.input.value.length > 0, "Chat composer receives the reviewed question");
    sendMessage();
    await __flush(8);
    state = __getState();
    check(state.sent.length === 1, "localized review ask sends one Chat request");
    var req = state.sent[0] || {};
    var content = String(req.content || "");
    globalThis.__FIRST_CONTENT__ = content;
    check(content.indexOf("proj-A") !== -1, "Chat request carries the selected project id");
    check(content.indexOf("Alpha") !== -1, "Chat request carries the selected project name");
    check(content.indexOf("main") !== -1, "Chat request carries the selected branch");
    check(content.indexOf("index.html") !== -1, "Chat request carries the selected file");
    check(content.indexOf("{") === -1, "Chat request contains no raw localization placeholder");
    check(content.indexOf("oldCode") === -1 && content.indexOf("newCode") === -1 && content.indexOf("<old>") === -1,
      "snippet-off request carries no source code");
    check(state.bubbles.length === 1, "successful send paints one user bubble");
    check(state.input.value === "", "successful send clears the composer");

    __resetConversation();
    VibeRunReview.load();
    await __flush(12);
    document.getElementById("vibeReviewSnippet").checked = false;
    document.getElementById("vibeReviewAsk").click();
    await __flush(4);
    askButtons = document.querySelectorAll(".gb-entity-ask");
    if (askButtons.length) askButtons[0].click();
    await __flush(8);
    state = __getState();
    var draftBefore = state.input.value;
    state.fileInput.files = [{ name: "context.txt", unreadable: true }];
    sendMessage();
    await __flush(8);
    state = __getState();
    check(state.sent.length === 0, "failed attachment does not send a context-dependent request");
    check(state.bubbles.length === 0, "failed attachment paints no user bubble");
    check(state.input.value === draftBefore, "failed attachment keeps the reviewed draft for retry");
    check(state.notices.length === 1 && state.notices[0].kind === "error",
      "failed attachment surfaces one retryable error");
    check(state.fileChip.textContent.indexOf("context.txt") !== -1 &&
      state.fileChip.style.display === "inline-flex",
      "failed attachment keeps the retry state visible in the chip");
    state.fileInput.files = [{ name: "context.txt", unreadable: false }];
    sendMessage();
    await __flush(8);
    state = __getState();
    check(state.sent.length === 1, "retry after a failed attachment sends once");
    var retryReq = state.sent[0] || {};
    check(Array.isArray(retryReq.files) && retryReq.files.length === 1 &&
      retryReq.files[0].name === "context.txt", "retried attachment travels with the request");
    check(String(retryReq.content || "").indexOf("proj-A") !== -1,
      "retried request keeps the selected project context");

    __resetConversation();
    VibeRunReview.load();
    await __flush(12);
    document.getElementById("vibeReviewSnippet").checked = false;
    document.getElementById("vibeReviewAsk").click();
    await __flush(4);
    askButtons = document.querySelectorAll(".gb-entity-ask");
    if (askButtons.length) askButtons[0].click();
    await __flush(8);
    state = __getState();
    draftBefore = state.input.value;
    __setProject("Beta", "proj-B", "release");
    document.dispatchEvent({ type: "gb:vibe-project", detail: { id: "proj-B", project: "Beta", project_type: "website" } });
    await __flush(2);
    sendMessage();
    await __flush(4);
    state = __getState();
    check(state.sent.length === 0, "stale selection blocks Chat submission");
    check(state.input.value === draftBefore, "stale selection keeps the composer draft");
    check(state.bubbles.length === 0, "stale selection paints no user bubble");
    check(state.notices.length > 0 && state.notices[state.notices.length - 1].kind === "error",
      "stale selection surfaces a localized error");
    check(state.notices[state.notices.length - 1].message.indexOf("selecion") !== -1 ||
      state.notices[state.notices.length - 1].message.indexOf("selected") !== -1,
      "stale selection error is localized");

    __setProject("Alpha", "proj-A", "main");
    var card = document.createElement("div");
    card.dataset = {};
    var detail = {
      detail: {
        project_id: "proj-A",
        project_name: "Alpha",
        intent: "Read-only consent check",
        params: { project_id: "proj-A", project_name: "Alpha", intent: "Read-only consent check" },
        resume: { kind: "vibe_run", method: "POST", path: "/api/vibe/run" }
      }
    };
    GBConsentVibe.onApproved(card, detail, "allow_once");
    await __flush(8);
    state = __getState();
    check(state.sent.length === 1, "approved consent dispatches one Chat request");
    var consentReq = state.sent[0] || {};
    check(consentReq.content === "Read-only consent check",
      "consent intent is not polluted by a stale review context");
    check(consentReq.project_context && consentReq.project_context.project_id === "proj-A",
      "consent request carries the reviewed project context");
    check(consentReq.project_id === "proj-A" && consentReq.project_name === "Alpha",
      "consent request carries project metadata");
    check(card.dataset.vibeRunDispatched === "1", "consent card records the dispatch");
  } catch (error) {
    failures.push("exception: " + (error && error.message ? error.message : error));
  }
  globalThis.__RESULT__ = JSON.stringify({
    failures: failures,
    firstContent: globalThis.__FIRST_CONTENT__ || ""
  });
})();
"####;
