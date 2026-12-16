/* #3485 — reviewable tone edits. One module owns the request, the before/after
   card and the Apply / Discard / Undo path. The draft is never changed in the
   background: a rewrite is shown first and only the sender's Apply writes it. */
"use strict";

(function () {
  if (window.__mailToneBound) return;
  window.__mailToneBound = true;
  var toneT = function (key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  };

  var state = {
    pending: null,
    snapshot: "",
    savedRange: null,
    undo: null,
    busy: false,
    confirmSensitive: false,
  };

  function capabilityReport() {
    return fetch("/api/email/compose/capabilities", { credentials: "same-origin" })
      .then(function (response) {
        return response.ok ? response.json() : null;
      })
      .then(function (payload) {
        var data = payload && payload.data ? payload.data : payload;
        applyCapabilities(data || {});
      })
      .catch(function () {
        applyCapabilities({ tone_edits: false, tracking: false, notifications: false });
      });
  }

  // The disclosure and the notification are only meaningful after the sender
  // opted in to tracking for this message. They stay disabled while the
  // tracking checkbox is off, even when the account permits both.
  function syncTrackingFollowers(tracking, disclosure, notify) {
    var optedIn = !!(tracking && tracking.checked);
    if (disclosure) {
      disclosure.disabled = !optedIn || disclosure.dataset.capability === "0";
      if (!optedIn) disclosure.checked = false;
    }
    if (notify) {
      notify.disabled = !optedIn || notify.dataset.capability === "0";
      if (!optedIn) notify.checked = false;
    }
  }

  function applyCapabilities(capabilities) {
    var bar = document.getElementById("compose-tone-bar");
    if (bar) bar.hidden = !capabilities.tone_edits;
    var tracking = document.getElementById("compose-track-opens");
    var disclosure = document.getElementById("compose-tracking-disclosure");
    var notify = document.getElementById("compose-notify-opens");
    if (tracking) {
      tracking.disabled = !capabilities.tracking;
      tracking.dataset.capability = capabilities.tracking ? "1" : "0";
      if (!capabilities.tracking) tracking.checked = false;
    }
    if (disclosure) {
      disclosure.disabled = !capabilities.tracking;
      disclosure.dataset.capability = capabilities.tracking ? "1" : "0";
    }
    if (notify) {
      var canNotify = !!(capabilities.notifications && capabilities.tracking);
      notify.dataset.capability = canNotify ? "1" : "0";
    }
    syncTrackingFollowers(tracking, disclosure, notify);
  }

  function selectionInsideCompose() {
    var body = document.getElementById("compose-body");
    var selection = window.getSelection();
    if (!body || !selection || !selection.rangeCount || selection.isCollapsed) return null;
    var range = selection.getRangeAt(0);
    if (!body.contains(range.commonAncestorContainer)) return null;
    return range;
  }

  function rangeHtml(range) {
    var container = document.createElement("div");
    container.appendChild(range.cloneContents());
    return container.innerHTML;
  }

  function openModal() {
    var modal = document.getElementById("tone-review-modal");
    if (modal && modal.showModal) modal.showModal();
  }

  function closeModal() {
    var modal = document.getElementById("tone-review-modal");
    if (modal && modal.close) modal.close();
  }

  function notice(message) {
    var region = document.getElementById("tone-review-notice");
    if (region) region.textContent = message || "";
  }

  function setBusy(busy) {
    state.busy = busy;
    var apply = document.getElementById("tone-review-apply");
    if (apply) apply.disabled = busy;
  }

  function requestRewrite(confirmSensitive) {
    var body = document.getElementById("compose-body");
    var tone = document.getElementById("compose-tone");
    if (!body) return;
    var range = state.savedRange || selectionInsideCompose();
    var draft = range ? rangeHtml(range) : body.innerHTML;
    var payload = {
      draft: draft,
      tone: tone ? tone.value : "neutral",
      scope: range ? "selection" : "newest",
      confirm_sensitive: !!confirmSensitive,
    };
    state.pending = {
      before: draft,
      snapshot: body.innerHTML,
      scope: payload.scope,
      range: range,
    };
    setBusy(true);
    notice(toneT("mail-tone-working", "Preparing the comparison…"));
    fetch("/api/email/refine-draft", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    })
      .then(function (response) {
        if (response.status === 422) return { sensitive: true };
        if (response.status === 403) return { disabled: true };
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (result) {
        if (result && result.sensitive) {
          var confirm = document.getElementById("tone-review-confirm");
          if (confirm) confirm.hidden = false;
          var continueButton = document.getElementById("tone-confirm-sensitive-btn");
          if (continueButton) continueButton.hidden = false;
          notice(
            toneT(
              "mail-tone-sensitive",
              "This draft may contain sensitive material. Confirm before it is sent to the AI provider.",
            ),
          );
          openModal();
          return;
        }
        if (result && result.disabled) {
          notice(toneT("mail-tone-disabled", "Tone edits are switched off for this organisation."));
          openModal();
          return;
        }
        render(result && result.data ? result.data : result);
      })
      .catch(function () {
        notice(
          toneT(
            "mail-tone-offline",
            "The rewrite could not be prepared. Your draft is unchanged; try again.",
          ),
        );
        openModal();
      })
      .finally(function () {
        setBusy(false);
      });
  }

  function render(result) {
    if (!result || !result.after) {
      notice(toneT("mail-tone-empty", "There was nothing to rewrite."));
      openModal();
      return;
    }
    state.confirmSensitive = !!result.sensitive;
    if (state.pending) {
      state.pending.after = result.after;
      state.pending.version = result.draft_version;
    }
    var before = document.getElementById("tone-review-before");
    var after = document.getElementById("tone-review-after");
    var protectedRegion = document.getElementById("tone-review-protected");
    var source = document.getElementById("tone-review-source");
    if (before) before.innerHTML = diffHtml(result.diff, "before");
    if (after) after.innerHTML = diffHtml(result.diff, "after");
    if (protectedRegion) {
      var parts = (result.protected || []).map(function (row) {
        return row.kind + " ×" + row.count;
      });
      protectedRegion.textContent = parts.length
        ? toneT("mail-tone-protected-list", "Kept unchanged: ") + " " + parts.join(", ")
        : toneT("mail-tone-protected-none", "Nothing needed protection in this draft.");
    }
    if (source) {
      source.textContent = result.used_ai
        ? toneT("mail-tone-source-ai", "Written by the AI assistant — review before applying.")
        : toneT("mail-tone-source-offline", "Built from your text without an AI provider.");
    }
    if (result.unchanged) {
      notice(toneT("mail-tone-unchanged", "The rewrite is identical to the draft."));
    } else {
      notice("");
    }
    openModal();
  }

  // The diff comes from the server as plain words; textContent protects the
  // review card from a model that emits markup.
  function diffHtml(ops, side) {
    if (!Array.isArray(ops)) return "";
    return ops
      .filter(function (op) {
        if (side === "before") return op.kind !== "insert";
        return op.kind !== "delete";
      })
      .map(function (op) {
        var tag = "span";
        if (op.kind === "insert" && side === "after") tag = "ins";
        if (op.kind === "delete" && side === "before") tag = "del";
        return "<" + tag + ">" + escapeHtml(op.text) + "</" + tag + ">";
      })
      .join("");
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function apply() {
    if (!state.pending || state.busy) return;
    var body = document.getElementById("compose-body");
    if (!body) return;
    if (body.innerHTML !== state.pending.snapshot) {
      // The composer moved on while the model ran: keep the newer text and ask
      // for a fresh comparison instead of overwriting it.
      notice(
        toneT(
          "mail-tone-changed",
          "Your draft changed while the rewrite was prepared. The newer text is kept — run the comparison again.",
        ),
      );
      var again = document.createElement("button");
      again.type = "button";
      again.className = "btn-secondary";
      again.textContent = toneT("mail-tone-compare-again", "Compare again");
      again.addEventListener("click", function () {
        state.pending = null;
        state.savedRange = null;
        requestRewrite(state.confirmSensitive);
        again.remove();
      });
      var region = document.getElementById("tone-review-notice");
      if (region) region.appendChild(again);
      return;
    }
    var safe = window.GBMailSanitize && window.GBMailSanitize.html
      ? window.GBMailSanitize.html(state.pending.after)
      : escapeHtml(state.pending.after);
    state.undo = body.innerHTML;
    if (state.pending.scope === "selection" && state.pending.range) {
      try {
        var fragment = document.createRange().createContextualFragment(safe);
        state.pending.range.deleteContents();
        state.pending.range.insertNode(fragment);
      } catch (error) {
        console.debug("[mail] selection replace failed, applying to the body", error);
        body.innerHTML = safe;
      }
    } else {
      body.innerHTML = safe;
    }
    var undoButton = document.getElementById("tone-review-undo");
    if (undoButton) undoButton.disabled = false;
    closeModal();
    if (typeof mailStatus === "function") {
      mailStatus(toneT("mail-tone-applied", "Rewrite applied. You can still undo it."), "success");
    }
  }

  function undo() {
    var body = document.getElementById("compose-body");
    if (!body || state.undo === null) return;
    body.innerHTML = state.undo;
    state.undo = null;
    var undoButton = document.getElementById("tone-review-undo");
    if (undoButton) undoButton.disabled = true;
    notice(toneT("mail-tone-undone", "The previous text was restored."));
  }

  function discard() {
    closeModal();
    if (typeof mailStatus === "function") {
      mailStatus(toneT("mail-tone-discarded", "Rewrite discarded. The draft is unchanged."));
    }
  }

  function review() {
    if (state.busy) return;
    state.confirmSensitive = false;
    var confirm = document.getElementById("tone-review-confirm");
    var confirmInput = document.getElementById("tone-review-confirm-input");
    if (confirm) confirm.hidden = true;
    if (confirmInput) confirmInput.checked = false;
    state.savedRange = selectionInsideCompose();
    requestRewrite(false);
  }

  function confirmSensitive() {
    var input = document.getElementById("tone-review-confirm-input");
    if (!input || !input.checked) {
      notice(toneT("mail-tone-sensitive-required", "Tick the confirmation to continue."));
      return;
    }
    state.savedRange = selectionInsideCompose();
    requestRewrite(true);
  }

  // Tracking choice: the disclosure and the notification only make sense after
  // the sender opted in for this message. Defaults are off.
  function wireTracking() {
    var track = document.getElementById("compose-track-opens");
    var disclosure = document.getElementById("compose-tracking-disclosure");
    var notify = document.getElementById("compose-notify-opens");
    if (!track || track.dataset.toneBound === "1") return;
    track.dataset.toneBound = "1";
    track.addEventListener("change", function () {
      syncTrackingFollowers(track, disclosure, notify);
    });
  }

  function boot() {
    capabilityReport();
    wireTracking();
  }

  document.addEventListener("DOMContentLoaded", boot);
  if (document.readyState !== "loading") boot();
  document.body.addEventListener("htmx:afterSwap", function (event) {
    if (event.detail && event.detail.target && event.detail.target.id === "compose-modal") boot();
  });

  window.MailTone = {
    review: review,
    apply: apply,
    discard: discard,
    undo: undo,
    confirmSensitive: confirmSensitive,
    capabilities: capabilityReport,
  };
})();
