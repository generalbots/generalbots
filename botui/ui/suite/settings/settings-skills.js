"use strict";


(function (ns) {
  var BASE = "/api/sources/skills";
  var LEARNED = BASE + "/learned";

  var state = { learned: {}, openId: "" };

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : String(fallback);
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function headers(extra) {
    var base = {};
    var live = token();
    if (live) base.Authorization = "Bearer " + live;
    if (extra) {
      Object.keys(extra).forEach(function (key) {
        base[key] = extra[key];
      });
    }
    return base;
  }

  function botId() {
    return window.__INITIAL_BOT_NAME__ || "default";
  }

  var ENTITIES = [
    ["&", "&" + "amp;"],
    ["<", "&" + "lt;"],
    [">", "&" + "gt;"],
    ['"', "&" + "quot;"],
    ["'", "&" + "#39;"],
  ];

  function escapeHtml(value) {
    var text = String(value == null ? "" : value);
    ENTITIES.forEach(function (pair) {
      text = text.split(pair[0]).join(pair[1]);
    });
    return text;
  }

  function status(message, isError) {
    var node = document.getElementById("settings-skills-status");
    if (!node) return;
    node.textContent = message;
    node.className = "settings-mcp-status" + (isError ? " is-error" : "");
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.setAttribute("aria-atomic", "true");
  }

  function request(url, options) {
    var settings = options || {};
    return fetch(url, {
      method: settings.method || "GET",
      headers: headers(settings.headers),
      body: settings.body,
    }).then(function (response) {
      return response.json().then(function (payload) {
        if (!response.ok || (payload && payload.ok === false)) {
          throw new Error((payload && payload.error) || "HTTP " + response.status);
        }
        return payload;
      });
    });
  }

  function badge(label, tone) {
    return '<span class="settings-mcp-badge is-' + tone + '">' + escapeHtml(label) + "</span>";
  }

  function embeddedEdition() {
    var edition = window.GBNavRegistry ? window.GBNavRegistry.edition() : "cloud";
    return edition === "os";
  }


  var load = function load() {
    var list = document.getElementById("settings-skills-list");
    if (!list) return Promise.resolve();
    list.setAttribute("aria-busy", "true");
    var bot = botId();
    return Promise.all([
      request(BASE + "?bot_id=" + encodeURIComponent(bot), {
        headers: { Accept: "application/json" },
      }),
      request(LEARNED + "?bot_id=" + encodeURIComponent(bot), {
        headers: { Accept: "application/json" },
      }).catch(function () {
        return { skills: [] };
      }),
    ])
      .then(function (answers) {
        var installed = (answers[0] && answers[0].skills) || [];
        var learned = (answers[1] && answers[1].skills) || [];
        var byId = {};
        learned.forEach(function (skill) {
          byId[String(skill.id)] = skill;
        });
        state.learned = byId;
        var rows = installed.map(function (skill) {
          var provenance = byId[String(skill.id)];
          return {
            id: String(skill.id || ""),
            name: String(skill.name || skill.id || ""),
            description: String(skill.description || ""),
            version: provenance ? provenance.version : skill.version,
            enabled: skill.enabled !== false,
            hash: String(skill.hash || ""),
            agent_authored: skill.agent_authored === true || !!provenance,
            run_id: provenance ? String(provenance.learned_from || "") : "",
            markdown: provenance ? String(provenance.markdown || "") : "",
          };
        });
        lastRows = rows;
        render(rows, learned.length);
        return rows;
      })
      .catch(function (error) {
        list.setAttribute("aria-busy", "false");
        list.innerHTML =
          '<div class="empty-state"><p>' +
          escapeHtml(t("settings-skills-unavailable", "Skills unavailable")) +
          "</p><p>" +
          escapeHtml(t("settings-skills-unavailable-hint", "The sources service did not respond.")) +
          "</p></div>";
        status(
          t("settings-skills-load-failed", "Could not load skills: { $error }", {
            error: error.message,
          }),
          true
        );
      });
  };


  function render(skills, learnedCount) {
    var list = document.getElementById("settings-skills-list");
    if (!list) return;
    list.setAttribute("aria-busy", "false");
    var panel = state.openId
      ? document.getElementById("settings-skill-review-" + state.openId)
      : null;
    if (panel && panel.parentNode) panel.parentNode.removeChild(panel);
    if (!skills || !skills.length) {
      list.innerHTML =
        '<div class="empty-state"><p>' +
        escapeHtml(t("settings-skills-empty", "No skills installed")) +
        "</p><p>" +
        escapeHtml(
          t(
            "settings-skills-empty-hint",
            "Paste a SKILL.md package above to teach this bot a reusable procedure."
          )
        ) +
        "</p></div>";
    } else {
      list.innerHTML = skills.map(row).join("");
    }
    if (ns.learned && typeof ns.learned.mount === "function") {
      ns.learned.mount(list);
    }
    if (!embeddedEdition()) {
      list
        .querySelectorAll(".settings-skill-toggle, .settings-skill-remove")
        .forEach(function (node) {
          node.remove();
        });
    }
    status(
      t("settings-skills-count", "{ $installed } skills installed, { $learned } learned from runs", {
        installed: skills ? skills.length : 0,
        learned: learnedCount || 0,
      })
    );
    if (panel) {
      list.insertBefore(panel, list.firstChild);
    } else {
      state.openId = "";
    }
    if (ns.learned && typeof ns.learned.focusFromUrl === "function") {
      ns.learned.focusFromUrl(skills);
    }
  }

  function row(skill) {
    var provenance =
      ns.learned && typeof ns.learned.provenance === "function"
        ? ns.learned.provenance(skill)
        : "";
    return (
      '<div class="settings-mcp-row" data-skill-row="' +
      escapeHtml(skill.id) +
      '">' +
      '<div class="connection-info">' +
      '<span class="connection-name">' +
      escapeHtml(skill.name) +
      ' <span class="connection-status">v' +
      escapeHtml(skill.version || "?") +
      " · " +
      escapeHtml((skill.hash || "").slice(0, 10)) +
      "</span></span>" +
      provenance +
      '<span class="connection-status settings-mcp-desc">' +
      escapeHtml(skill.description) +
      "</span></div>" +
      '<div class="settings-mcp-actions">' +
      badge(
        skill.enabled
          ? t("settings-skill-enabled", "Enabled")
          : t("settings-skill-disabled", "Disabled"),
        skill.enabled ? "healthy" : "error"
      ) +
      '<button class="btn-secondary btn-sm settings-skill-toggle" data-skill="' +
      escapeHtml(skill.id) +
      '" data-enabled="' +
      (skill.enabled ? "true" : "false") +
      '">' +
      escapeHtml(
        skill.enabled ? t("settings-skill-disable", "Disable") : t("settings-skill-enable", "Enable")
      ) +
      "</button>" +
      (ns.learned && typeof ns.learned.reviewButton === "function"
        ? ns.learned.reviewButton(skill)
        : "") +
      '<button class="btn-secondary btn-sm settings-skill-remove" data-skill="' +
      escapeHtml(skill.id) +
      '">' +
      escapeHtml(t("settings-skill-remove", "Remove")) +
      "</button>" +
      "</div></div>"
    );
  }


  function toggleSkill(id, enabled) {
    return request(
      BASE +
        "/" +
        encodeURIComponent(id) +
        (enabled ? "/disable" : "/enable") +
        "?bot_id=" +
        encodeURIComponent(botId()),
      { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }
    )
      .then(load)
      .catch(function (error) {
        status(
          t("settings-skill-update-failed", "Skill update failed: { $error }", {
            error: error.message,
          }),
          true
        );
      });
  }

  function removeSkill(id) {
    var doRemove = function () {
      request(BASE + "/" + encodeURIComponent(id) + "?bot_id=" + encodeURIComponent(botId()), {
        method: "DELETE",
      })
        .then(function () {
          if (ns.learned && typeof ns.learned.close === "function") {
            ns.learned.close();
          }
          return load();
        })
        .then(function () {
          status(t("settings-skill-removed", "Skill { $name } removed", { name: id }));
        })
        .catch(function (error) {
          status(
            t("settings-skill-remove-failed", "Skill removal failed: { $error }", {
              error: error.message,
            }),
            true
          );
        });
    };
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(
        t("settings-skill-remove-confirm", "Delete skill { $name }? This cannot be undone.", {
          name: id,
        }),
        t("settings-skill-confirm-title", "Confirm"),
        doRemove
      );
    } else {
      doRemove();
    }
  }

  function importSkill() {
    var input = document.getElementById("settings-skills-input");
    if (!input) return;
    var content = String(input.value || "").trim();
    if (!content) {
      status(t("settings-skills-paste-first", "Paste a SKILL.md document first"), true);
      return;
    }
    status(t("settings-skills-importing", "Importing…"));
    request(BASE + "?bot_id=" + encodeURIComponent(botId()), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ content: content }),
    })
      .then(function (payload) {
        input.value = "";
        status(
          t("settings-skills-imported", "Imported { $name }", {
            name: String((payload.skill && payload.skill.name) || "skill"),
          })
        );
        return load();
      })
      .catch(function (error) {
        status(
          t("settings-skills-import-failed", "Import failed: { $error }", {
            error: error.message,
          }),
          true
        );
      });
  }


  function bind() {
    var list = document.getElementById("settings-skills-list");
    var button = document.getElementById("settings-skills-import");
    if (button && button.dataset.bound !== "1") {
      button.dataset.bound = "1";
      button.addEventListener("click", importSkill);
    }
    if (!list || list.dataset.bound === "1") return;
    list.dataset.bound = "1";
    list.addEventListener("click", function (event) {
      var toggle = event.target.closest(".settings-skill-toggle");
      if (toggle) {
        var id = toggle.getAttribute("data-skill");
        var enabled = toggle.getAttribute("data-enabled") === "true";
        toggle.disabled = true;
        toggleSkill(id, enabled);
        return;
      }
      var remove = event.target.closest(".settings-skill-remove");
      if (remove) {
        removeSkill(remove.getAttribute("data-skill"));
      }
    });
    document.addEventListener("gb:deep-link", function (event) {
      var detail = (event && event.detail) || {};
      if (detail.appId !== "settings") return;
      var focused = detail.params && detail.params.skill_id;
      if (!focused) return;
      if (ns.learned && typeof ns.learned.focus === "function") {
        ns.learned.focus(focused, lastRows);
      }
    });
  }

  var lastRows = [];

  function loadLearnedModule() {
    if (ns.learned || window.__GB_SETTINGS_SKILLS_LEARNED_LOADING__) return;
    window.__GB_SETTINGS_SKILLS_LEARNED_LOADING__ = true;
    var script = document.createElement("script");
    script.src = "/suite/settings/settings-skills-learned.js";
    script.onload = function () {
      window.__GB_SETTINGS_SKILLS_LEARNED_LOADING__ = false;
      load();
    };
    script.onerror = function () {
      window.__GB_SETTINGS_SKILLS_LEARNED_LOADING__ = false;
      console.error("settings-skills: learned module unavailable");
    };
    document.head.appendChild(script);
  }

  function init() {
    var list = document.getElementById("settings-skills-list");
    if (!list) return;
    bind();
    load();
    loadLearnedModule();
  }

  document.addEventListener("DOMContentLoaded", init);
  if (document.readyState !== "loading") init();

  ns.state = state;
  ns.load = load;
  ns.init = init;
  ns.shared = {
    t: t,
    status: status,
    request: request,
    escapeHtml: escapeHtml,
    badge: badge,
    botId: botId,
    embeddedEdition: embeddedEdition,
    base: BASE,
    state: state,
  };
})((window.GBSettingsSkills = window.GBSettingsSkills || {}));