"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;
  var api = A.api;
  var render = A.render;

  function fail(error) {
    var message = A.t("translation-error-generic");
    var code = error && error.code;
    if (code === "translation_provider_unavailable") message = A.t("translation-error-no-provider");
    else if (code === "translation_budget_exhausted") message = A.t("translation-error-budget");
    else if (code === "translation_nothing_pending") message = A.t("translation-error-nothing-pending");
    else if (code === "translation_glossary_required") message = A.t("translation-glossary-required");
    else if (code === "translation_empty_source") message = A.t("translation-empty-source");
    else if (error && error.message) message = A.t("translation-error-generic") + " " + error.message;
    A.setStatus(message, "error");
    setBusy(false);
  }

  function setBusy(busy) {
    A.state.busy = !!busy;
    ["trStart", "trTranslate", "trCancel", "trApprove", "trDetect", "trGlossaryCreate"].forEach(
      function (id) {
        var node = document.getElementById(id);
        if (node) node.disabled = !!busy;
      }
    );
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

  function openDraft(id) {
    setBusy(true);
    if (A.dirty && typeof A.dirty.resetFor === "function") A.dirty.resetFor(id);
    return api
      .getDraft(id)
      .then(function (data) {
        A.state.draft = data.draft;
        render.draftMeta(data.draft);
        render.segments(data.draft);
        if (data.draft && data.draft.target_language) {
          var target = document.getElementById("trTargetLang");
          if (target) target.value = data.draft.target_language;
        }
        return api.versions(id);
      })
      .then(function (data) {
        render.versions(data ? data.versions : []);
        render.drafts(A.state.drafts);
        A.setStatus("", null);
      })
      .catch(fail)
      .then(function () {
        setBusy(false);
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
        if (A.dirty && typeof A.dirty.resetFor === "function") A.dirty.resetFor(data.draft.id);
        render.draftMeta(data.draft);
        render.segments(data.draft);
        A.setStatus(A.t("translation-notice-started"), "busy");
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
    if (!text.trim()) {
      if (host) host.textContent = "";
      return;
    }
    api
      .detect(text)
      .then(function (data) {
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
      .catch(fail);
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
    api
      .editSegment(segmentId, target)
      .then(function (data) {
        if (A.dirty && typeof A.dirty.clear === "function") A.dirty.clear(segmentId);
        A.state.draft = data.draft;
        render.draftMeta(data.draft);
        render.segments(data.draft);
        A.setStatus(A.t("translation-notice-saved"), "busy");
      })
      .catch(fail);
  }

  function approve() {
    var draft = A.state.draft;
    if (!draft) return;
    setBusy(true);
    api
      .approve(draft.id, value("trNote"))
      .then(function (data) {
        A.state.draft = data.draft;
        render.draftMeta(data.draft);
        render.segments(data.draft);
        A.setStatus(A.t("translation-notice-approved"), "busy");
        return api.versions(draft.id).then(function (list) {
          render.versions(list.versions);
          return api.listDrafts().then(function (fresh) {
            render.drafts(fresh.drafts);
          });
        });
      })
      .catch(fail)
      .then(function () {
        setBusy(false);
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
