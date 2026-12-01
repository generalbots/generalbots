"use strict";

/* Learned skills: agent-authored badge, review and accept (#3099).

   Sibling of settings-skills.js, loaded by it. The shared helpers (translations,
   requests, escaping, the loaded learned map) come from window.GBSettingsSkills,
   so this module adds the review surface and nothing else:

   - provenance(skill)      — the badge, the version and the originating run id.
   - reviewButton(skill)    — opens the review panel for one learned skill.
   - mount(list)            — delegated clicks and the gb:deep-link focus.

   The review shows the stored SKILL.md side by side with what the reviewer is
   about to store, as a line-level diff (the same LCS shape the backend's
   `botsources::skills_learning::diff` produces), and then Accept, Disable or
   Delete. Accept goes through POST /api/sources/skills/proposals/accept, the
   only write path that keeps the agent-authored markers and fails on a version
   that does not follow the stored one or a procedure under three steps. */

(function (ns) {
  var shared = ns.shared;
  if (!shared) return;
  var t = shared.t;
  var state = shared.state;
  var base = shared.base;
  /// The diff engine is a sibling module, loaded before the first panel renders.
  /// It is read at call time: the module arrives after this one, so a cached
  /// reference would still be the empty placeholder.
  function diff() {
    return ns.diff || {};
  }

  /* ——— row extras ——————————————————————————————————————————————— */

  /// The agent-authored badge plus the run the skill came from. Both are
  /// user-visible provenance: a reader must see that the agent wrote this.
  function provenance(skill) {
    if (!skill.agent_authored) return "";
    return (
      '<span class="settings-mcp-badge is-accent">' +
      shared.escapeHtml(t("settings-skill-agent-authored", "Authored by agent")) +
      "</span>" +
      '<span class="connection-status settings-skill-run">' +
      shared.escapeHtml(
        t("settings-skill-run", "Learned from run { $run }", { run: skill.run_id || "—" })
      ) +
      "</span>"
    );
  }

  function reviewButton(skill) {
    if (!skill.agent_authored || !skill.markdown) return "";
    return (
      '<button class="btn-secondary btn-sm settings-skill-review" data-skill="' +
      shared.escapeHtml(skill.id) +
      '">' +
      shared.escapeHtml(t("settings-skill-review", "Review")) +
      "</button>"
    );
  }

  /* ——— review panel ————————————————————————————————————————————— */

  function panelMarkup(skill) {
    var stored = skill.markdown || "";
    var lines = diff().of(stored, stored);
    return (
      '<section class="settings-skill-review" id="settings-skill-review-' +
      shared.escapeHtml(skill.id) +
      '" role="region" aria-label="' +
      shared.escapeHtml(t("settings-skill-review-title", "Review learned skill")) +
      '">' +
      '<div class="settings-skill-review-head">' +
      "<h3>" +
      shared.escapeHtml(skill.name) +
      "</h3>" +
      shared.badge(t("settings-skill-agent-authored", "Authored by agent"), "accent") +
      '<span class="connection-status">' +
      shared.escapeHtml(
        t("settings-skill-version", "Version { $version }", { version: skill.version || 1 })
      ) +
      "</span>" +
      '<span class="connection-status">' +
      shared.escapeHtml(
        t("settings-skill-run", "Learned from run { $run }", { run: skill.run_id || "—" })
      ) +
      "</span>" +
      '<button class="btn-secondary btn-sm settings-skill-close" data-skill="' +
      shared.escapeHtml(skill.id) +
      '">' +
      shared.escapeHtml(t("settings-skill-close", "Close")) +
      "</button>" +
      "</div>" +
      '<pre class="settings-skill-diff" data-diff="' +
      cssEscape(skill.id) +
      '" tabindex="0">' +
      diff().markup(lines) +
      "</pre>" +
      '<p class="settings-skill-diff-summary">' +
      shared.escapeHtml(diff().summary(lines)) +
      "</p>" +
      '<textarea class="settings-skill-draft" data-draft="' +
      cssEscape(skill.id) +
      '" rows="12" spellcheck="false" aria-label="' +
      shared.escapeHtml(t("settings-skill-draft", "Learned skill document")) +
      '">' +
      shared.escapeHtml(stored) +
      "</textarea>" +
      '<div class="settings-skill-review-actions">' +
      '<button class="btn-primary btn-sm settings-skill-accept" data-skill="' +
      shared.escapeHtml(skill.id) +
      '">' +
      shared.escapeHtml(t("settings-skill-accept", "Accept changes")) +
      "</button>" +
      '<button class="btn-secondary btn-sm settings-skill-toggle" data-skill="' +
      shared.escapeHtml(skill.id) +
      '" data-enabled="' +
      (skill.enabled ? "true" : "false") +
      '">' +
      shared.escapeHtml(
        skill.enabled
          ? t("settings-skill-disable", "Disable")
          : t("settings-skill-enable", "Enable")
      ) +
      "</button>" +
      '<button class="btn-secondary btn-sm settings-skill-remove" data-skill="' +
      shared.escapeHtml(skill.id) +
      '">' +
      shared.escapeHtml(t("settings-skill-delete", "Delete")) +
      "</button>" +
      "</div></section>"
    );
  }

  function open(id) {
    var stored = state.learned[id];
    var list = document.getElementById("settings-skills-list");
    if (!stored || !list) return;
    // The panel renders the diff, so it waits for the engine: it is loaded on
    // mount and re-opens the waiting panel when it arrives.
    if (!ns.diff) {
      state.openId = id;
      loadDiffModule();
      return;
    }
    close();
    state.openId = id;
    var skill = {
      id: id,
      name: String(stored.name || id),
      description: String(stored.description || ""),
      version: Number(stored.version || 1),
      enabled: stored.enabled !== false,
      run_id: String(stored.learned_from || ""),
      markdown: String(stored.markdown || ""),
    };
    list.insertAdjacentHTML("afterbegin", panelMarkup(skill));
    var draft = list.querySelector('[data-draft="' + cssEscape(id) + '"]');
    if (!draft) return;
    draft.addEventListener("input", function () {
      var view = list.querySelector('[data-diff="' + cssEscape(id) + '"]');
      var summary = view ? view.parentNode.querySelector(".settings-skill-diff-summary") : null;
      var lines = diff().of(skill.markdown, draft.value);
      if (view) view.innerHTML = diff().markup(lines);
      if (summary) summary.textContent = diff().summary(lines);
    });
    draft.focus();
  }

  function close() {
    state.openId = "";
    var panels = document.querySelectorAll(".settings-skill-review");
    Array.prototype.forEach.call(panels, function (panel) {
      if (panel.parentNode) panel.parentNode.removeChild(panel);
    });
  }

  /* ——— diff ——————————————————————————————————————————————————— */

  function cssEscape(value) {
    return String(value).replace(/"/g, '\\"');
  }

  /* ——— accept ————————————————————————————————————————————————— */

  /// Numbered instruction lines in the document: the procedure length the
  /// accept endpoint enforces (three steps or more).
  function countSteps(markdown) {
    var count = 0;
    String(markdown)
      .split("\n")
      .forEach(function (line) {
        if (/^\s*\d+\.\s+\S/.test(line)) count += 1;
      });
    return count;
  }

  function editedSteps(oldText, newText) {
    var steps = [];
    diff().of(oldText, newText).forEach(function (line) {
      if (line.kind !== "removed") return;
      var match = line.text.match(/^\s*(\d+)\.\s+\S/);
      if (match) {
        var order = Number(match[1]);
        if (steps.indexOf(order) === -1) steps.push(order);
      }
    });
    return steps;
  }

  function bumpVersion(markdown, version) {
    if (/^\s*version:/.test(markdown)) {
      return markdown.replace(/^(\s*version:\s*).*$/m, "$1" + version);
    }
    return markdown;
  }

  /// Stores the reviewed document as the next version. The endpoint refuses a
  /// document that lost the agent-authored markers, a version that does not
  /// follow the stored one, or a procedure under three steps — the card reports
  /// exactly that message, so nothing is silently overwritten.
  function accept(id) {
    var stored = state.learned[id];
    if (!stored) return;
    var host = document.getElementById("settings-skills-list");
    var draft = host
      ? host.querySelector('[data-draft="' + cssEscape(id) + '"]')
      : null;
    // The reviewer's draft is what gets stored; without one the stored
    // document is re-accepted unchanged.
    var reviewed =
      draft && String(draft.value).trim()
        ? String(draft.value)
        : String(stored.markdown || "");
    var previous = Number(stored.version || 1);
    var version = previous + 1;
    var markdown = bumpVersion(reviewed, version);
    var changed = editedSteps(String(stored.markdown || ""), markdown);
    var lines = diff().of(String(stored.markdown || ""), markdown);
    var proposal = {
      skill_id: id,
      name: String(stored.name || id),
      description: String(stored.description || ""),
      version: version,
      previous_version: previous,
      author: String(stored.author || "agent"),
      run_id: String(stored.learned_from || ""),
      task: String(stored.description || ""),
      tools: [],
      examples: [],
      edited_steps: changed,
      step_count: countSteps(markdown),
      markdown: markdown,
      diff: {
        added: diff().count(lines, "added"),
        removed: diff().count(lines, "removed"),
        edited_steps: changed,
        lines: lines,
      },
    };
    shared.request(base + "/proposals/accept?bot_id=" + encodeURIComponent(shared.botId()), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ bot_id: shared.botId(), proposal: proposal }),
    })
      .then(function (payload) {
        close();
        return ns.load().then(function () {
          shared.status(
            t("settings-skill-accepted", "Accepted { $name } as version { $version }", {
              name: String((payload.skill && payload.skill.name) || id),
              version: version,
            })
          );
        });
      })
      .catch(function (error) {
        shared.status(
          t("settings-skill-accept-failed", "Could not accept the review: { $error }", {
            error: error.message,
          }),
          true
        );
      });
  }

  /* ——— mount: clicks and deep links ————————————————————————————— */

  /// Scoped styles for the review surface, injected once. Every value comes
  /// from the `--id-*` identity tokens: no ad-hoc color, radius or shadow.
  function injectStyles() {
    if (document.getElementById("settings-skills-learned-styles")) return;
    var style = document.createElement("style");
    style.id = "settings-skills-learned-styles";
    style.textContent =
      ".settings-skill-review{border:var(--id-stroke) solid var(--id-line);"
      + "border-radius:var(--id-radius-panel);background:var(--id-surface);"
      + "padding:var(--id-space-4);margin-bottom:var(--id-space-3);}"
      + ".settings-skill-review-head{display:flex;align-items:center;gap:var(--id-space-2);"
      + "flex-wrap:wrap;margin-bottom:var(--id-space-3);}"
      + ".settings-skill-review-head h3{margin:0;font-size:var(--id-text-lg);color:var(--id-ink);}"
      + ".settings-skill-review-head .settings-skill-close{margin-left:auto;}"
      + ".settings-skill-diff{margin:0;padding:var(--id-space-2) var(--id-space-3);"
      + "max-height:220px;overflow:auto;background:var(--id-fill);"
      + "border:var(--id-stroke) solid var(--id-line);border-radius:var(--id-radius-sm);"
      + "font-family:var(--id-font-mono);font-size:var(--id-text-xs);line-height:1.6;"
      + "white-space:pre-wrap;word-break:break-word;}"
      + ".settings-skill-diff-line{display:block;}"
      + ".settings-skill-diff-line.is-added{color:var(--id-success-text);"
      + "background:var(--id-success-soft);}"
      + ".settings-skill-diff-line.is-removed{color:var(--id-danger-text);"
      + "background:var(--id-danger-soft);}"
      + ".settings-skill-diff-line.is-context{color:var(--id-muted);}"
      + ".settings-skill-diff-summary{margin:var(--id-space-2) 0;"
      + "font-size:var(--id-text-sm);color:var(--id-muted);}"
      + ".settings-skill-draft{width:100%;box-sizing:border-box;"
      + "padding:var(--id-space-2) var(--id-space-3);border:var(--id-stroke) solid var(--id-line);"
      + "border-radius:var(--id-radius-sm);background:var(--id-surface);color:var(--id-text);"
      + "font-family:var(--id-font-mono);font-size:var(--id-text-xs);line-height:1.6;resize:vertical;}"
      + ".settings-skill-draft:focus{box-shadow:var(--id-focus);outline:none;}"
      + ".settings-skill-review-actions{display:flex;gap:var(--id-space-2);flex-wrap:wrap;}"
      + ".settings-skill-run{display:block;}"
      + ".settings-mcp-badge.is-accent{display:inline-block;padding:2px var(--id-space-2);"
      + "border-radius:var(--id-radius-pill);font-size:var(--id-text-xs);"
      + "background:var(--id-accent-soft);color:var(--id-accent-text);}";
    document.head.appendChild(style);
  }

  /// The app partial is fetched with the deep-link query string, so a focused
  /// skill also arrives through `window.location.search`.
  function focusFromUrl(skills) {
    if (!skills || state.webFocusDone) return;
    var focused = "";
    try {
      focused = new URLSearchParams(window.location.search).get("skill_id") || "";
    } catch (error) {
      focused = "";
    }
    if (!focused) return;
    state.webFocusDone = true;
    focus(focused, skills);
  }

  /// Focuses one skill: the row is outlined with the focus token and a learned
  /// skill opens its review panel, so the reviewer lands on the diff.
  function focus(id, skills) {
    var selector = '[data-skill-row="' + cssEscape(id) + '"]';
    var row = document.querySelector(selector);
    if (row) {
      row.style.boxShadow = "var(--id-focus)";
      if (row.scrollIntoView) row.scrollIntoView({ block: "nearest" });
    }
    var learned = (skills || []).filter(function (skill) {
      return skill.id === id && skill.agent_authored;
    })[0];
    if (learned) {
      open(id);
    }
  }

  function cssEscape(value) {
    return String(value).replace(/"/g, '\\"');
  }

  /// Loads the diff sibling once. A panel opened before it arrives renders the
  /// stored document unchanged; the input handler recomputes on the first edit.
  function loadDiffModule() {
    if (ns.diff || window.__GB_SETTINGS_SKILLS_DIFF_LOADING__) return;
    window.__GB_SETTINGS_SKILLS_DIFF_LOADING__ = true;
    var script = document.createElement("script");
    script.src = "/suite/settings/settings-skills-diff.js";
    script.onload = function () {
      window.__GB_SETTINGS_SKILLS_DIFF_LOADING__ = false;
      // A panel that was waiting for the engine renders now.
      if (state.openId) open(state.openId);
    };
    script.onerror = function () {
      window.__GB_SETTINGS_SKILLS_DIFF_LOADING__ = false;
      console.error("settings-skills-learned: diff module unavailable");
    };
    document.head.appendChild(script);
  }

  function mount(list) {
    injectStyles();
    loadDiffModule();
    if (list.dataset.learnedBound === "1") return;
    list.dataset.learnedBound = "1";
    list.addEventListener("click", function (event) {
      var target = event.target;
      // The review trigger is the row button; the review panel itself carries
      // the same class, so a click inside the panel must not re-open it (that
      // would discard the draft and swallow Accept, Disable and Delete).
      var review = target.closest("button.settings-skill-review");
      if (review) {
        open(review.getAttribute("data-skill"));
        return;
      }
      var closeButton = target.closest(".settings-skill-close");
      if (closeButton) {
        close();
        return;
      }
      var acceptButton = target.closest(".settings-skill-accept");
      if (acceptButton) {
        accept(acceptButton.getAttribute("data-skill"));
      }
    });
    // A deep link may focus one skill: app://settings?section=integrations&skill_id=…
    document.addEventListener("gb:deep-link", function (event) {
      var detail = (event && event.detail) || {};
      if (detail.appId !== "settings") return;
      var focused = detail.params && detail.params.skill_id;
      if (!focused) return;
      if (!state.learned[focused]) {
        ns.load();
        return;
      }
      open(focused);
    });
  }

  ns.learned = {
    provenance: provenance,
    reviewButton: reviewButton,
    mount: mount,
    focusFromUrl: focusFromUrl,
    focus: focus,
    open: open,
    close: close,
  };
})((window.GBSettingsSkills = window.GBSettingsSkills || {}));