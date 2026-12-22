"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;

  // The action module loads after this one, so it is resolved at call time
  // instead of captured when the handlers are bound.
  function run(name) {
    var args = Array.prototype.slice.call(arguments, 1);
    var actions = A.actions || {};
    if (typeof actions[name] === "function") actions[name].apply(actions, args);
  }

  function on(id, event, handler) {
    var node = document.getElementById(id);
    if (!node) return;
    node.addEventListener(event, handler);
  }

  function bind() {
    on("trRefresh", "click", function () {
      run("loadAll");
    });
    on("trStart", "click", function () {
      run("startDraft");
    });
    on("trDetect", "click", function () {
      run("detectLanguage");
    });
    on("trGlossaryCreate", "click", function () {
      run("createGlossary");
    });
    on("trTranslate", "click", function () {
      run("translate");
    });
    function activateNextUnreviewed() {
      if (A.render && typeof A.render.nextUnreviewed === "function") A.render.nextUnreviewed();
    }
    on("trNextUnreviewed", "click", activateNextUnreviewed);
    on("trNextUnreviewed", "keydown", function (event) {
      if (event.key !== "Enter" && event.key !== " ") return;
      if (event.repeat) return;
      event.preventDefault();
      activateNextUnreviewed();
    });
    on("trCancel", "click", function () {
      run("cancelRun");
    });
    on("trApprove", "click", function () {
      run("approve");
    });
    on("trExportCsv", "click", function () {
      run("exportCsv");
    });
    on("trExportText", "click", function () {
      run("exportText");
    });
    on("trStrategy", "change", function () {
      A.render.strategyHint();
    });
    on("trText", "keydown", function (event) {
      if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
      event.preventDefault();
      run("startDraft");
    });

    var drafts = document.getElementById("trDrafts");
    if (drafts) {
      drafts.addEventListener("click", function (event) {
        var button = event.target.closest("[data-draft-id]");
        if (!button) return;
        run("openDraft", button.getAttribute("data-draft-id"), button);
      });
    }

    var segments = document.getElementById("trSegments");
    if (segments) {
      segments.addEventListener("input", function (event) {
        var box = event.target.closest(".gb-tr-seg-target");
        var row = box ? box.closest("[data-segment-id]") : null;
        if (!row) return;
        if (!A.state.dirtySegments) A.state.dirtySegments = {};
        var segmentId = row.getAttribute("data-segment-id");
        if (!A.state.segmentRevisions) A.state.segmentRevisions = {};
        A.state.segmentRevisions[segmentId] = (A.state.segmentRevisions[segmentId] || 0) + 1;
        A.state.dirtySegments[segmentId] = box.value;
        if (A.state.draft && A.state.draft.id) A.state.dirtyDraftId = A.state.draft.id;
        box.dataset.dirty = "1";
      });
      segments.addEventListener("click", function (event) {
        var resolveButton = event.target.closest("[data-diff-source]");
        if (resolveButton) {
          var diffRow = resolveButton.closest("[data-segment-id]");
          if (!diffRow) return;
          run(
            "resolveGlossary",
            diffRow.getAttribute("data-segment-id"),
            resolveButton.getAttribute("data-diff-source")
          );
          return;
        }
        var button = event.target.closest("[data-seg-save]");
        if (!button) return;
        var row = button.closest("[data-segment-id]");
        var box = row ? row.querySelector(".gb-tr-seg-target") : null;
        run("saveSegment", button.getAttribute("data-seg-save"), box ? box.value : "");
      });
    }

    var versions = document.getElementById("trVersions");
    if (versions) {
      versions.addEventListener("click", function (event) {
        var button = event.target.closest("[data-version]");
        if (!button) return;
        run("restore", button.getAttribute("data-version"));
      });
    }

    // A locale change re-renders the shell, the picker hint and every row the
    // renderer generated, so the panel never keeps a stale language.
    window.addEventListener("localeChanged", function () {
      A.applyI18n(document.querySelector('[data-gb-app="translation"]') || document);
      A.render.all();
      A.render.strategyHint();
    });
  }

  A.events = { bind: bind };
})();
