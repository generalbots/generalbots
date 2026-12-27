"use strict";

/* #3536 — content draft flow (template, AI review, save, publish).
 * Split out of learn-app.js so the console file stays under the 450-line limit.
 * The draft is only persisted after an explicit Save or Publish. */
(function (window) {
  if (window.GBLearnCreator) return;

  var api = null;
  var draftState = null;
  var draftSnapshot = null;
  var draftOrigin = null;
  var contentRequestInFlight = false;
  var aiRequestInFlight = false;
  var aiRequestToken = 0;

  function tr(key, fallback, params) {
    return api && typeof api.t === "function" ? api.t(key, fallback, params) : fallback;
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function setCreatorStatus(message, isError) {
    var node = byId("la-creator-status");
    if (!node) return;
    node.textContent = message;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    if (isError) node.setAttribute("data-tone", "error");
    else node.removeAttribute("data-tone");
  }

  function authoringRestriction() {
    var auth = (window.GBSession && window.GBSession.auth) || window.__GB_SESSION__ || null;
    if (!auth) return "";
    var role = String(auth.role || "").toLowerCase();
    if (role === "guest" || role === "anonymous" || role === "viewer" || role === "read-only" || role === "readonly") {
      return tr("learn-app-error-restricted", "You do not have permission to author learning content. Ask an administrator for access.");
    }
    if (auth.is_authenticated === false || auth.authenticated === false || auth.status === "anonymous") {
      return tr("learn-app-error-signin", "Sign in to create or save learning content.");
    }
    return "";
  }

  function readEditor() {
    var title = byId("la-content-title");
    var desc = byId("la-content-desc");
    var type = byId("la-content-type");
    return {
      title: title ? title.value : "",
      description: desc ? desc.value : "",
      type: type ? type.value : "lesson",
    };
  }

  function writeEditor(snapshot) {
    if (!snapshot) return;
    var title = byId("la-content-title");
    var desc = byId("la-content-desc");
    var type = byId("la-content-type");
    if (title) title.value = snapshot.title || "";
    if (desc) desc.value = snapshot.description || "";
    if (type) type.value = snapshot.type || "lesson";
    updateContentCapability();
  }

  function templateLabel(type) {
    if (type === "quiz") return tr("learn-app-quiz", "Quiz");
    if (type === "video") return tr("nav-video", "Video");
    if (type === "document") return tr("learn-app-document", "Document");
    if (type === "interactive") return tr("learn-app-interactive", "Interactive");
    if (type === "assistant") return tr("learn-app-ai-assist", "AI Assist");
    return tr("learn-app-lesson", "Lesson");
  }

  function setTemplateSelection(type) {
    document.querySelectorAll(".learn-app-template-card").forEach(function (card) {
      card.setAttribute("aria-pressed", card.getAttribute("data-template") === type ? "true" : "false");
    });
  }

  function focusEditorTitle() {
    var title = byId("la-content-title");
    if (title && typeof title.focus === "function") title.focus();
  }

  function updateAiControls() {
    var assistant = Boolean(draftState && draftState.assistant);
    var aiBtn = byId("la-ai-draft");
    var review = byId("la-ai-review");
    if (aiBtn) aiBtn.hidden = !assistant;
    if (review && !assistant) review.hidden = true;
  }

  function setEditorBusy(busy) {
    ["la-save-draft", "la-publish-content", "la-cancel-draft", "la-ai-draft", "la-ai-apply"].forEach(function (id) {
      var el = byId(id);
      if (el) el.disabled = Boolean(busy) || (id !== "la-cancel-draft" && id !== "la-ai-draft" && id !== "la-ai-apply" && unsupportedContentType());
    });
  }

  function unsupportedContentType() {
    var type = byId("la-content-type");
    return Boolean(type && type.value === "quiz");
  }

  function updateContentCapability() {
    var unsupported = unsupportedContentType();
    var note = byId("la-content-capability-note");
    if (note) {
      note.hidden = !unsupported;
      note.textContent = unsupported
        ? tr("learn-app-quiz-draft-disabled", "Quiz questions, scoring and attempts are not available yet. This draft cannot be saved or published as a runnable quiz.")
        : "";
    }
    ["la-save-draft", "la-publish-content"].forEach(function (id) {
      var button = byId(id);
      if (button) button.disabled = Boolean(contentRequestInFlight) || unsupported;
    });
  }

  function resetAiReview() {
    var review = byId("la-ai-review");
    var suggestion = byId("la-ai-suggestion");
    if (review) review.hidden = true;
    if (suggestion) suggestion.value = "";
  }

  function createContent(type, trigger) {
    var denied = authoringRestriction();
    if (denied) {
      setCreatorStatus(denied, true);
      if (api.showFeedback) api.showFeedback(denied, "error");
      if (trigger && typeof trigger.focus === "function") trigger.focus();
      return;
    }
    if (draftState && draftState.type === type) {
      draftOrigin = trigger || draftOrigin;
      setCreatorStatus(tr("learn-app-draft-already", "This draft is already open in the editor."), false);
      focusEditorTitle();
      return;
    }
    var title = byId("la-content-title");
    var desc = byId("la-content-desc");
    var typeEl = byId("la-content-type");
    if (!draftState) {
      draftSnapshot = readEditor();
      if (title) title.value = "";
      if (desc) desc.value = "";
    }
    draftOrigin = trigger || draftOrigin;
    draftState = { type: type, assistant: type === "assistant", savedId: null, savedSignature: null };
    if (typeEl) typeEl.value = type === "assistant" ? "lesson" : type;
    updateContentCapability();
    resetAiReview();
    setTemplateSelection(type);
    updateAiControls();
    setCreatorStatus(tr("learn-app-draft-open", "Draft open: { $type }. Review the text before saving.", { type: templateLabel(type) }), false);
    focusEditorTitle();
  }

  function cancelDraft() {
    if (!draftState) {
      setCreatorStatus(tr("learn-app-draft-choose", "Choose a template to start a draft."), false);
      return;
    }
    var origin = draftOrigin;
    var canceledType = draftState.type;
    aiRequestToken++;
    aiRequestInFlight = false;
    contentRequestInFlight = false;
    writeEditor(draftSnapshot);
    draftSnapshot = null;
    draftState = null;
    setTemplateSelection(null);
    updateAiControls();
    resetAiReview();
    setEditorBusy(false);
    setCreatorStatus(tr("learn-app-draft-canceled", "Draft canceled. Your previous editor content was restored."), false);
    var target = (origin && origin.isConnected) ? origin : document.querySelector('.learn-app-template-card[data-template="' + canceledType + '"]');
    if (target && typeof target.focus === "function") target.focus();
  }

  async function requestAiSuggestion() {
    if (aiRequestInFlight) return;
    if (!draftState) {
      setCreatorStatus(tr("learn-app-draft-choose", "Choose a template to start a draft."), true);
      return;
    }
    var titleEl = byId("la-content-title");
    var descEl = byId("la-content-desc");
    var title = titleEl ? titleEl.value : "";
    if (!title) {
      setCreatorStatus(tr("learn-app-title-required", "Enter a title before saving, publishing or asking AI."), true);
      if (titleEl) titleEl.focus();
      return;
    }
    var draft = draftState;
    var token = ++aiRequestToken;
    aiRequestInFlight = true;
    setEditorBusy(true);
    setCreatorStatus(tr("learn-app-ai-working", "Creating an AI suggestion…"), false);
    var data = await api.post("/api/learn/ai-assist", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ title: title, description: descEl ? descEl.value : "" }),
    });
    if (token !== aiRequestToken || draftState !== draft) {
      aiRequestInFlight = false;
      setEditorBusy(false);
      return;
    }
    aiRequestInFlight = false;
    setEditorBusy(false);
    if (!data || !data.suggestion) {
      if (api.lastStatus()) setCreatorStatus(api.messageForStatus(api.lastStatus()), true);
      return;
    }
    var suggestion = byId("la-ai-suggestion");
    var review = byId("la-ai-review");
    if (suggestion) suggestion.value = data.suggestion;
    if (review) review.hidden = false;
    setCreatorStatus(tr("learn-app-ai-review", "Review the suggestion, then apply it if it helps."), false);
    if (suggestion) suggestion.focus();
  }

  function applyAiSuggestion() {
    var suggestion = byId("la-ai-suggestion");
    var desc = byId("la-content-desc");
    if (!draftState || !suggestion || !suggestion.value) return;
    if (desc) desc.value = suggestion.value;
    draftState.savedId = null;
    draftState.savedSignature = null;
    var review = byId("la-ai-review");
    if (review) review.hidden = true;
    setCreatorStatus(tr("learn-app-ai-applied", "Suggestion applied to the draft. Review it before saving."), false);
    if (desc) desc.focus();
  }

  async function saveDraft() {
    if (contentRequestInFlight) return;
    if (!draftState) {
      setCreatorStatus(tr("learn-app-draft-choose", "Choose a template to start a draft."), true);
      return;
    }
    var titleEl = byId("la-content-title");
    var descEl = byId("la-content-desc");
    var typeEl = byId("la-content-type");
    var title = titleEl ? titleEl.value : "";
    var desc = descEl ? descEl.value : "";
    var type = typeEl ? typeEl.value : "lesson";
    if (type === "quiz") {
      updateContentCapability();
      setCreatorStatus(tr("learn-app-quiz-draft-disabled", "Quiz questions, scoring and attempts are not available yet. This draft cannot be saved or published as a runnable quiz."), true);
      return;
    }
    if (!title) {
      setCreatorStatus(tr("learn-app-title-required", "Enter a title before saving, publishing or asking AI."), true);
      if (titleEl) titleEl.focus();
      return;
    }
    var signature = JSON.stringify([title, desc, type]);
    if (draftState.savedSignature === signature && draftState.savedId) {
      setCreatorStatus(tr("learn-app-saved-already", "This draft was already saved."), false);
      return;
    }
    var draft = draftState;
    contentRequestInFlight = true;
    setEditorBusy(true);
    var data = await api.post("/api/learn/content", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ title: title, description: desc, type: type, status: "draft" }),
    });
    contentRequestInFlight = false;
    setEditorBusy(false);
    if (draftState !== draft) return;
    if (data) {
      draft.savedId = data.id || true;
      draft.savedSignature = signature;
      setCreatorStatus(tr("learn-app-draft-saved", "Draft saved. You can continue editing."), false);
      if (api.showFeedback) api.showFeedback(tr("learn-app-draft-saved", "Draft saved. You can continue editing."), "success");
    } else if (api.lastStatus()) {
      setCreatorStatus(api.messageForStatus(api.lastStatus()), true);
    }
  }

  async function publishContent() {
    if (contentRequestInFlight) return;
    var titleEl = byId("la-content-title");
    var descEl = byId("la-content-desc");
    var typeEl = byId("la-content-type");
    var title = titleEl ? titleEl.value : "";
    if (!title) {
      setCreatorStatus(tr("learn-app-title-required", "Enter a title before saving, publishing or asking AI."), true);
      if (titleEl) titleEl.focus();
      return;
    }
    var desc = descEl ? descEl.value : "";
    var type = typeEl ? typeEl.value : "lesson";
    if (type === "quiz") {
      updateContentCapability();
      setCreatorStatus(tr("learn-app-quiz-draft-disabled", "Quiz questions, scoring and attempts are not available yet. This draft cannot be saved or published as a runnable quiz."), true);
      return;
    }
    var draft = draftState;
    contentRequestInFlight = true;
    setEditorBusy(true);
    var data = await api.post("/api/learn/content", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ title: title, description: desc, type: type, status: "published" }),
    });
    contentRequestInFlight = false;
    setEditorBusy(false);
    if (draftState !== draft) return;
    if (data) {
      setCreatorStatus(tr("learn-app-published", "Content published."), false);
      if (api.showFeedback) api.showFeedback(tr("learn-app-published", "Content published."), "success");
    } else if (api.lastStatus()) {
      setCreatorStatus(api.messageForStatus(api.lastStatus()), true);
    }
  }

  function init(context) {
    api = context || {};
    updateContentCapability();
    return {
      createContent: createContent,
      cancelDraft: cancelDraft,
      requestAiSuggestion: requestAiSuggestion,
      applyAiSuggestion: applyAiSuggestion,
      saveDraft: saveDraft,
      publishContent: publishContent,
      updateContentCapability: updateContentCapability,
    };
  }

  window.GBLearnCreator = { init: init };
})(window);
