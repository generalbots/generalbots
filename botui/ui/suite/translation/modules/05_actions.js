"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;
  var api = A.api;
  var render = A.render;
  var detectSequence = 0;

  function messageForCode(code, status) {
    if (status === 401 || status === 403) return A.t("translation-error-access-denied");
    var message = A.t("translation-error-generic");
    if (code === "translation_provider_unavailable") message = A.t("translation-error-no-provider");
    else if (code === "translation_budget_exhausted") message = A.t("translation-error-budget");
    else if (code === "translation_nothing_pending") message = A.t("translation-error-nothing-pending");
    else if (code === "translation_glossary_required") message = A.t("translation-glossary-required");
    else if (code === "translation_empty_source") message = A.t("translation-empty-source");
    return message;
  }

  function fail(error) {
    var message = messageForCode(error && error.code, error && error.status);
    if (error && error.message && error.status !== 401 && error.status !== 403 &&
        error.code !== "translation_provider_unavailable" &&
        error.code !== "translation_budget_exhausted" &&
        error.code !== "translation_nothing_pending" &&
        error.code !== "translation_glossary_required" &&
        error.code !== "translation_empty_source") {
      message = message + " " + error.message;
    }
    A.setStatus(message, "error");
    setBusy(false);
  }

  function setBusy(busy) {
    A.state.busy = !!busy;
    ["trStart", "trTranslate", "trApprove", "trDetect", "trGlossaryCreate"].forEach(
      function (id) {
        var node = document.getElementById(id);
        if (node) node.disabled = !!busy;
      }
    );
  }

  function sameId(left, right) {
    return String(left == null ? "" : left) === String(right == null ? "" : right);
  }

  function currentDraftId() {
    return A.state.draft && A.state.draft.id ? String(A.state.draft.id) : "";
  }

  function isCurrentLoad(request) {
    return A.state.loadSequence === request.sequence && sameId(A.state.activeDraftId, request.draftId);
  }

  function localRevision(segmentId) {
    return (A.state.segmentRevisions || {})[segmentId] || 0;
  }

  function isCurrentSave(request) {
    return (A.state.latestSaveBySegment || {})[request.segmentId] === request.sequence &&
      A.state.loadSequence === request.loadSequence &&
      sameId(A.state.activeDraftId, request.draftId) &&
      sameId(currentDraftId(), request.draftId);
  }

  function value(id) {
    var node = document.getElementById(id);
    return node ? node.value || "" : "";
  }

  function selectedGlossaryIds() {
    var host = document.getElementById("trGlossaryList");
    if (!host) return [];
    return Array.prototype.slice
      .call(host.querySelectorAll("input[data-glossary-id]:checked"))
      .map(function (input) {
        return input.getAttribute("data-glossary-id");
      });
  }

  function loadAll() {
    A.setStatus("", null);
    var pending = [
      api
        .strategies()
        .then(function (data) {
          render.languages(data.languages);
          render.strategies(data.strategies);
        })
        .catch(fail),
      api
        .glossaries()
        .then(function (data) {
          render.glossaries(data.glossaries);
        })
        .catch(fail),
      api
        .listDrafts()
        .then(function (data) {
          render.drafts(data.drafts);
        })
        .catch(fail),
      api
        .budget()
        .then(function (data) {
          A.state.budget = data.budget;
          render.budget(data.budget);
        })
        .catch(fail)
    ];
    return Promise.all(pending);
  }

  function revealReview(trigger) {
    if (!trigger || !trigger.isConnected) return;
    var app = trigger.closest(".gb-translation");
    var panel = app && app.querySelector(".gb-tr-review");
    var compose = app && app.querySelector(".gb-tr-compose");
    if (!panel || !compose) return;
    var active = document.activeElement;
    if (active && active !== document.body && active !== trigger) return;
    var reviewBox = panel.getBoundingClientRect();
    var composeBox = compose.getBoundingClientRect();
    // The short phone layout moves the review above the composer.
    if (reviewBox.left >= composeBox.right || composeBox.left >= reviewBox.right) return;
    var layout = panel.closest(".gb-tr-layout");
    var scroller = layout && getComputedStyle(layout).overflowY === "auto" ? layout : app;
    panel.focus({ preventScroll: true });
    scroller.scrollTop += reviewBox.top - scroller.getBoundingClientRect().top - scroller.clientTop;
  }

  function openDraft(id, trigger) {
    var request = { draftId: String(id), sequence: ++A.state.loadSequence };
    A.state.activeDraftId = request.draftId;
    setBusy(true);
    if (A.dirty && typeof A.dirty.resetFor === "function") A.dirty.resetFor(id);
    return api
      .getDraft(id)
      .then(function (data) {
        if (!isCurrentLoad(request)) return null;
        A.state.draft = data.draft;
        render.draftMeta(data.draft);
        render.segments(data.draft);
        revealReview(trigger);
        if (data.draft && data.draft.source_language) {
          var source = document.getElementById("trSourceLang");
          if (source) source.value = data.draft.source_language;
        }
        if (data.draft && data.draft.target_language) {
          var target = document.getElementById("trTargetLang");
          if (target) target.value = data.draft.target_language;
        }
        return api.versions(id);
      })
      .then(function (data) {
        if (!data || !isCurrentLoad(request)) return;
        render.versions(data ? data.versions : []);
        render.drafts(A.state.drafts);
        A.setStatus("", null);
      })
      .catch(function (error) { if (isCurrentLoad(request)) fail(error); })
      .then(function () {
        if (isCurrentLoad(request)) setBusy(false);
      });
  }

  function startDraft() {
    var text = value("trText");
    if (!text.trim()) {
      A.setStatus(A.t("translation-empty-source"), "error");
      return;
    }
    var body = {
      title: value("trTitle"),
      text: text,
      target_language: value("trTargetLang") || "en",
      mode: value("trMode") || "fast",
      strategy: value("trStrategy") || "direct",
      glossary_ids: selectedGlossaryIds()
    };
    var botName = window.__INITIAL_BOT_NAME__ || (window.GBAssistant && window.GBAssistant.botName) || "";
    if (botName) body.bot_name = botName;
    if (value("trSourceLang")) body.source_language = value("trSourceLang");
    setBusy(true);
    api
      .createDraft(body)
      .then(function (data) {
        A.state.draft = data.draft;
        A.state.activeDraftId = String(data.draft.id);
        if (A.dirty && typeof A.dirty.resetFor === "function") A.dirty.resetFor(data.draft.id);
        render.draftMeta(data.draft);
        render.segments(data.draft);
        A.setStatus(A.t("translation-notice-started"), "busy");
        revealReview(document.getElementById("trStart"));
        return api.listDrafts().then(function (list) {
          render.drafts(list.drafts);
          return openDraft(data.draft.id);
        });
      })
      .catch(fail)
      .then(function () {
        setBusy(false);
      });
  }

  function detectLanguage() {
    var text = value("trText");
    var host = document.getElementById("trDetected");
    var sequence = ++detectSequence;
    if (!text.trim()) {
      if (host) host.textContent = "";
      return;
    }
    api
      .detect(text)
      .then(function (data) {
        if (sequence !== detectSequence || value("trText") !== text) return;
        A.state.detected = data;
        if (host) {
          host.textContent =
            data.language === "und"
              ? A.t("translation-detected-none")
              : A.t("translation-detected", { language: data.label, confidence: data.confidence });
        }
        var select = document.getElementById("trSourceLang");
        if (select && data.language && data.language !== "und") select.value = data.language;
      })
      .catch(function (error) {
        if (sequence === detectSequence && value("trText") === text) fail(error);
      });
  }

  function createGlossary() {
    var terms = value("trGlossaryTerms");
    if (!terms.trim()) {
      A.setStatus(A.t("translation-empty-glossary"), "error");
      return;
    }
    setBusy(true);
    api
      .createGlossary({ name: value("trGlossaryName"), text: terms, description: "", format: "" })
      .then(function (data) {
        var skipped = data.skipped || 0;
        A.setStatus(
          A.t("translation-notice-glossary") +
            (skipped ? " " + A.t("translation-glossary-skipped", { count: skipped }) : ""),
          "busy"
        );
        var box = document.getElementById("trGlossaryTerms");
        if (box) box.value = "";
        var nameBox = document.getElementById("trGlossaryName");
        if (nameBox) nameBox.value = "";
        return api.glossaries().then(function (list) {
          render.glossaries(list.glossaries);
        });
      })
      .catch(fail)
      .then(function () {
        setBusy(false);
      });
  }

  function cancelRun() {
    var draft = A.state.draft;
    if (!draft) return;
    if (A.state.controller) A.state.controller.abort();
    api
      .cancel(draft.id)
      .then(function (data) {
        if (data.job) A.setStatus(A.statusLabel(data.job.state, A.RUN_STATUS), "busy");
        return openDraft(draft.id);
      })
      .catch(fail);
  }

  function saveSegment(segmentId, target) {
    var draftId = currentDraftId();
    if (!draftId) return;
    var key = String(segmentId);
    var request = {
      draftId: draftId,
      segmentId: key,
      revision: localRevision(key),
      sequence: ++A.state.saveSequence,
      loadSequence: A.state.loadSequence,
    };
    A.state.latestSaveBySegment[key] = request.sequence;
    api
      .editSegment(segmentId, target)
      .then(function (data) {
        if (!isCurrentSave(request)) return;
        var newerTyping = localRevision(key) !== request.revision;
        if (!newerTyping) {
          if (A.dirty && typeof A.dirty.clear === "function") A.dirty.clear(segmentId);
          A.state.draft = data.draft;
          render.draftMeta(data.draft);
          render.segments(data.draft);
          A.setStatus(A.t("translation-notice-saved"), "busy");
        }
      })
      .catch(function (error) { if (isCurrentSave(request)) fail(error); });
  }

  function approve() {
    var draft = A.state.draft;
    if (!draft) return;
    var request = { draftId: String(draft.id), sequence: A.state.loadSequence };
    setBusy(true);
    api
      .approve(request.draftId, value("trNote"))
      .then(function (data) {
        if (!isCurrentLoad(request)) return null;
        A.state.draft = data.draft;
        render.draftMeta(data.draft);
        render.segments(data.draft);
        A.setStatus(A.t("translation-notice-approved"), "busy");
        return api.versions(request.draftId).then(function (list) {
          if (!isCurrentLoad(request)) return null;
          render.versions(list.versions);
          return api.listDrafts().then(function (fresh) {
            if (isCurrentLoad(request)) render.drafts(fresh.drafts);
          });
        });
      })
      .catch(function (error) { if (isCurrentLoad(request)) fail(error); })
      .then(function () {
        if (isCurrentLoad(request)) setBusy(false);
      });
  }

  function restore(version) {
    var draft = A.state.draft;
    if (!draft) return;
    setBusy(true);
    api
      .restore(draft.id, version)
      .then(function () {
        A.setStatus(A.t("translation-notice-restored"), "busy");
        return openDraft(draft.id);
      })
      .catch(fail)
      .then(function () {
        setBusy(false);
      });
  }

  A.actions = {
    fail: fail,
    messageForCode: messageForCode,
    setBusy: setBusy,
    loadAll: loadAll,
    openDraft: openDraft,
    startDraft: startDraft,
    detectLanguage: detectLanguage,
    createGlossary: createGlossary,
    cancelRun: cancelRun,
    saveSegment: saveSegment,
    approve: approve,
    restore: restore
  };
})();
