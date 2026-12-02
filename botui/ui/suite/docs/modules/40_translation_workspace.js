"use strict";

// #3096 / #3100 — the translation workspace: language detection, glossary
// upload, segmented drafts, one-segment edits, approval and version history.
// Every status write lands in the polite live region and every string goes
// through gbT. No schema is echoed back to the caller.

(function translationWorkspaceInit() {
  var host = document.getElementById("docs-translation-workspace");
  var openButton = document.getElementById("docsTranslationBtn");
  if (!host) return;

  var state = { jobId: null, segments: [] };

  var t = function (key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  };

  var say = function (message) {
    var status = document.getElementById("gbTranslationStatus");
    if (status) status.textContent = message;
  };

  var headers = function () {
    var base = { "Content-Type": "application/json" };
    var token = "";
    if (typeof window.getGBAccessToken === "function") {
      token = window.getGBAccessToken() || "";
    }
    if (!token && window.localStorage) {
      token = window.localStorage.getItem("gb-access-token") || window.localStorage.getItem("gb_token") || "";
    }
    if (token) base.Authorization = "Bearer " + token;
    return base;
  };

  function element(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function field(labelKey, labelText, id, placeholderKey, placeholderText) {
    var group = element("div", "gb-translation-field");
    var label = element("label", "gb-translation-label", t(labelKey, labelText));
    label.setAttribute("for", id);
    var input = element("input", "gb-translation-input");
    input.id = id;
    input.setAttribute("data-i18n-placeholder", placeholderKey);
    input.placeholder = t(placeholderKey, placeholderText);
    group.append(label, input);
    return group;
  }

  function renderSegments() {
    var list = document.getElementById("gbTranslationSegments");
    if (!list) return;
    list.textContent = "";
    state.segments.forEach(function (segment) {
      var row = element("div", "gb-translation-segment");
      var source = element("p", "gb-translation-source", segment.source || "");
      var target = element("p", "gb-translation-target", segment.target || "");
      var edit = element("input", "gb-translation-edit");
      edit.value = segment.target || "";
      edit.id = "gbTranslationSegment_" + segment.id;
      edit.setAttribute("aria-label", t("docs-translation-segment-edit", "Edit segment"));
      var apply = element("button", "gb-translation-apply", t("docs-translation-apply", "Apply"));
      apply.type = "button";
      apply.addEventListener("click", function () {
        var value = edit.value.trim();
        if (!value) {
          say(t("docs-translation-segment-empty", "The segment cannot be empty."));
          return;
        }
        fetch("/api/translation/segments/" + encodeURIComponent(segment.id), {
          method: "PATCH",
          credentials: "include",
          headers: headers(),
          body: JSON.stringify({ target: value }),
        })
          .then(function (response) {
            if (!response.ok) throw new Error(String(response.status));
            return response.json();
          })
          .then(function () {
            segment.target = value;
            target.textContent = value;
            say(t("docs-translation-segment-saved", "Segment saved."));
          })
          .catch(function () {
            say(t("docs-translation-segment-error", "The segment could not be saved."));
          });
      });
      row.append(source, target, edit, apply);
      list.append(row);
    });
  }

  function renderVersions(history) {
    var box = document.getElementById("gbTranslationVersions");
    if (!box) return;
    box.textContent = "";
    if (!history || !history.length) {
      box.append(element("p", "gb-translation-empty", t("docs-translation-no-versions", "No version yet.")));
      return;
    }
    history.forEach(function (version) {
      var label = t("docs-translation-version-label", "Version {number} · {count} segments · {note}")
        .replace("{number}", String(version.version == null ? "" : version.version))
        .replace("{count}", String(version.segment_count == null ? "" : version.segment_count))
        .replace("{note}", String(version.note || ""));
      box.append(element("p", "gb-translation-version", label));
    });
  }

  function loadVersions() {
    if (!state.jobId) return;
    fetch("/api/translation/jobs/" + encodeURIComponent(state.jobId) + "/versions", {
      credentials: "include",
      headers: headers(),
    })
      .then(function (response) {
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      })
      .then(function (payload) {
        renderVersions(payload.versions || payload || []);
      })
      .catch(function () {
        renderVersions([]);
      });
  }

  function buildPanel() {
    host.textContent = "";
    var form = element("form", "gb-translation-form");
    form.append(
      field("docs-translation-source-language", "Source language", "gbTranslationSource", "docs-translation-source-placeholder", "e.g. pt"),
      field("docs-translation-target-language", "Target language", "gbTranslationTarget", "docs-translation-target-placeholder", "e.g. en"),
      field("docs-translation-glossary", "Glossary", "gbTranslationGlossary", "docs-translation-glossary-placeholder", "e.g. legal-terms"),
    );
    var detect = element("button", "gb-translation-btn", t("docs-translation-detect", "Detect language"));
    detect.type = "button";
    detect.id = "gbTranslationDetect";
    var submit = element("button", "gb-translation-btn gb-translation-primary", t("docs-translation-create", "Create draft"));
    submit.type = "submit";
    var status = element("p", "gb-translation-status");
    status.id = "gbTranslationStatus";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    form.append(detect, submit, status);
    var segments = element("div", "gb-translation-segments");
    segments.id = "gbTranslationSegments";
    var versions = element("div", "gb-translation-versions");
    versions.id = "gbTranslationVersions";
    var actions = element("div", "gb-translation-actions");
    var translate = element("button", "gb-translation-btn", t("docs-translation-run", "Translate"));
    translate.type = "button";
    translate.id = "gbTranslationRun";
    var approve = element("button", "gb-translation-btn", t("docs-translation-approve", "Approve"));
    approve.type = "button";
    approve.id = "gbTranslationApprove";
    actions.append(translate, approve);
    host.append(form, segments, actions, versions);

    detect.addEventListener("click", function () {
      var source = document.getElementById("gbTranslationSource");
      var payload = { text: (source && source.value ? source.value.trim() : "") };
      if (!payload.text) {
        say(t("docs-translation-need-text", "Write the text to detect."));
        return;
      }
      fetch("/api/translation/detect", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify(payload),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function (payload) {
          var detected = payload.language || payload.detected || "";
          say(t("docs-translation-detected", "Detected language: {language}").replace("{language}", String(detected)));
        })
        .catch(function () {
          say(t("docs-translation-detect-error", "The language could not be detected."));
        });
    });

    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var source = document.getElementById("gbTranslationSource");
      var target = document.getElementById("gbTranslationTarget");
      var glossary = document.getElementById("gbTranslationGlossary");
      var payload = {
        source_text: source && source.value ? source.value.trim() : "",
        source_language: "auto",
        target_language: target && target.value ? target.value.trim() : "",
      };
      var glossaryId = glossary && glossary.value ? glossary.value.trim() : "";
      if (glossaryId) payload.glossary_id = glossaryId;
      if (!payload.source_text || !payload.target_language) {
        say(t("docs-translation-need-fields", "Write the text and the target language."));
        return;
      }
      say(t("docs-translation-creating", "Creating the draft…"));
      fetch("/api/translation/jobs", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify(payload),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function (payload) {
          var draft = payload && payload.draft ? payload.draft : {};
          state.jobId = draft.id || "";
          state.segments = draft.segments || [];
          renderSegments();
          loadVersions();
          var detected = payload && payload.detected ? payload.detected.label : "";
          var message = t("docs-translation-draft-ready", "Draft ready with {count} segments.").replace("{count}", String(state.segments.length));
          if (detected) message += " " + t("docs-translation-detected-inline", "Detected: {language}").replace("{language}", String(detected));
          say(message);
        })
        .catch(function () {
          say(t("docs-translation-create-error", "The draft could not be created."));
        });
    });

    translate.addEventListener("click", function () {
      if (!state.jobId) {
        say(t("docs-translation-no-job", "Create a draft first."));
        return;
      }
      say(t("docs-translation-translating", "Translating…"));
      fetch("/api/translation/jobs/" + encodeURIComponent(state.jobId) + "/translate", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify({}),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function (payload) {
          var draft = payload && payload.draft ? payload.draft : {};
          state.segments = draft.segments || state.segments;
          renderSegments();
          say(t("docs-translation-translated", "Translation complete."));
        })
        .catch(function () {
          say(t("docs-translation-translate-error", "The translation was refused."));
        });
    });

    approve.addEventListener("click", function () {
      if (!state.jobId) {
        say(t("docs-translation-no-job", "Create a draft first."));
        return;
      }
      fetch("/api/translation/jobs/" + encodeURIComponent(state.jobId) + "/approve", {
        method: "POST",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify({}),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then(function () {
          say(t("docs-translation-approved", "Draft approved."));
        })
        .catch(function () {
          say(t("docs-translation-approve-error", "The approval was refused."));
        });
    });
  }

  if (openButton) {
    openButton.addEventListener("click", function () {
      host.hidden = !host.hidden;
      if (!host.hidden && !host.childElementCount) buildPanel();
    });
  }
})();