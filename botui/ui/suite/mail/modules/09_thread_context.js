/* #3486/#3468 — conversation context: assistant, related records, follow-ups,
   and the sender's tracking controls. Server-rendered fragments arrive escaped;
   this module only supplies the selected ids and the editable intent. */
"use strict";

(function () {
  if (window.__mailContextBound) return;
  window.__mailContextBound = true;
  var ctxT = function (key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  };

  function postJson(url, payload, method) {
    return fetch(url, {
      method: method || "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: payload ? JSON.stringify(payload) : undefined,
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.text();
    });
  }

  function launcher(buttonElement) {
    return buttonElement.closest(".mail-assist-launcher, .mail-followup-launcher");
  }

  function threadOf(element) {
    return element ? element.getAttribute("data-thread-id") : "";
  }

  function selectedIds(launcherElement) {
    var ids = [];
    launcherElement
      .querySelectorAll(".mail-assist-scope:checked")
      .forEach(function (input) {
        ids.push(input.value);
      });
    return ids;
  }

  function setResult(target, html) {
    if (target) target.innerHTML = html;
  }

  function runAssist(button) {
    var container = launcher(button);
    var thread = threadOf(container);
    var result = document.getElementById("mail-assist-result-" + thread);
    if (!container || !thread) return;
    var intent = container.querySelector(".mail-assist-intent");
    var reference = container.querySelector(".mail-assist-reference");
    button.disabled = true;
    postJson("/api/email/thread/" + encodeURIComponent(thread) + "/assist", {
      mode: button.getAttribute("data-mode") || "ask",
      intent: intent ? intent.value : "",
      reference: reference ? reference.value : "",
      message_ids: selectedIds(container),
    })
      .then(function (html) {
        setResult(result, html);
      })
      .catch(function () {
        setResult(
          result,
          '<p class="mail-assist-error" role="alert">' +
            ctxT("mail-assist-failed", "The assistant could not answer. Try again.") +
            "</p>",
        );
      })
      .finally(function () {
        button.disabled = false;
      });
  }

  function collectedParticipants(container) {
    var seen = {};
    var list = [];
    function add(value) {
      var email = String(value || "").trim().toLowerCase();
      if (!email || email.indexOf("@") <= 0 || seen[email]) return;
      seen[email] = true;
      list.push(email);
    }
    if (container && container.getAttribute) {
      var raw = container.getAttribute("data-thread-participants") || "";
      if (raw) {
        try {
          var parsed = JSON.parse(raw);
          if (Array.isArray(parsed)) parsed.forEach(add);
        } catch (_) { /* ignore malformed attribute */ }
      }
    }
    var nodes = document.querySelectorAll
      ? document.querySelectorAll("#mail-content .thread-from, #mail-content .thread-sender, #mail-content .thread-message")
      : [];
    Array.prototype.forEach.call(nodes || [], function (node) {
      var text = (node && (node.textContent || (node.getAttribute && node.getAttribute("data-email")))) || "";
      var matches = String(text).match(/[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}/gi) || [];
      matches.forEach(add);
    });
    return list.slice(0, 50);
  }

  function runFollowUp(button) {
    var container = launcher(button);
    var thread = threadOf(container);
    var result = document.getElementById("mail-followup-result-" + thread);
    if (!container || !thread) return;
    button.disabled = true;
    var scope = document.querySelector('.mail-assist-launcher[data-thread-id="' + thread + '"]');
    postJson("/api/email/thread/" + encodeURIComponent(thread) + "/follow-up", {
      action: button.getAttribute("data-followup"),
      title: ctxT("mail-followup-default-title", "Follow-up from a conversation"),
      attachments: [],
      participants: collectedParticipants(container),
      note: scope ? selectedIds(scope).join(",") : "",
    })
      .then(function (html) {
        setResult(result, html);
      })
      .catch(function () {
        setResult(
          result,
          '<p class="mail-followup-error" role="alert">' +
            ctxT("mail-followup-failed", "The follow-up could not be prepared. Try again.") +
            "</p>",
        );
      })
      .finally(function () {
        button.disabled = false;
      });
  }

  function linkRecord(button, linked) {
    var panel = button.closest(".mail-thread-context");
    var thread = threadOf(panel);
    if (!panel || !thread) return;
    var url =
      "/api/email/thread/" +
      encodeURIComponent(thread) +
      (linked ? "/link" : "/unlink");
    postJson(url, {
      record_type: button.getAttribute("data-kind") || "contact",
      record_id: button.getAttribute("data-record-id") || "",
    })
      .then(function (html) {
        panel.innerHTML = html;
      })
      .catch(function () {
        if (window.showNotification) {
          window.showNotification(
            linked
              ? ctxT("mail-related-link-failed", "The record could not be linked.")
              : ctxT("mail-related-unlink-failed", "The record could not be unlinked."),
            "error",
          );
        }
      });
  }

  function searchRecords(input) {
    var panel = input.closest(".mail-thread-context");
    var thread = threadOf(panel);
    if (!panel || !thread) return;
    var active = panel.querySelector(".mail-context-tab.is-active");
    var kind = active ? active.getAttribute("data-kind") : "contact";
    var results = document.getElementById("mail-related-results-" + thread);
    fetch(
      "/api/ui/email/thread/" +
        encodeURIComponent(thread) +
        "/records?kind=" +
        encodeURIComponent(kind) +
        "&q=" +
        encodeURIComponent(input.value || ""),
      { credentials: "same-origin" },
    )
      .then(function (response) {
        return response.ok ? response.text() : "";
      })
      .then(function (html) {
        setResult(results, html);
      })
      .catch(function () {
        if (results) {
          results.textContent = ctxT("mail-related-search-failed", "Search unavailable.");
        }
      });
  }

  function useDraft(button) {
    var card = button.closest(".mail-assist-card");
    var bodyText = card ? card.querySelector(".mail-assist-body") : null;
    if (!bodyText) return;
    if (typeof window.openCompose !== "function") return;
    window.openCompose();
    var body = document.getElementById("compose-body");
    if (body) {
      body.textContent = bodyText.innerText || bodyText.textContent || "";
      body.focus();
    }
  }

  function revokeTracking(button) {
    var token = button.getAttribute("data-tracking-revoke");
    postJson("/api/email/tracking/revoke/" + encodeURIComponent(token), null)
      .then(function () {
        return fetch("/api/ui/email/tracking/" + encodeURIComponent(token), {
          credentials: "same-origin",
        });
      })
      .then(function (response) {
        return response.ok ? response.text() : "";
      })
      .then(function (html) {
        var detail = document.querySelector(".mail-tracking-detail");
        if (detail && html) detail.outerHTML = html;
      })
      .catch(function () {
        if (window.showNotification) {
          window.showNotification(
            ctxT("mail-tracking-revoke-failed", "Tracking could not be revoked."),
            "error",
          );
        }
      });
  }

  function deleteTracking(button) {
    var token = button.getAttribute("data-tracking-delete");
    fetch("/api/email/tracking/record/" + encodeURIComponent(token), {
      method: "DELETE",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        var content = document.getElementById("mail-content");
        if (content) {
          content.innerHTML =
            '<div class="empty-state" role="status"><h3 data-i18n="mail-tracking-deleted">' +
            ctxT("mail-tracking-deleted", "Tracking data deleted") +
            "</h3><p>" +
            ctxT("mail-tracking-deleted-desc", "This message no longer reports opens.") +
            "</p></div>";
        }
      })
      .catch(function () {
        if (window.showNotification) {
          window.showNotification(
            ctxT("mail-tracking-delete-failed", "Tracking data could not be deleted."),
            "error",
          );
        }
      });
  }

  function savePrefs(button) {
    var mute = document.getElementById("mail-tracking-mute");
    var start = document.getElementById("mail-tracking-quiet-start");
    var end = document.getElementById("mail-tracking-quiet-end");
    var status = document.getElementById("mail-tracking-prefs-status");
    var payload = {};
    if (mute && mute.checked) {
      payload.muted_until = new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString();
    }
    if (start && start.value !== "") payload.quiet_start = parseInt(start.value, 10);
    if (end && end.value !== "") payload.quiet_end = parseInt(end.value, 10);
    payload.quiet_offset_minutes = -new Date().getTimezoneOffset();
    postJson("/api/email/tracking/notifications", payload)
      .then(function () {
        if (status) status.textContent = ctxT("mail-tracking-prefs-saved", "Notification settings saved.");
      })
      .catch(function () {
        if (status) status.textContent = ctxT("mail-tracking-prefs-failed", "Notification settings were not saved.");
      });
  }


  function openFollowupDestination(button) {
    if (!button) return;
    var app = String(button.getAttribute("data-followup-app") || "").toLowerCase();
    var parsedAttachments = [];
    var parsedParticipants = [];
    try { parsedAttachments = JSON.parse(button.getAttribute("data-followup-attachments") || "[]"); } catch (_) { parsedAttachments = []; }
    try { parsedParticipants = JSON.parse(button.getAttribute("data-followup-participants") || "[]"); } catch (_) { parsedParticipants = []; }
    var payload = {
      app: app,
      action: button.getAttribute("data-followup-action") || app,
      actionId: button.getAttribute("data-followup-action-id") || "",
      fromMail: button.getAttribute("data-followup-thread") || "",
      title: button.getAttribute("data-followup-title") || ctxT("mail-followup-default-title", "Follow-up from a conversation"),
      start: button.getAttribute("data-followup-start") || "",
      attachments: Array.isArray(parsedAttachments) ? parsedAttachments : [],
      participants: Array.isArray(parsedParticipants) ? parsedParticipants : [],
      calendarId: button.getAttribute("data-followup-calendar") || ""
    };
    var card = button.closest(".mail-followup-card");
    var status = card ? card.querySelector(".mail-followup-status") : null;
    if (!app || !payload.fromMail) return;
    if (window.GBMailFollowup && typeof window.GBMailFollowup.open === "function") {
      window.GBMailFollowup.open(app, payload);
      if (status) {
        status.setAttribute("data-status", "opened");
        status.textContent = ctxT("mail-followup-opened", "Opened in {app} for review — not created yet.", { app: app });
      }
    } else if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink(app, {}, {});
    }
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var followOpen = target.closest("[data-mail-followup-open]");
    if (followOpen) {
      event.preventDefault();
      openFollowupDestination(followOpen);
      return;
    }
    var assist = target.closest(".mail-assist-launcher button[data-mode]");
    if (assist) {
      event.preventDefault();
      runAssist(assist);
      return;
    }
    var followUp = target.closest(".mail-followup-launcher button[data-followup]");
    if (followUp) {
      event.preventDefault();
      runFollowUp(followUp);
      return;
    }
    var tab = target.closest(".mail-context-tab");
    if (tab) {
      var panel = tab.closest(".mail-thread-context");
      if (panel) {
        panel.querySelectorAll(".mail-context-tab").forEach(function (node) {
          node.classList.remove("is-active");
        });
        tab.classList.add("is-active");
      }
      return;
    }
    var link = target.closest(".mail-context-link-btn");
    if (link) {
      event.preventDefault();
      linkRecord(link, true);
      return;
    }
    var unlink = target.closest(".mail-context-unlink");
    if (unlink) {
      event.preventDefault();
      linkRecord(unlink, false);
      return;
    }
    var use = target.closest(".mail-assist-use");
    if (use) {
      event.preventDefault();
      useDraft(use);
      return;
    }
    var revoke = target.closest("[data-tracking-revoke]");
    if (revoke) {
      event.preventDefault();
      revokeTracking(revoke);
      return;
    }
    var remove = target.closest("[data-tracking-delete]");
    if (remove) {
      event.preventDefault();
      deleteTracking(remove);
      return;
    }
    var prefs = target.closest("[data-tracking-prefs]");
    if (prefs) {
      event.preventDefault();
      savePrefs(prefs);
    }
  });

  document.addEventListener("input", function (event) {
    var input = event.target;
    if (input && input.classList && input.classList.contains("mail-context-query")) {
      clearTimeout(input.__mailSearchTimer);
      input.__mailSearchTimer = setTimeout(function () {
        searchRecords(input);
      }, 250);
    }
  });

  window.MailContext = {
    assist: runAssist,
    followUp: runFollowUp,
    search: searchRecords,
    link: linkRecord,
  };
})();
